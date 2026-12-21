//! Compiles the world part of a project into an EDICT world package.
//!
//! The initial state is written as data: everything the project declares as state (entities and what they hold,
//! relationships, and the society records: places, individuals, institutions, memberships, offices, facts, channels,
//! commitments, offers, holds) goes to the package's `initial_records`, each record saying what it is and naming no
//! command, and EDICT lowers the records to the commands a setup list would hold (EDICT 75f0e59). `setup` keeps only
//! what only a command can say: a change made to a record after it is created, an event before the first tick, a
//! record nobody gave an id.
//!
//! Two kinds of diagnostics are produced and kept apart:
//! - `runtime`: the EDICT runtime rejected a definition (rule parsing, resource definitions, a record or a setup
//!   command refused by a real world). The editor never re-implements these checks.
//! - `editor`: authoring-level checks the runtime does not make, such as an instance attribute that its type
//!   does not declare, or a rule that reads a resource nobody defined. The runtime would accept these and
//!   quietly read `unknown` or `0`.
//!
//! Every diagnostic carries a path (`rules/<id>/condition`, `society/<id>`) so the studio can show it on the
//! definition.

use crate::workspace::{account_id, list, text};
use edict::rules::{Expr, ResourceDef, Rule, RuleTrigger};
use edict::{schema, InitialRecords, INITIAL_COLLECTIONS, DomainProfile, WorldPackage};
use nexus::{json, Intent, QualifiedId, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The issuer the leftover setup commands are submitted under (a world that restricts issuers must admit it).
pub const SETUP_ISSUER: &str = "host:package_setup";

/// The code of a runtime refusal that carries no code of its own.
pub const ENGINE_REFUSED: &str = "ENGINE_REFUSED";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// A problem in the project, as the studio, the CLI and a host read it (SCRIBE 18: "machine-readable diagnostics
/// with severity, code, definition ID, source URI, source range, related references, target profile, and suggested
/// repair when available").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    /// `runtime`: an engine refused the definition as it stands; `editor`: a check of what an engine would read
    /// without a word, or of what joins the modules.
    pub source: &'static str,
    /// Where in the document: `rules/<id>/condition`, `graphs/<id>/nodes/<id>/policy`.
    pub path: String,
    /// A stable code a tool can act on (`UNKNOWN_FIELD`, `INVALID_SCHEMA`, an engine's own).
    pub code: String,
    pub message: String,
    /// The file the path is in (`project.json`), and the lines and columns of the field there (`crate::source`).
    pub source_uri: Option<String>,
    pub source_range: Option<crate::source::Range>,
    /// What else the problem names, as paths or identifiers: both sides of a conflict, the reference refused.
    pub related: Vec<String>,
    /// The profile of the project the problem was found against (`project.profile`).
    pub target_profile: Option<String>,
    /// The edit that would fix it, when one can be said in a sentence.
    pub repair: Option<String>,
}

impl Default for Diagnostic {
    fn default() -> Self {
        Diagnostic {
            severity: Severity::Error,
            source: "editor",
            path: String::new(),
            code: String::new(),
            message: String::new(),
            source_uri: None,
            source_range: None,
            related: Vec::new(),
            target_profile: None,
            repair: None,
        }
    }
}

impl Diagnostic {
    /// A diagnostic of one severity, source, path and message, with its code.
    pub fn new(severity: Severity, source: &'static str, code: &str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Diagnostic { severity, source, code: code.to_string(), path: path.into(), message: message.into(), ..Default::default() }
    }

    /// What the document and its file add: where the path is in `project.json`, and the profile it was judged
    /// against. A path that names nothing the document has keeps the range of the nearest part it has.
    pub fn locate(&mut self, index: &crate::source::Index, doc: &Value) {
        self.source_uri = Some(index.uri.clone());
        self.source_range = index.locate(doc, &self.path).map(|s| s.whole());
        if self.target_profile.is_none() {
            self.target_profile = doc.get("project").map(|p| crate::workspace::text(p, "profile")).filter(|p| !p.is_empty()).map(str::to_string);
        }
    }

    pub fn to_value(&self) -> Value {
        Value::map([
            ("severity", self.severity.as_str().into()),
            ("source", self.source.into()),
            ("path", self.path.as_str().into()),
            ("code", self.code.as_str().into()),
            ("message", self.message.as_str().into()),
            ("source_uri", self.source_uri.as_ref().map_or(Value::Null, |u| u.as_str().into())),
            ("source_range", self.source_range.as_ref().map_or(Value::Null, crate::source::Range::to_value)),
            ("related_references", Value::List(self.related.iter().map(|r| r.as_str().into()).collect())),
            ("target_profile", self.target_profile.as_ref().map_or(Value::Null, |p| p.as_str().into())),
            ("repair", self.repair.as_ref().map_or(Value::Null, |r| r.as_str().into())),
        ])
    }

    /// One line, as the CLI prints it: severity, source, path, message, and where in the source file with its code.
    pub fn render(&self) -> String {
        let at = match (&self.source_uri, &self.source_range) {
            (Some(uri), Some(r)) => format!(" ({uri}:{}:{} [{}])", r.start_line, r.start_column, self.code),
            _ if !self.code.is_empty() => format!(" ([{}])", self.code),
            _ => String::new(),
        };
        format!("{} [{}] {}: {}{at}", self.severity.as_str(), self.source, self.path, self.message)
    }
}

#[derive(Clone, Debug)]
pub struct Compiled {
    pub diagnostics: Vec<Diagnostic>,
    /// Present only when there are no errors and the package reached its initial state on a real world.
    pub package: Option<WorldPackage>,
    /// Rule identifiers in the order the runtime evaluates them.
    pub rule_order: Vec<String>,
    /// The action schemas the world registers (NEXUS 6: "A service descriptor shall declare its ... schemas"), as the
    /// world that reached the initial state describes itself: the composition takes a narrative request only under
    /// one of them (NEXUS 12.3). Empty when no world was reached.
    pub schemas: Vec<String>,
}

impl Compiled {
    pub fn errors(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.severity == Severity::Error).count()
    }
}

#[derive(Default)]
struct Diags(Vec<Diagnostic>);

impl Diags {
    /// An editor check, by its code.
    fn push(&mut self, severity: Severity, code: &str, path: &str, message: impl Into<String>) {
        self.0.push(Diagnostic::new(severity, "editor", code, path, message));
    }
    fn error(&mut self, code: &str, path: &str, message: impl Into<String>) {
        self.push(Severity::Error, code, path, message);
    }
    fn warn(&mut self, code: &str, path: &str, message: impl Into<String>) {
        self.push(Severity::Warning, code, path, message);
    }
    /// EDICT refused the definition as it stands, in words of its own.
    fn runtime(&mut self, path: &str, message: impl Into<String>) {
        self.0.push(Diagnostic::new(Severity::Error, "runtime", ENGINE_REFUSED, path, message));
    }
    /// EDICT refused it and named a code.
    fn refused(&mut self, code: &str, path: &str, message: impl Into<String>) {
        self.0.push(Diagnostic::new(Severity::Error, "runtime", code, path, message));
    }
    fn has_errors(&self) -> bool {
        self.0.iter().any(|d| d.severity == Severity::Error)
    }
}

/// What the document defines, for resolving references.
struct Index<'a> {
    types: BTreeMap<&'a str, &'a Value>,
    resources: BTreeSet<&'a str>,
    rel_kinds: BTreeMap<&'a str, &'a Value>,
    events: BTreeMap<&'a str, &'a Value>,
    entities: BTreeMap<&'a str, &'a Value>,
    /// Entities the society section makes (an individual, a `core:create_entity` entry): they exist from tick 1, and
    /// their attributes are not declared on a project type.
    society_entities: BTreeSet<&'a str>,
    accounts: BTreeSet<String>,
    relationships: BTreeSet<&'a str>,
}

fn intent(id: &str, ty: &str, p: Value) -> Intent {
    Intent {
        operation_id: id.into(),
        issuer_id: SETUP_ISSUER.into(),
        actor_ref: None,
        action_type: ty.into(),
        schema_version: 1,
        effective_tick: None,
        expected_revisions: Default::default(),
        execution_epoch: None,
        parameters: p,
    }
}

/// Adds one record to the initial records and notes where it was written, so a refusal the world makes when
/// the package reaches its state is reported on the entry (`entities/<id>`, `society/<id>`). Returns the record's
/// key; `None` (with the error reported on `path`) when the engine refuses it, as a duplicate is.
fn add_record(
    records: &mut InitialRecords,
    paths: &mut BTreeMap<String, String>,
    d: &mut Diags,
    collection: &str,
    params: Value,
    path: String,
) -> Option<String> {
    match records.add(collection, params) {
        Ok(key) => {
            paths.insert(format!("initial:{collection}:{key}"), path);
            Some(key)
        }
        Err(e) => {
            d.error("INVALID_PARAMS", &path, e.message);
            None
        }
    }
}

/// The document path of the entry behind a command the world refused: a setup command's own, or the record's
/// (`initial:<collection>:<key>`, with `:<more>` after the key for an opening balance or a commitment's state).
fn path_of<'a>(paths: &'a BTreeMap<String, String>, op: &str) -> Option<&'a str> {
    if let Some(p) = paths.get(op) {
        return Some(p.as_str());
    }
    paths.iter().filter(|(id, _)| op.starts_with(&format!("{id}:"))).max_by_key(|(id, _)| id.len()).map(|(_, p)| p.as_str())
}

pub(crate) fn without(v: &Value, keys: &[&str]) -> Value {
    match v {
        Value::Map(m) => Value::Map(m.iter().filter(|(k, _)| !keys.contains(&k.as_str())).map(|(k, x)| (k.clone(), x.clone())).collect()),
        other => other.clone(),
    }
}

/// Checks identifiers of a section and returns the definitions by id. Duplicates and malformed ids are errors.
/// A relationship kind is the one section whose id may be bare: it names a dimension of the world (EDICT's
/// `core:define_dimension`), and those names are bare (D6: bare keys are ids). It still needs a name without spaces.
fn ids<'a>(doc: &'a Value, section: &str, d: &mut Diags) -> BTreeMap<&'a str, &'a Value> {
    let mut out = BTreeMap::new();
    for (i, v) in list(doc, section).iter().enumerate() {
        let id = text(v, "id");
        let path = format!("{section}/{}", if id.is_empty() { format!("#{i}") } else { id.to_string() });
        let bare_dimension_name = section == "relationship_kinds" && !id.is_empty() && !id.chars().any(char::is_whitespace);
        if let Err(e) = QualifiedId::parse(id) {
            if !bare_dimension_name {
                d.error("INVALID_IDENTIFIER", &path, format!("identifier must look like namespace:name ({})", e.message));
                continue;
            }
        }
        if out.insert(id, v).is_some() {
            d.error("DUPLICATE_ID", &path, format!("{id} is defined more than once"));
        }
    }
    out
}

pub fn compile(doc: &Value) -> Compiled {
    let mut d = Diags::default();
    let pkg = doc.get("project").cloned().unwrap_or(Value::Null);
    let profile_name = text(&pkg, "profile");
    let profile = DomainProfile::parse(profile_name);
    if profile.is_none() {
        d.error("INVALID_FIELD", "project/profile", format!("unknown domain profile {profile_name:?}"));
    }
    let seed = pkg.get("seed").and_then(Value::as_int).filter(|s| *s >= 0);
    if seed.is_none() {
        d.error("INVALID_FIELD", "project/seed", "seed must be a non-negative integer");
    }
    let package = match WorldPackage::new(
        text(&pkg, "id"),
        text(&pkg, "version"),
        text(&pkg, "world_id"),
        seed.unwrap_or(0) as u64,
        profile.unwrap_or_default(),
    ) {
        Ok(p) => Some(p),
        Err(e) => {
            d.runtime("project", e.message);
            None
        }
    };

    let types = ids(doc, "entity_types", &mut d);
    let resources = ids(doc, "resources", &mut d);
    let rel_kinds = ids(doc, "relationship_kinds", &mut d);
    let events = ids(doc, "event_types", &mut d);
    let entities = ids(doc, "entities", &mut d);
    let relationships = ids(doc, "relationships", &mut d);
    ids(doc, "rules", &mut d);
    ids(doc, "world_actions", &mut d);
    ids(doc, "projections", &mut d);
    ids(doc, "conditions", &mut d);
    ids(doc, "checks", &mut d);
    ids(doc, "scenarios", &mut d);
    let holding: BTreeSet<&str> =
        types.iter().filter(|(_, t)| t.get("holds_resources").and_then(Value::as_bool).unwrap_or(false)).map(|(k, _)| *k).collect();
    let holds = |ty: &str| holding.contains(ty);
    let made_by = |commands: &[&str]| -> Vec<&Value> {
        list(doc, "society").iter().filter(|e| commands.contains(&text(e, "command"))).filter_map(|e| e.get("params")).collect()
    };
    let society_entities: BTreeSet<&str> = made_by(&["core:create_individual", "core:create_entity"]).into_iter().map(|p| text(p, "id")).filter(|id| !id.is_empty()).collect();
    let mut accounts: BTreeSet<String> = entities.iter().filter(|(_, e)| holds(text(e, "type"))).map(|(id, _)| account_id(id)).collect();
    accounts.extend(made_by(&["core:create_account"]).into_iter().map(|p| text(p, "id").to_string()).filter(|id| !id.is_empty()));
    let ix = Index {
        types,
        resources: resources.keys().copied().collect(),
        rel_kinds,
        events,
        entities,
        society_entities,
        accounts,
        relationships: relationships.keys().copied().collect(),
    };

    check_types(doc, &ix, &mut d);
    for (id, e) in &ix.events {
        if schema::event(id).is_some() {
            d.error("RESERVED_NAME", &format!("event_types/{id}"), "this event type belongs to the engine and cannot be redefined");
        }
        field_names(e, "fields", "name", &format!("event_types/{id}"), &mut d);
    }
    let mut package = package;
    if let Some(p) = &mut package {
        for (id, r) in &resources {
            let def = without(r, &["label", "note"]);
            match ResourceDef::from_value(&def).and_then(|def| p.content.add_resource_def(def)) {
                Ok(()) => {}
                Err(e) => d.runtime(&format!("resources/{id}"), e.message),
            }
        }
    }

    // Initial state, as records of what exists and what is true (EDICT's `initial_records`: the engine lowers them
    // to the commands a setup list would hold, one collection at a time, and runs them at tick 1 through the same
    // validation). What only a command can say stays in `setup`, after the records.
    let mut records = InitialRecords::new();
    let mut setup: Vec<(Intent, String)> = Vec::new();
    // Where each record was written, for the path of a refusal the world makes when the package reaches its state.
    let mut record_paths: BTreeMap<String, String> = BTreeMap::new();
    for e in list(doc, "entities") {
        let id = text(e, "id");
        if !ix.entities.contains_key(id) {
            continue;
        }
        let path = format!("entities/{id}");
        let ty = text(e, "type");
        let attrs = e.get("attrs").and_then(Value::as_map).cloned().unwrap_or_default();
        let attrs: BTreeMap<nexus::Text, Value> = attrs.into_iter().filter(|(_, v)| *v != Value::Null).collect();
        match ix.types.get(ty) {
            None => d.error("UNKNOWN_REFERENCE", &format!("{path}/type"), format!("entity type {ty:?} is not defined")),
            Some(t) => check_attrs(t, &attrs, &path, &mut d),
        }
        add_record(&mut records, &mut record_paths, &mut d, "entities", Value::map([("id", id.into()), ("type", ty.into()), ("attrs", Value::Map(attrs.into()))]), path.clone());
        let balances = e.get("balances").and_then(Value::as_map).cloned().unwrap_or_default();
        let balances: Vec<(nexus::Text, Value)> = balances.into_iter().filter(|(_, q)| !matches!(q, Value::Null | Value::Int(0))).collect();
        if holds(ty) {
            // One account per holding entity, saying what it holds.
            let acct = account_id(id);
            let mut opening: Vec<(nexus::Text, Value)> = Vec::new();
            for (res, q) in balances {
                let bpath = format!("{path}/balances/{res}");
                if !ix.resources.contains(res.as_str()) {
                    d.error("UNKNOWN_REFERENCE", &bpath, format!("resource {res:?} is not defined"));
                }
                match q {
                    Value::Int(q) if q > 0 => opening.push((res, q.into())),
                    _ => d.error("INVALID_FIELD", &bpath, "an opening balance must be a non-negative whole number"),
                }
            }
            let mut account = vec![("id", acct.as_str().into()), ("owner", id.into())];
            if !opening.is_empty() {
                account.push(("balances", Value::Map(opening.iter().cloned().collect())));
            }
            if let Some(key) = add_record(&mut records, &mut record_paths, &mut d, "accounts", Value::map(account), path.clone()) {
                for (res, _) in &opening {
                    record_paths.insert(format!("initial:accounts:{key}:{res}"), format!("{path}/balances/{res}"));
                }
            }
        } else if !balances.is_empty() {
            d.error("INVALID_FIELD", &format!("{path}/balances"), format!("{ty} does not hold resources, so {id} cannot have opening balances"));
        }
    }
    for r in list(doc, "relationships") {
        let id = text(r, "id");
        if !ix.relationships.contains(id) {
            continue;
        }
        let path = format!("relationships/{id}");
        let (kind, from, to) = (text(r, "kind"), text(r, "from"), text(r, "to"));
        match ix.rel_kinds.get(kind) {
            None => d.error("UNKNOWN_REFERENCE", &format!("{path}/kind"), format!("relationship kind {kind:?} is not defined")),
            Some(k) => {
                for (end, ent) in [("from", from), ("to", to)] {
                    match ix.entities.get(ent) {
                        None => d.error("UNKNOWN_REFERENCE", &format!("{path}/{end}"), format!("entity {ent:?} is not defined")),
                        Some(e) if text(e, "type") != text(k, end) => d.error("TYPE_MISMATCH", 
                            &format!("{path}/{end}"),
                            format!("{kind} runs {} → {}, but {ent} is a {}", text(k, "from"), text(k, "to"), text(e, "type")),
                        ),
                        Some(_) => {}
                    }
                }
            }
        }
        add_record(&mut records, &mut record_paths, &mut d, "relationships", Value::map([("id", id.into()), ("kind", kind.into()), ("from", from.into()), ("to", to.into())]), path);
    }

    // Society records (individuals, places, institutions, offices, facts, channels, dimensions...) and core commands
    // in document order. A command whose parameters are a record of what exists or is true is written as that
    // record, in its collection: the engine runs the collections in an order that keeps what depends on something
    // after it (an appointment after its membership, a belief after its fact). The rest (a change made to a record
    // after it is created, an event before the first tick, a record nobody gave an id) stays a command in `setup`.
    // Shape is checked here; the world checks the rest when the package reaches its initial state, and a refusal
    // is reported on the entry.
    ids(doc, "society", &mut d);
    for (i, entry) in list(doc, "society").iter().enumerate() {
        let id = if text(entry, "id").is_empty() { format!("#{i}") } else { text(entry, "id").to_string() };
        let path = format!("society/{id}");
        let command = text(entry, "command");
        let params = entry.get("params").cloned().unwrap_or(Value::Map(BTreeMap::new().into()));
        if edict::domain::is_command(command) {
            if let Err(e) = edict::domain::check(command, &params) {
                d.error("INVALID_PARAMS", &path, e.message);
                continue;
            }
        } else if let Err(e) = edict::ops::Op::parse(command, &params) {
            // A core command (an attribute, a resource) shaped by its own parser.
            d.error("INVALID_PARAMS", &path, e.message);
            continue;
        }
        match INITIAL_COLLECTIONS.iter().find(|c| c.command == command) {
            Some(c) if edict::initial::key_of(c, &params).is_ok() => {
                add_record(&mut records, &mut record_paths, &mut d, c.collection, params, path);
            }
            Some(c) => {
                d.warn("NOT_A_RECORD", &path, format!("{} names no {}, so it is written as a command, not as a record", command, c.key.join(" and ")));
                setup.push((intent(&format!("setup:society:{id}"), command, params), path));
            }
            None => setup.push((intent(&format!("setup:society:{id}"), command, params), path)),
        }
    }

    // Places that offer work, and entities held from the start: records with their own sections.
    ids(doc, "offers", &mut d);
    for o in list(doc, "offers") {
        let id = text(o, "id");
        let path = format!("offers/{id}");
        let mut params = vec![("id", id.into()), ("place", text(o, "place").into()), ("action", text(o, "action").into()), ("capacity", o.get("capacity").and_then(Value::as_int).unwrap_or(1).into())];
        if let Some(open) = o.get("open").and_then(Value::as_bool) {
            params.push(("open", open.into()));
        }
        if !list(o, "tags").is_empty() {
            params.push(("tags", Value::List(list(o, "tags").to_vec())));
        }
        let params = Value::map(params);
        if let Err(e) = edict::domain::check("core:offer_work", &params) {
            d.error("INVALID_PARAMS", &path, e.message);
            continue;
        }
        if !list(doc, "world_actions").iter().any(|a| text(a, "id") == text(o, "action")) {
            d.warn("UNKNOWN_REFERENCE", &path, format!("{:?} is not a world action, so nothing is limited by this offer", text(o, "action")));
        }
        add_record(&mut records, &mut record_paths, &mut d, "offers", params, path);
    }
    ids(doc, "holds", &mut d);
    for h in list(doc, "holds") {
        let id = text(h, "id");
        let path = format!("holds/{id}");
        let mut params = vec![("id", id.into()), ("entity", text(h, "entity").into()), ("holder", text(h, "holder").into()), ("refuses", Value::List(list(h, "refuses").to_vec()))];
        if let Some(until) = h.get("until").and_then(Value::as_int) {
            params.push(("until", until.into()));
        }
        if !text(h, "reason").is_empty() {
            params.push(("reason", text(h, "reason").into()));
        }
        let params = Value::map(params);
        if let Err(e) = edict::domain::check("core:place_hold", &params) {
            d.error("INVALID_PARAMS", &path, e.message);
            continue;
        }
        if list(h, "refuses").is_empty() {
            d.error("INVALID_FIELD", &path, "a hold refuses at least one operation, or \"*\" for all");
            continue;
        }
        add_record(&mut records, &mut record_paths, &mut d, "holds", params, path);
    }

    // Rules go through the runtime parser first; reference checks follow on what it accepted.
    if let Some(p) = &mut package {
        for r in list(doc, "rules") {
            let id = text(r, "id");
            let path = format!("rules/{id}");
            match p.content.add_rule(&without(r, &["label", "note"])) {
                Err(e) => d.runtime(&path, e.message),
                Ok(()) => {
                    let rule = p.content.rules.iter().find(|x| x.id == id).expect("rule just added");
                    check_rule(rule, &ix, &path, &mut d);
                }
            }
        }
    }
    // World actions: what an actor's intent may name, checked and resolved by the world (EDICT spec 14.2, 15.2).
    if let Some(p) = &mut package {
        for a in list(doc, "world_actions") {
            let id = text(a, "id");
            let path = format!("world_actions/{id}");
            // Each score term is judged at its own field; EDICT refuses the whole action for one (EDICT 14.3's score).
            let scored = crate::forms::SCORE_TERMS.iter().filter_map(|(term, _, _)| Some((term, a.get(term).filter(|v| !matches!(v, Value::Int(_) | Value::Null))?)));
            let wrong: Vec<_> = scored.map(|(term, v)| d.error("INVALID_FIELD", &format!("{path}/{term}"), format!("{term} must be a whole number, not {}", json::encode(v)))).collect();
            if !wrong.is_empty() {
                continue;
            }
            // EDICT refuses an action that carries a field it does not know. What the author keeps for themselves (a
            // label, a note, an `x_` field) and a field nothing reads, which is reported as that (`UNKNOWN_FIELD`), stay in
            // the project and are not sent.
            let ours = a.as_map().into_iter().flatten().map(|(k, _)| k.as_str()).filter(|k| !edict::rules::ACTION_KEYS.contains(k)).collect::<Vec<_>>();
            match p.content.add_action(&without(a, &ours)) {
                Err(e) => d.runtime(&path, e.message),
                Ok(()) => {
                    let act = p.content.actions.iter().find(|x| x.id == id).expect("action just added").clone();
                    check_world_action(&act, a, &ix, &path, &mut d);
                }
            }
        }
        // How the world orders actors' intents of equal priority each tick: "stable" (by actor id) or "rotating".
        match doc.get("intent_order").and_then(Value::as_str) {
            None | Some("stable") => {}
            Some("rotating") => p.content.rotating_intent_order = true,
            Some(other) => d.error("INVALID_FIELD", "intent_order", format!("intent_order is stable or rotating, not {other:?}")),
        }
        // Derived values and end-of-week conditions, evaluated by the world in phase 9, in this order. They read
        // the committed state and no event, so what they name must resolve, as a check's must: the world would read
        // an unknown entity as unknown and an undefined resource's balance as 0.
        let state_only = ExprCtx { fields: None, in_event: false, strict: true };
        for x in list(doc, "projections") {
            let path = format!("projections/{}", text(x, "id"));
            match p.content.add_projection(&without(x, &["label", "note"])) {
                Err(e) => d.runtime(&path, e.message),
                Ok(()) => {
                    let expr = &p.content.projections.last().expect("projection just added").expr;
                    check_expr(expr, &state_only, &ix, &format!("{path}/expr"), &mut d);
                }
            }
        }
        for x in list(doc, "conditions") {
            let path = format!("conditions/{}", text(x, "id"));
            match p.content.add_condition(&without(x, &["label", "note"])) {
                Err(e) => d.runtime(&path, e.message),
                Ok(()) => {
                    let when = &p.content.conditions.last().expect("condition just added").when;
                    check_expr(when, &state_only, &ix, &format!("{path}/when"), &mut d);
                }
            }
        }
        // Events only those present may read: an event type marked `witnessed`, or an engine event type listed
        // in `witnessed_events`.
        for (id, e) in &ix.events {
            if e.get("witnessed") == Some(&Value::Bool(true)) {
                p.content.witnessed_events.insert(id.to_string());
            }
        }
        for t in list(doc, "witnessed_events") {
            match t.as_str() {
                Some(t) if ix.events.contains_key(t) || schema::event(t).is_some() => {
                    p.content.witnessed_events.insert(t.to_string());
                }
                _ => d.error("UNKNOWN_REFERENCE", "witnessed_events", format!("{} is not an event type", json::encode(t))),
            }
        }
        // How events read as news.
        for x in list(doc, "reports") {
            let path = format!("reports/{}", text(x, "id"));
            match p.content.add_report(&without(x, &["label", "note"])) {
                Err(e) => d.runtime(&path, e.message),
                Ok(()) => {
                    let ty = text(x, "event_type");
                    if !ix.events.contains_key(ty) && schema::event(ty).is_none() {
                        d.warn("UNKNOWN_REFERENCE", &path, format!("event type {ty:?} is not declared, so this report never appears"));
                    }
                }
            }
        }
    }
    if let Some(p) = &mut package {
        general_state(doc, p, &ix, &mut d);
    }
    for c in list(doc, "checks") {
        let path = format!("checks/{}", text(c, "id"));
        match Expr::parse(c.get("expr").unwrap_or(&Value::Null)) {
            Err(e) => d.runtime(&format!("{path}/expr"), e.message),
            Ok(x) => check_expr(&x, &ExprCtx { fields: None, in_event: false, strict: true }, &ix, &format!("{path}/expr"), &mut d),
        }
    }
    check_scenarios(doc, &ix, profile.unwrap_or_default(), package.as_ref().map(|p| &p.content), &mut d);

    let rule_order = package.as_ref().map(|p| p.content.rules.iter().map(|r| r.id.clone()).collect()).unwrap_or_default();
    let mut out_package = None;
    let mut schemas = Vec::new();
    if let Some(mut p) = package {
        let mut paths: BTreeMap<String, String> = setup.iter().map(|(i, path)| (i.operation_id.clone(), path.clone())).collect();
        paths.extend(record_paths);
        p.initial = records;
        p.setup = setup.into_iter().map(|(i, _)| i).collect();
        if !d.has_errors() {
            // The initial state is only valid if a real world reaches it.
            match p.instantiate(false) {
                Ok(w) => match w.check_invariants() {
                    Ok(()) => {
                        schemas = nexus::Provider::describe(&w).schemas;
                        out_package = Some(p)
                    }
                    Err(e) => d.refused("INVARIANT_VIOLATION", &invariant_path(&e.message, &resources), format!("initial state violates an engine invariant: {}", e.message)),
                },
                Err(e) => {
                    // A setup unit EDICT's transaction manager refuses because it would break a resource's
                    // conservation is reported at the conservation the author declared; any other at its own entry.
                    let op = e.details.get("operation_id").and_then(Value::as_str).unwrap_or("");
                    let path = conservation_path(&e.message, &resources).unwrap_or_else(|| path_of(&paths, op).unwrap_or("entities").to_string());
                    d.runtime(&path, e.message);
                }
            }
        }
    }
    Compiled { diagnostics: d.0, package: out_package, rule_order, schemas }
}

/// EDICT Addendum 01's declarative sections, each under the project section of its own name: collection
/// definitions (`collections`, E3.2), procedures (`procedures`, E7.1, E7.2), stabilization rules (`stabilization`,
/// ED-A015) and content invariants (`invariants`, E6). EDICT's own parser of each section judges a definition and
/// its refusal is reported on it; what EDICT accepts and would read as nothing (a member type, a rule's entity type,
/// an observer policy nobody declared; a field the bound entity never has) is reported by the editor at the field.
/// The instances of these definitions are initial records written from `society` entries (`core:create_collection`,
/// `core:activate_rule`, `core:open_window`), like every other record.
fn general_state(doc: &Value, p: &mut WorldPackage, ix: &Index, d: &mut Diags) {
    for section in ["collections", "procedures", "stabilization", "invariants"] {
        ids(doc, section, d);
    }
    let is_type = |t: &str| ix.types.contains_key(t) || edict::builtin_vocabulary().symbols().any(|s| s.kind == nexus::SymbolKind::EntityType && s.id == t);
    let policies: BTreeSet<&str> = list(doc, "observer_policies").iter().map(|x| if let Some(s) = x.as_str() { s } else { text(x, "id") }).chain([nexus::provider::PUBLIC_POLICY]).collect();
    // What a stabilization rule's or an invariant's condition reads: the entity it is evaluated for.
    let for_entity = ExprCtx { fields: Some(BTreeSet::from(["entity".to_string()])), in_event: true, strict: true };
    let state_only = ExprCtx { fields: None, in_event: false, strict: true };
    for x in list(doc, "collections") {
        let path = format!("collections/{}", text(x, "id"));
        if let Err(e) = p.content.add_collection_def(&without(x, &["label", "note"])) {
            d.runtime(&path, e.message);
            continue;
        }
        for m in list(x, "members").iter().filter_map(Value::as_str).filter(|m| !is_type(m)) {
            d.error("UNKNOWN_REFERENCE", &format!("{path}/members"), format!("{m:?} is no entity type, so nothing could ever be a member"));
        }
        let vis = text(x, "visibility");
        if !vis.is_empty() && !policies.contains(vis) {
            d.warn("UNKNOWN_REFERENCE", &format!("{path}/visibility"), format!("observer policy {vis:?} is not declared, so nobody holds it and nobody but the world reads the collection in full"));
        }
    }
    for x in list(doc, "procedures") {
        let path = format!("procedures/{}", text(x, "id"));
        if let Err(e) = p.content.add_procedure(&without(x, &["label", "note"])) {
            d.runtime(&operation_field(x, &path, &e.message), e.message);
            continue;
        }
        // A resume condition is evaluated against the pending operation: its parameters, its id and its actor.
        let resume = ExprCtx { fields: None, in_event: true, strict: false };
        for (si, st) in list(x, "steps").iter().enumerate() {
            for (oi, op) in list(st, "operations").iter().enumerate() {
                if let Some(c) = op.get("resume_condition") {
                    if let Ok(e) = Expr::parse(c) {
                        check_expr(&e, &resume, ix, &format!("{path}/steps/{si}/operations/{oi}/resume_condition"), d);
                    }
                }
            }
        }
    }
    for x in list(doc, "stabilization") {
        let path = format!("stabilization/{}", text(x, "id"));
        if let Err(e) = p.content.add_stabilization(&without(x, &["label", "note"])) {
            d.runtime(&path, e.message);
            continue;
        }
        let ty = text(x, "entity_type");
        if !is_type(ty) {
            d.error("UNKNOWN_REFERENCE", &format!("{path}/entity_type"), format!("{ty:?} is no entity type, so the rule is evaluated for nothing"));
        }
        let rule = p.content.stabilization.iter().find(|r| r.id == text(x, "id")).expect("rule just added").clone();
        check_expr(&rule.condition, &for_entity, ix, &format!("{path}/condition"), d);
        check_effects(&rule.effects, &for_entity, ix, &path, d);
    }
    for x in list(doc, "invariants") {
        let path = format!("invariants/{}", text(x, "id"));
        if let Err(e) = p.content.add_invariant(&without(x, &["label", "note"])) {
            d.runtime(&path, e.message);
            continue;
        }
        let ty = text(x, "entity_type");
        if !ty.is_empty() && !is_type(ty) {
            d.error("UNKNOWN_REFERENCE", &format!("{path}/entity_type"), format!("{ty:?} is no entity type, so the invariant is checked for nothing"));
        }
        let inv = p.content.invariants.iter().find(|i| i.id == text(x, "id")).expect("invariant just added").clone();
        check_expr(&inv.condition, if ty.is_empty() { &state_only } else { &for_entity }, ix, &format!("{path}/condition"), d);
    }
    // What a procedure permits must be something the world can do, at a cost in something it counts (E12.2).
    if let Err(e) = edict::general::validate(&p.content) {
        // EDICT names the procedure first: "procedure <namespace>:<name>: ...".
        let id = e.message.strip_prefix("procedure ").map(|m| m.splitn(3, ':').take(2).collect::<Vec<_>>().join(":")).unwrap_or_default();
        let path = if list(doc, "procedures").iter().any(|x| text(x, "id") == id) { format!("procedures/{id}") } else { "procedures".to_string() };
        d.runtime(&path, e.message);
    }
}

/// Where in a procedure EDICT's parser refused it (UX-009: "at the relevant definition and field"): the field of the
/// operation class whose fields its message names (`on_cancel` on a cost the class reserves, a `cost_policy` that is
/// neither pay nor reserve, a cost quantity), in the class its message names when it names one; else the procedure.
fn operation_field(x: &Value, path: &str, message: &str) -> String {
    let ops: Vec<(usize, usize, &Value)> = list(x, "steps").iter().enumerate().flat_map(|(si, st)| list(st, "operations").iter().enumerate().map(move |(oi, op)| (si, oi, op))).collect();
    let named: Vec<&(usize, usize, &Value)> = ops.iter().filter(|(_, _, op)| !text(op, "action").is_empty() && message.contains(&format!("{} ", text(op, "action")))).collect();
    let candidates: Vec<&(usize, usize, &Value)> = if named.is_empty() { ops.iter().collect() } else { named };
    for (si, oi, op) in candidates {
        // `cost` last: `cost_policy` contains it.
        for f in ["cost_policy", "on_cancel", "resume_condition", "cost"] {
            if message.contains(f) && op.get(f).is_some() {
                return format!("{path}/steps/{si}/operations/{oi}/{f}");
            }
        }
    }
    path.to_string()
}

/// Where an invariant the initial state breaks was declared: a resource's conservation (EDICT 12.2: "conservation
/// violated for <resource>: account total .. differs from ..") is its `conserved_total` or `conserved` field; any
/// other invariant is the initial state's (`entities`).
fn invariant_path(message: &str, resources: &BTreeMap<&str, &Value>) -> String {
    conservation_path(message, resources).unwrap_or_else(|| "entities".into())
}

/// The field of the conservation a message of EDICT's names, if it names one: its invariant check ("conservation
/// violated for <resource>: account total .. differs from ..") and its transaction manager, which refuses a unit at
/// commit ("conservation of <resource>: the unit would take the total to .., above the declared conserved total ..";
/// edict 9419e4f). A message about the conserved total is the `conserved_total` field; any other the `conserved` one.
fn conservation_path(message: &str, resources: &BTreeMap<&str, &Value>) -> Option<String> {
    let (res, why) = if let Some(rest) = message.split_once("conservation violated for ").map(|(_, r)| r) {
        rest.split_once(": account total")?
    } else {
        message.split_once("conservation of ").map(|(_, r)| r)?.split_once(": ")?
    };
    resources.contains_key(res).then(|| format!("resources/{res}/{}", if why.contains("conserved total") { "conserved_total" } else { "conserved" }))
}

fn field_names(v: &Value, list_key: &str, name_key: &str, path: &str, d: &mut Diags) {
    let mut seen = BTreeSet::new();
    for f in list(v, list_key) {
        let n = text(f, name_key);
        if n.is_empty() || n.chars().any(char::is_whitespace) {
            d.error("INVALID_IDENTIFIER", path, format!("{list_key} need a name without spaces"));
        } else if !seen.insert(n) {
            d.error("DUPLICATE_ID", path, format!("{n} is declared more than once"));
        }
    }
}

/// Entity types and relationship kinds as authoring declares them. A relationship kind runs between two entity
/// types: one the project declares, or one an enabled engine defines (`individual`, EDICT's). What counts is the
/// composed vocabulary (NEXUS, the enabled engines' built-ins, the project: `symbols::full_vocabulary`), not a
/// list of the project's own.
fn check_types(doc: &Value, ix: &Index, d: &mut Diags) {
    for (id, t) in &ix.types {
        let path = format!("entity_types/{id}");
        field_names(t, "attributes", "key", &path, d);
        for a in list(t, "attributes") {
            if !matches!(text(a, "type"), "string" | "int" | "bool") {
                d.error("INVALID_FIELD", &path, format!("attribute {} must be a string, int or bool", text(a, "key")));
            }
        }
    }
    let (vocab, _) = crate::symbols::full_vocabulary(doc);
    for (id, k) in &ix.rel_kinds {
        for end in ["from", "to"] {
            let ty = text(k, end);
            if !ix.types.contains_key(ty) && !vocab.contains(nexus::SymbolKind::EntityType, ty) {
                d.error("UNKNOWN_REFERENCE", &format!("relationship_kinds/{id}/{end}"), format!("entity type {ty:?} is defined neither in this project nor by an engine"));
            }
        }
    }
}

fn check_attrs(ty: &Value, attrs: &BTreeMap<nexus::Text, Value>, path: &str, d: &mut Diags) {
    let declared: BTreeMap<&str, &str> = list(ty, "attributes").iter().map(|a| (text(a, "key"), text(a, "type"))).collect();
    for (k, v) in attrs {
        let apath = format!("{path}/attrs/{k}");
        match declared.get(k.as_str()) {
            // The runtime stores any attribute; the type schema is an authoring contract.
            None => d.warn("UNKNOWN_REFERENCE", &apath, format!("{} does not declare an attribute {k:?}", text(ty, "id"))),
            Some(t) => {
                let ok = matches!((*t, v), ("string", Value::Str(_)) | ("int", Value::Int(_)) | ("bool", Value::Bool(_)));
                if !ok {
                    d.error("INVALID_FIELD", &apath, format!("{k} must be {}", if *t == "int" { "a whole number" } else if *t == "bool" { "true or false" } else { "text" }));
                }
            }
        }
    }
}

struct ExprCtx {
    /// Payload fields of the triggering event, when its type is known.
    fields: Option<BTreeSet<String>>,
    in_event: bool,
    /// Checks have no event to read identifiers from, so literal references must resolve.
    strict: bool,
}

fn literal(e: &Expr) -> Option<&str> {
    match e {
        Expr::Lit(Value::Str(s)) => Some(s),
        _ => None,
    }
}

fn check_expr(e: &Expr, cx: &ExprCtx, ix: &Index, path: &str, d: &mut Diags) {
    let unresolved = |d: &mut Diags, what: &str, id: &str| {
        let msg = format!("{what} {id:?} is not defined in this package");
        if cx.strict {
            d.error("UNKNOWN_FIELD", path, msg)
        } else {
            d.warn("UNKNOWN_FIELD", path, msg)
        }
    };
    match e {
        Expr::Lit(_) | Expr::Rand(..) => {}
        Expr::EventField(p) => {
            if !cx.in_event {
                d.error("INVALID_FIELD", path, "an event field can only be read where an event triggers the evaluation");
            } else if let Some(fields) = &cx.fields {
                let head = p[0].as_str();
                if !head.starts_with('$') && !fields.contains(head) {
                    // Where nothing but the named fields is ever bound (a stabilization rule's or an invariant's
                    // entity), a field outside them is a mistake, not an event of another shape.
                    let msg = format!("the triggering event has no field {head:?}; this reads as unknown");
                    if cx.strict {
                        d.error("UNRESOLVED_REFERENCE", path, msg)
                    } else {
                        d.warn("UNRESOLVED_REFERENCE", path, msg)
                    }
                } else if head.starts_with('$') && !schema::EVENT_METADATA.iter().any(|(n, _)| *n == head) {
                    d.warn("INVALID_FIELD", path, format!("{head} is not event metadata; this reads as unknown"));
                }
            }
        }
        // A derived value is an attribute as the active rules adjust it (EDICT Addendum 01): its entity and
        // attribute are checked as an attribute's.
        Expr::Attr(ent, key) | Expr::Derived(ent, key) => {
            check_expr(ent, cx, ix, path, d);
            if let Some(id) = literal(ent) {
                match ix.entities.get(id) {
                    None if ix.society_entities.contains(id) => {}
                    None => unresolved(d, "entity", id),
                    Some(en) => {
                        let declared = ix.types.get(text(en, "type")).map_or(false, |t| list(t, "attributes").iter().any(|a| text(a, "key") == key));
                        if !declared {
                            d.warn("UNKNOWN_REFERENCE", path, format!("{} does not declare an attribute {key:?}; this reads as unknown", text(en, "type")));
                        }
                    }
                }
            }
        }
        Expr::Balance(acct, res) => {
            check_expr(acct, cx, ix, path, d);
            // The runtime reads the balance of an undefined resource as 0, so this must be caught here.
            if !ix.resources.contains(res.as_str()) {
                d.error("UNKNOWN_REFERENCE", path, format!("resource {res:?} is not defined; the runtime would read its balance as 0"));
            }
            if let Some(id) = literal(acct) {
                if !ix.accounts.contains(id) {
                    unresolved(d, "account", id);
                }
            }
        }
        Expr::MapOf(m) => m.values().for_each(|x| check_expr(x, cx, ix, path, d)),
        Expr::Call(_, args) => args.iter().for_each(|x| check_expr(x, cx, ix, path, d)),
        // Domain records are created by commands at run time, so their identifiers cannot be resolved here.
        Expr::Record { id, .. } => check_expr(id, cx, ix, path, d),
        Expr::Dimension { from, to, .. } => [from, to].iter().for_each(|x| check_expr(x, cx, ix, path, d)),
        Expr::Belief { holder, fact } => [holder, fact].iter().for_each(|x| check_expr(x, cx, ix, path, d)),
        Expr::Query { filter, .. } => filter.values().for_each(|x| check_expr(x, cx, ix, path, d)),
    }
}

/// Payload fields of an event type: engine events from the runtime catalog, package events from the document.
fn event_fields(ty: &str, ix: &Index) -> Option<BTreeSet<String>> {
    if let Some(e) = schema::event(ty) {
        return Some(e.fields.iter().map(|(n, _)| n.to_string()).collect());
    }
    ix.events.get(ty).map(|e| list(e, "fields").iter().map(|f| text(f, "name").to_string()).collect())
}

fn check_rule(rule: &Rule, ix: &Index, path: &str, d: &mut Diags) {
    let fields = match &rule.trigger_kind {
        RuleTrigger::Event(t) | RuleTrigger::StateTransition { event_type: t } => {
            let f = event_fields(t, ix);
            if f.is_none() {
                d.warn("UNKNOWN_REFERENCE", &format!("{path}/trigger"), format!("no event type {t:?} is declared; this rule only runs if something emits it"));
            }
            f
        }
        RuleTrigger::Scheduled { .. } => Some(BTreeSet::from(["tick".to_string()])),
        RuleTrigger::Host(_) => None,
    };
    let cx = ExprCtx { fields, in_event: true, strict: false };
    if let Some(c) = &rule.condition {
        check_expr(c, &cx, ix, &format!("{path}/condition"), d);
    }
    check_effects(&rule.effects, &cx, ix, path, d);
}

/// A world action (EDICT content action, spec 14.2): what an actor's intent may name. Its precondition, parameters
/// and effects read the intent's parameters and `actor_id` as event fields; `inputs` names the parameters an
/// intent supplies, so a misspelt field is caught here rather than reading as unknown at run time.
fn check_world_action(a: &edict::ActionDef, doc: &Value, ix: &Index, path: &str, d: &mut Diags) {
    let fields = doc.get("inputs").and_then(Value::as_list).map(|l| {
        let mut f: BTreeSet<String> = l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        f.insert("actor_id".into());
        f
    });
    if fields.is_none() {
        d.warn("MISSING_FIELD", &format!("{path}/inputs"), "list the parameters an intent supplies, so their use can be checked");
    }
    let cx = ExprCtx { fields, in_event: true, strict: false };
    if let Some(c) = &a.precondition {
        check_expr(c, &cx, ix, &format!("{path}/precondition"), d);
    }
    for (k, x) in &a.parameters {
        check_expr(x, &cx, ix, &format!("{path}/parameters/{k}"), d);
    }
    check_effects(&a.effects, &cx, ix, path, d);
    if a.precondition.is_none() {
        d.warn("NO_PRECONDITION", &format!("{path}/precondition"), "with no precondition the world never refuses this action");
    }
}

fn check_effects(effects: &[edict::rules::Effect], cx: &ExprCtx, ix: &Index, path: &str, d: &mut Diags) {
    for (i, f) in effects.iter().enumerate() {
        let epath = format!("{path}/effects/{i}");
        for x in f.args.values() {
            check_expr(x, cx, ix, &epath, d);
        }
        // Society commands have no catalog signature; the runtime validates them when the rule fires.
        let Some(spec) = schema::command(&f.op_type) else { continue };
        for p in spec.params.iter().filter(|p| p.required) {
            if !f.args.contains_key(p.name) {
                d.error("MISSING_FIELD", &epath, format!("{} needs {:?}", f.op_type, p.name));
            }
        }
        for (name, x) in &f.args {
            let Some(p) = spec.params.iter().find(|p| p.name == name) else {
                d.warn("UNKNOWN_REFERENCE", &epath, format!("{} has no parameter {name:?}", f.op_type));
                continue;
            };
            let Some(lit) = literal(x) else { continue };
            match p.kind {
                "resource" if !ix.resources.contains(lit) => d.error("UNKNOWN_REFERENCE", &epath, format!("resource {lit:?} is not defined")),
                "account" if !ix.accounts.contains(lit) => d.warn("UNKNOWN_REFERENCE", &epath, format!("account {lit:?} is not part of the initial state")),
                "entity" if !ix.entities.contains_key(lit) => d.warn("UNKNOWN_REFERENCE", &epath, format!("entity {lit:?} is not part of the initial state")),
                "event_type" if event_fields(lit, ix).is_none() => d.warn("UNKNOWN_REFERENCE", &epath, format!("event type {lit:?} is not declared in this package")),
                _ => {}
            }
        }
    }
}

fn check_scenarios(doc: &Value, ix: &Index, profile: DomainProfile, content: Option<&edict::Content>, d: &mut Diags) {
    for s in list(doc, "scenarios") {
        let spath = format!("scenarios/{}", text(s, "id"));
        let until = s.get("until").and_then(Value::as_int).unwrap_or(0);
        if until < 1 {
            d.error("INVALID_FIELD", &spath, "a scenario must run to tick 1 or later");
        }
        let mut seen = BTreeSet::new();
        for st in list(s, "steps") {
            let sid = text(st, "id");
            let path = format!("{spath}/steps/{sid}");
            if sid.is_empty() || !seen.insert(sid) {
                d.error("MISSING_FIELD", &path, "each step needs its own id");
            }

            match st.get("tick").and_then(Value::as_int) {
                Some(t) if t >= 2 && t <= until => {}
                Some(t) if t > until => d.error("INVALID_FIELD", &path, format!("this step is at tick {t} but the scenario stops at tick {until}")),
                _ => d.error("INVALID_FIELD", &path, "a step runs at tick 2 or later; tick 1 is the initial state"),
            }
            if text(st, "kind") == "host_trigger" {
                if text(st, "name").is_empty() {
                    d.error("MISSING_FIELD", &path, "a host trigger needs a name");
                }
                continue;
            }
            let cmd = text(st, "command");
            let params = st.get("params").cloned().unwrap_or(Value::Map(BTreeMap::new().into()));
            // EDICT resolves host intents against authored actions first. Only the runtime
            // knows whether the precondition and authority checks will hold at this tick.
            if let Some(action) = content.and_then(|c| c.action(cmd)) {
                for (name, kind) in &action.parameter_types {
                    let reason = match params.get(name) {
                        Some(v) if kind.holds(v) => continue,
                        Some(_) => "is not of its declared type",
                        None if action.parameters.contains_key(name) => continue,
                        None => "is required",
                    };
                    d.warn("ENGINE_REFUSED", &path, format!("the runtime will reject this as written: parameter {name} of {cmd} {reason}"));
                    break;
                }
                continue;
            }
            if edict::domain::is_command(cmd) && !profile.supports_society() {
                d.warn("UNSUPPORTED_COMMAND", &path, format!("profile {} does not activate {cmd}; the runtime will reject it", profile.as_str()));
            }
            // A step may be meant to be refused, so unresolved references are warnings, never errors.
            if let Err(e) = edict::ops::Op::parse(cmd, &params) {
                d.warn("ENGINE_REFUSED", &path, format!("the runtime will reject this as written: {}", e.message));
                continue;
            }
            let Some(spec) = schema::command(cmd) else { continue };
            for p in spec.params {
                let Some(v) = params.get(p.name).and_then(Value::as_str) else { continue };
                match p.kind {
                    "resource" if !ix.resources.contains(v) => d.warn("UNKNOWN_REFERENCE", &path, format!("resource {v:?} is not defined")),
                    "account" if !ix.accounts.contains(v) => d.warn("UNKNOWN_REFERENCE", &path, format!("account {v:?} is not part of the initial state")),
                    "entity" if !ix.entities.contains_key(v) => d.warn("UNKNOWN_REFERENCE", &path, format!("entity {v:?} is not part of the initial state")),
                    _ => {}
                }
            }
        }
    }
}


