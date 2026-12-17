//! Structured content generation (BA-CAR-001 SC-03; SCRIBE specification 31, CG-001 to CG-020): a design written
//! in neutral terms becomes a proposal of additions to the project document, which the author reviews and accepts in
//! full, in part or not at all. The specification section is the contract; this header summarises it.
//!
//! The generator is authoring tooling. It writes ordinary project content (the sections every view edits) and
//! nothing else: no script, no policy, no second language. What it proposes is validated by the engines' own
//! compilers when it is accepted, exports as any authored content does, and runs without this module.
//!
//! The design (`scribe.design`, version 1):
//! {"format": "scribe.design", "format_version": 1,
//!  "source": {"title": "...", "ref": "..."},          where the design comes from, kept as provenance
//!  "namespace": "harbour",                              the prefix of the shared names it makes (harbour:warehouse)
//!  "assumes": {"profile": "minimal"},                   what it takes the project to be
//!  "units": [{"name", "label"}],
//!  "nouns": [{"name", "label", "holds_resources"}],                    kinds of thing: entity types
//!  "facts": [{"name", "of": noun, "type": "bool" | "int" | "string"}],  what is true of a noun: attributes
//!  "resources": [{"name", "label", "unit"}],
//!  "places": [{"name", "noun", "facts": {fact: value}, "holds": {resource: quantity}}],   things in the world
//!  "events": [{"name", "label", "fields": ["target"]}],
//!  "actions": [{"name", "label", "event", "target": noun, "requires": {fact: value}, "sets": {fact: value},
//!               "by": [archetype]}],
//!  "actors": [{"name", "is": place or entity | "noun": noun, "archetype", "believes": {"place.fact": value}}],
//!  "goals": [{"name", "label", "for": archetype, "wants": {"place.fact": value}, "urgency"}],
//!  "developments": [{"name", "label",
//!     "roles": [{"name", "noun", "is": place}],
//!     "obligations": [{"name", "opened_by": step, "dispositions": ["..."], "deadline_ticks"}],
//!     "steps": [{"name", "label", "when": {"event": event}, "with": [role], "request": {"event": event},
//!                "outcome", "disposes": {"obligation", "as": disposition}}]}]}
//! A name is the design's own (made into `namespace:name`), or the id of something the project already defines.
//!
//! What one design entry becomes, in two or three packages under one shared name:
//! - a noun, fact, unit, resource, event and place: the world's vocabulary and state (`entity_types`,
//!   `predicates`, `units`, `resources`, `event_types`, `entities`);
//! - an action: the world's action (`world_actions`: what may change, with its precondition and effects) and the
//!   actors' action that performs it (`actions`), both naming the one event;
//! - an actor, a goal and the archetypes they name: the actors' roster (`actors`, `goals`, `archetypes`);
//! - a development: the narrative's graph (`graphs`), whose steps wait for the same events and whose roles are of
//!   the world's types.
//!
//! Nothing is substituted in silence. A definition the project already has exactly is linked and not proposed
//! again; one it has differently is an `INCOMPATIBLE_ASSUMPTION` and the project's stays; a name nothing defines
//! is an `UNRESOLVED_REFERENCE`; a section, a key or a form the generator does not read is an
//! `UNSUPPORTED_CONSTRUCT`. The entry a finding is in is not proposed in any form, and neither is an entry that
//! needs it. What the generator had to decide that the design did not say is listed under `assumptions`.
//!
//! The proposal (`scribe.generation_proposal`): `id` (the hash of its content), `provenance` (the generator, the
//! input's hash and source, and the document it was made against), `changes` (each `{id, op, section, entry_id,
//! package, engine, from, requires, entry}`), `links` (each shared symbol with what defines it and what uses it,
//! by package), `assumptions` and `diagnostics`. `apply` takes a decision: all of it, the changes named, or none.
//! It refuses a proposal made against another document (`STALE_PROPOSAL`), one whose content is not what its id
//! says (`PROPOSAL_CHANGED`), a change without the changes it needs (`MISSING_REQUIREMENT`), and a result the
//! engines' validation refuses (`VALIDATION_FAILED`); a refusal leaves the document as it was. What was accepted is
//! recorded in the document's `generated` section: the proposal, the input's hash and source, the changes accepted
//! and left, and the assumptions about what was accepted.

use crate::workspace::{list, text, uses};
use crate::world::{Diagnostic, Severity};
use nexus::{json, SymbolKind, Value, Vocabulary};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const DESIGN_FORMAT: &str = "scribe.design";
pub const DESIGN_FORMAT_VERSION: i64 = 1;
pub const PROPOSAL_FORMAT: &str = "scribe.generation_proposal";
pub const PROPOSAL_FORMAT_VERSION: i64 = 1;
pub const GENERATOR: &str = "scribe.generate";
/// The project document's section that records what was accepted from which proposal.
pub const GENERATED_SECTION: &str = "generated";

pub const UNRESOLVED_REFERENCE: &str = "UNRESOLVED_REFERENCE";
pub const INCOMPATIBLE_ASSUMPTION: &str = "INCOMPATIBLE_ASSUMPTION";
pub const UNSUPPORTED_CONSTRUCT: &str = "UNSUPPORTED_CONSTRUCT";

/// The sections of a design the generator reads.
const SECTIONS: [&str; 10] = ["units", "nouns", "facts", "resources", "places", "events", "actions", "actors", "goals", "developments"];
const FACT_TYPES: [&str; 3] = ["bool", "int", "string"];

/// What the generator proposes for one design against one project document.
#[derive(Clone, Debug, PartialEq)]
pub struct GenerationProposal {
    /// The hash of the proposal's content: what `apply` checks the reviewed proposal by.
    pub id: String,
    pub provenance: Value,
    pub changes: Vec<Value>,
    pub links: Vec<Value>,
    pub assumptions: Vec<Value>,
    pub diagnostics: Vec<Value>,
}

impl GenerationProposal {
    fn content(&self) -> Value {
        Value::map([
            ("provenance", self.provenance.clone()),
            ("changes", Value::List(self.changes.clone())),
            ("links", Value::List(self.links.clone())),
            ("assumptions", Value::List(self.assumptions.clone())),
            ("diagnostics", Value::List(self.diagnostics.clone())),
        ])
    }

    /// Sets the id to the hash of the content. Whatever writes a proposal seals it; `apply` refuses one whose id
    /// is not its content's.
    pub fn seal(&mut self) {
        self.id = json::hash(&self.content());
    }

    pub fn errors(&self) -> usize {
        self.diagnostics.iter().filter(|d| text(d, "severity") == "error").count()
    }

    /// The packages the changes are in, in name order.
    pub fn packages(&self) -> Vec<String> {
        self.changes.iter().map(|c| text(c, "package").to_string()).filter(|p| p != "project").collect::<BTreeSet<_>>().into_iter().collect()
    }

    pub fn to_value(&self) -> Value {
        let Value::Map(mut m) = self.content() else { unreachable!("the content is a map") };
        m.insert("format".into(), PROPOSAL_FORMAT.into());
        m.insert("format_version".into(), PROPOSAL_FORMAT_VERSION.into());
        m.insert("id".into(), self.id.as_str().into());
        m.insert(
            "summary".into(),
            Value::map([
                ("changes", (self.changes.len() as i64).into()),
                ("packages", Value::List(self.packages().iter().map(|p| p.as_str().into()).collect())),
                ("assumptions", (self.assumptions.len() as i64).into()),
                ("errors", (self.errors() as i64).into()),
            ]),
        );
        Value::Map(m)
    }

    pub fn from_value(v: &Value) -> Result<GenerationProposal, String> {
        if text(v, "format") != PROPOSAL_FORMAT || v.get("format_version").and_then(Value::as_int) != Some(PROPOSAL_FORMAT_VERSION) {
            return Err(format!("not a {PROPOSAL_FORMAT} of version {PROPOSAL_FORMAT_VERSION}"));
        }
        let rows = |k: &str| v.get(k).and_then(Value::as_list).map(<[Value]>::to_vec).ok_or_else(|| format!("the proposal has no {k}"));
        Ok(GenerationProposal {
            id: text(v, "id").to_string(),
            provenance: v.get("provenance").cloned().ok_or("the proposal has no provenance")?,
            changes: rows("changes")?,
            links: rows("links")?,
            assumptions: rows("assumptions")?,
            diagnostics: rows("diagnostics")?,
        })
    }

    /// The proposal as an author reads it: each change with its package and where in the design it comes from, each
    /// definition linked to the project, each assumption and each finding.
    pub fn review(&self) -> String {
        let mut out = Vec::new();
        let (base, source) = (self.provenance.get("base").cloned().unwrap_or(Value::Null), self.provenance.get("source").cloned().unwrap_or(Value::Null));
        out.push(format!("proposal {} for {} {} from {:?} ({})", &self.id[..self.id.len().min(12)], text(&base, "project"), text(&base, "version"), text(&source, "title"), text(&source, "ref")));
        for c in &self.changes {
            let needs: Vec<&str> = list(c, "requires").iter().filter_map(Value::as_str).collect();
            out.push(format!("  + {} {}  (from {}{})", text(c, "package"), text(c, "id"), text(c, "from"), if needs.is_empty() { String::new() } else { format!("; needs {}", needs.join(", ")) }));
        }
        for l in self.links.iter().filter(|l| !text(l, "defined_by").contains('/')) {
            out.push(format!("  = {} {} is the {}'s", text(l, "kind"), text(l, "symbol"), text(l, "defined_by")));
        }
        for a in &self.assumptions {
            let about: Vec<&str> = list(a, "about").iter().filter_map(Value::as_str).collect();
            out.push(format!("  assumption {}: {} [{}]", text(a, "id"), text(a, "text"), about.join(", ")));
        }
        for d in &self.diagnostics {
            out.push(format!("  {} {} {}: {}", text(d, "severity"), text(d, "code"), text(d, "path"), text(d, "message")));
        }
        out.push(format!("{} change(s) in {}; {} assumption(s); {} error(s)", self.changes.len(), self.packages().join(", "), self.assumptions.len(), self.errors()));
        out.join("\n")
    }
}

/// What the author decides about a proposal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    AcceptAll,
    /// The changes named, by id; each needs the changes it requires to be named too.
    Accept(Vec<String>),
    Reject,
}

impl Decision {
    /// The decision a request states: `{"accept": "all"}`, `{"accept": ["id", ...]}` or `{"reject": true}`.
    pub fn from_value(v: &Value) -> Result<Decision, String> {
        match (v.get("accept"), v.get("reject")) {
            (None, Some(Value::Bool(true))) => Ok(Decision::Reject),
            (Some(Value::Str(s)), None) if s == "all" => Ok(Decision::AcceptAll),
            (Some(Value::List(ids)), None) => ids.iter().map(|i| i.as_str().map(str::to_string).ok_or_else(|| "accept lists change ids".to_string())).collect::<Result<Vec<_>, _>>().map(Decision::Accept),
            _ => Err("say what to do with the proposal: \"accept\": \"all\", \"accept\": [change ids] or \"reject\": true".into()),
        }
    }
}

/// What `apply` did.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// The document after the decision: the one given, when nothing was accepted.
    pub doc: Value,
    /// The changes applied, in the proposal's order.
    pub applied: Vec<String>,
    /// The changes of the proposal not applied.
    pub left: Vec<String>,
    /// What the engines' validation says of the result (no errors: a result with new errors is refused).
    pub diagnostics: Vec<Diagnostic>,
}

/// One thing a design reference resolved to: where it is defined and what a use of it needs accepted first.
#[derive(Clone, Debug)]
struct Def {
    id: String,
    /// The change that defines it, when the proposal does; none when the project does.
    change: Option<String>,
}

#[derive(Clone, Debug)]
struct Noun {
    def: Def,
    holds: bool,
    /// The facts of the noun and their types.
    facts: BTreeMap<String, String>,
    /// The change proposing each fact's predicate (`predicates/<fact>`), when proposed; `None` when existing.
    fact_changes: BTreeMap<String, Option<String>>,
}

#[derive(Clone, Debug)]
struct Place {
    def: Def,
    noun: Noun,
}

#[derive(Clone, Debug)]
struct Event {
    def: Def,
    fields: Vec<String>,
}

/// What adding an entry came to.
enum Added {
    /// A new change, by id.
    Change(String),
    /// The project already has exactly this.
    Linked,
    /// The project has it differently; said, and nothing proposed.
    Conflict,
}

enum AddCheck {
    New,
    Linked,
    Conflict,
}

#[derive(Clone)]
struct GenSnap {
    changes: Vec<Value>,
    defined: BTreeMap<(&'static str, String), String>,
    used: BTreeMap<(&'static str, String), BTreeSet<String>>,
    assumptions: BTreeMap<String, (String, BTreeSet<String>)>,
}

struct Gen<'a> {
    dir: Option<&'a Path>,
    /// The project's own document before composing imports (for checking module activation through `build_in`).
    local_doc: &'a Value,
    /// The project document with its imports in place: what references resolve against.
    doc: &'a Value,
    vocab: Vocabulary,
    /// The `section/id` entries of the document that are imported definitions.
    imported: BTreeSet<String>,
    ns: String,
    changes: Vec<Value>,
    /// What defines each shared symbol the proposal touches: a change id, `project` or `import`.
    defined: BTreeMap<(&'static str, String), String>,
    used: BTreeMap<(&'static str, String), BTreeSet<String>>,
    /// Assumptions by key: the words and the changes they are about.
    assumptions: BTreeMap<String, (String, BTreeSet<String>)>,
    diagnostics: Vec<Value>,
    /// Cached baseline build for checking whether activating an inactive module introduces validation errors.
    base_build: Option<crate::Build>,
    /// Cached outcome of activating an inactive module (`Ok(())` when valid, `Err(reasons)` on regressions).
    module_checks: BTreeMap<String, Result<(), Vec<String>>>,
}

fn package_of(section: &str) -> (&'static str, &'static str) {
    match section {
        "units" | "entity_types" | "predicates" | "resources" | "event_types" | "entities" | "world_actions" => ("world", "edict"),
        "actions" | "goals" | "archetypes" | "actors" | "perception" => ("actors", "animus"),
        "graphs" => ("narrative", "omen"),
        _ => ("project", "scribe"),
    }
}

fn symbol_kind(section: &str) -> Option<SymbolKind> {
    Some(match section {
        "units" => SymbolKind::Unit,
        "entity_types" => SymbolKind::EntityType,
        "predicates" => SymbolKind::Predicate,
        "resources" => SymbolKind::Resource,
        "event_types" => SymbolKind::Event,
        "world_actions" | "actions" => SymbolKind::Action,
        _ => return None,
    })
}

fn fits(ty: &str, v: &Value) -> bool {
    match ty {
        "bool" => matches!(v, Value::Bool(_)),
        "int" => matches!(v, Value::Int(_)),
        "string" => matches!(v, Value::Str(_)),
        _ => false,
    }
}

fn strs(v: &Value, key: &str) -> Vec<String> {
    list(v, key).iter().filter_map(Value::as_str).map(str::to_string).collect()
}

fn label_of(e: &Value) -> String {
    match text(e, "label") {
        "" => {
            let name = text(e, "name").rsplit(':').next().unwrap_or("").replace('_', " ");
            let mut c = name.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        }
        l => l.to_string(),
    }
}

impl<'a> Gen<'a> {
    fn diag(&mut self, code: &str, path: impl Into<String>, message: impl Into<String>) {
        self.diagnostics.push(Value::map([("severity", "error".into()), ("code", code.into()), ("path", path.into().as_str().into()), ("message", message.into().as_str().into())]));
    }

    fn assume(&mut self, key: &str, words: impl Into<String>, about: &str) {
        self.assumptions.entry(key.to_string()).or_insert_with(|| (words.into(), BTreeSet::new())).1.insert(about.to_string());
    }

    /// A design name as a shared id: its own when it has a namespace already, else in the design's.
    fn qualify(&self, name: &str) -> String {
        if name.contains(':') {
            name.to_string()
        } else {
            format!("{}:{name}", self.ns)
        }
    }

    fn existing(&self, section: &str, id: &str) -> Option<&'a Value> {
        list(self.doc, section).iter().find(|e| text(e, "id") == id)
    }

    fn origin(&self, section: &str, id: &str) -> &'static str {
        if self.imported.contains(&format!("{section}/{id}")) {
            "import"
        } else {
            "project"
        }
    }

    /// Notes that a change uses a shared symbol.
    fn link(&mut self, kind: SymbolKind, id: &str, by: &str) {
        self.used.entry((kind.as_str(), id.to_string())).or_default().insert(by.to_string());
    }

    /// Records that a change uses a shared symbol, attributing it to the change that defines it or its true
    /// origin (`"import"` or `"project"`).
    fn link_def(&mut self, kind: SymbolKind, section: &str, def: &Def, by: &str) {
        let origin = self.origin(section, &def.id);
        self.defined
            .entry((kind.as_str(), def.id.clone()))
            .or_insert_with(|| def.change.clone().unwrap_or_else(|| origin.to_string()));
        self.link(kind, &def.id, by);
    }

    fn snapshot(&self) -> GenSnap {
        GenSnap {
            changes: self.changes.clone(),
            defined: self.defined.clone(),
            used: self.used.clone(),
            assumptions: self.assumptions.clone(),
        }
    }

    fn rollback(&mut self, snap: GenSnap) {
        self.changes = snap.changes;
        self.defined = snap.defined;
        self.used = snap.used;
        self.assumptions = snap.assumptions;
    }

    /// Checks whether an entry for `section` would be added, linked to an exact match, or conflict (recording
    /// `INCOMPATIBLE_ASSUMPTION` at `from`) without mutating `changes`, `defined`, `used`, or `assumptions`.
    fn check_add(&mut self, section: &str, entry: &Value, from: &str) -> AddCheck {
        let id = text(entry, "id").to_string();
        let kind = symbol_kind(section);
        if let Some(have) = self.existing(section, &id) {
            let origin = self.origin(section, &id);
            if *have == *entry {
                return AddCheck::Linked;
            }
            let differs: Vec<String> = entry
                .as_map()
                .into_iter()
                .flatten()
                .filter(|(k, v)| have.get(k) != Some(v))
                .map(|(k, v)| format!("{k}: the design assumes {}, the {origin} has {}", json::encode(v), have.get(k).map_or("nothing".to_string(), json::encode)))
                .chain(have.as_map().into_iter().flatten().filter(|(k, _)| entry.get(k).is_none()).map(|(k, v)| format!("{k}: the {origin} has {}, which the design does not state", json::encode(v))))
                .collect();
            self.diag(INCOMPATIBLE_ASSUMPTION, from, format!("{section}/{id} is already defined by the {origin}, differently ({}); the {origin}'s definition stays and nothing is proposed in its place", differs.join("; ")));
            return AddCheck::Conflict;
        }
        // A name of the same kind that another section of the project defines (a world action and an actor's action
        // share one kind) is one identity: it is not defined a second time.
        if let Some(k) = kind.filter(|k| self.vocab.contains(*k, &id)) {
            self.diag(INCOMPATIBLE_ASSUMPTION, from, format!("the project's vocabulary already has a {} named {id}, defined elsewhere; a second definition of one name is not proposed", k.as_str()));
            return AddCheck::Conflict;
        }
        let change = format!("{section}/{id}");
        if self.changes.iter().any(|c| text(c, "id") == change) {
            self.diag(INCOMPATIBLE_ASSUMPTION, from, format!("{change} is already proposed from another part of the design; one name has one definition"));
            return AddCheck::Conflict;
        }
        AddCheck::New
    }

    /// Proposes an entry for a section, unless the project already has that id: exactly (linked) or differently
    /// (an incompatible assumption at `from`, and the project's stays).
    fn add(&mut self, section: &str, entry: Value, from: &str, requires: &[Option<String>]) -> Added {
        self.add_with_modules(section, entry, from, requires, &[])
    }

    /// As [`add`](Self::add), also requiring activation of any `extra_modules` whose built-in vocabulary or runtime
    /// the entry depends on (for example, `world` for EDICT's built-in `entity.attribute_set` or `core:emit`).
    fn add_with_modules(&mut self, section: &str, entry: Value, from: &str, requires: &[Option<String>], extra_modules: &[&str]) -> Added {
        let id = text(&entry, "id").to_string();
        let kind = symbol_kind(section);
        match self.check_add(section, &entry, from) {
            AddCheck::Conflict => return Added::Conflict,
            AddCheck::Linked => {
                if let Some(k) = kind {
                    let origin = self.origin(section, &id);
                    self.defined.insert((k.as_str(), id), origin.to_string());
                }
                return Added::Linked;
            }
            AddCheck::New => {}
        }
        let change = format!("{section}/{id}");
        let (package, engine) = package_of(section);
        let mut needs: BTreeSet<String> = requires.iter().flatten().cloned().collect();
        let mut needed_modules: Vec<&str> = Vec::new();
        if matches!(package, "world" | "actors" | "narrative") {
            needed_modules.push(package);
        }
        for &m in extra_modules {
            if !needed_modules.contains(&m) {
                needed_modules.push(m);
            }
        }
        let snap = self.snapshot();
        let module_from = from.split('/').next().unwrap_or(from);
        for m in needed_modules {
            match self.module(m, from, module_from) {
                Ok(Some(mc)) => {
                    needs.insert(mc);
                }
                Ok(None) => {}
                Err(()) => {
                    self.rollback(snap);
                    return Added::Conflict;
                }
            }
        }
        self.changes.push(Value::map([
            ("id", change.as_str().into()),
            ("op", "add".into()),
            ("section", section.into()),
            ("entry_id", id.as_str().into()),
            ("package", package.into()),
            ("engine", engine.into()),
            ("from", from.into()),
            ("requires", Value::List(needs.iter().map(|n| n.as_str().into()).collect())),
            ("entry", entry),
        ]));
        if let Some(k) = kind {
            self.defined.insert((k.as_str(), id), change.clone());
        }
        Added::Change(change)
    }

    /// Checks whether turning on an inactive `module` on the project introduces validation regressions.
    /// Returns `Ok(false)` when already active, `Ok(true)` when inactive and safe to activate, or `Err(())` after
    /// recording `INCOMPATIBLE_ASSUMPTION` at `diag_at` (CG-007, CG-008).
    fn check_module(&mut self, module: &str, diag_at: &str) -> Result<bool, ()> {
        if uses(self.doc, module) {
            return Ok(false);
        }
        if !self.module_checks.contains_key(module) {
            let outcome = match self.local_doc.get("modules") {
                Some(v) if !matches!(v, Value::Map(_)) => Err(vec!["modules of the document is not a map".to_string()]),
                _ => {
                    let mut with_mod = self.local_doc.clone();
                    if let Value::Map(m) = &mut with_mod {
                        if let Value::Map(flags) = m.entry("modules".into()).or_insert_with(|| Value::Map(BTreeMap::new().into())) {
                            flags.insert(module.into(), true.into());
                        }
                    }
                    let dir = self.dir;
                    let local_doc = self.local_doc;
                    let before = self.base_build.get_or_insert_with(|| crate::build_in(dir, local_doc));
                    let after = crate::build_in(dir, &with_mod);
                    let regs = validation_regressions(before, &after);
                    if regs.is_empty() {
                        Ok(())
                    } else {
                        Err(regs.into_iter().map(|(_, path, msg)| format!("{path}: {msg}")).collect())
                    }
                }
            };
            self.module_checks.insert(module.to_string(), outcome);
        }
        match &self.module_checks[module] {
            Ok(()) => Ok(true),
            Err(reasons) => {
                let summary = reasons.join("; ");
                self.diag(
                    INCOMPATIBLE_ASSUMPTION,
                    diag_at,
                    format!(
                        "this entry needs the {module} module, which the project does not use; turning it on fails validation on the project's existing definitions ({summary}), and a proposal of additions does not alter or remove existing definitions"
                    ),
                );
                Err(())
            }
        }
    }

    /// Proposes turning a module on, when content or built-in references need it and the project does not use it
    /// (CG-002, CG-010). Returns `Err(())` if activating the module fails validation on existing project content.
    fn module(&mut self, module: &str, diag_at: &str, from: &str) -> Result<Option<String>, ()> {
        if !self.check_module(module, diag_at)? {
            return Ok(None);
        }
        let change = format!("modules/{module}");
        if !self.changes.iter().any(|c| text(c, "id") == change) {
            self.changes.push(Value::map([
                ("id", change.as_str().into()),
                ("op", "set".into()),
                ("section", "modules".into()),
                ("entry_id", module.into()),
                ("package", "project".into()),
                ("engine", "scribe".into()),
                ("from", from.into()),
                ("requires", Value::List(vec![])),
                ("value", true.into()),
            ]));
            self.assume(&format!("module:{module}"), format!("the project does not use the {module} module; it is turned on because the design needs it"), &change);
        }
        Ok(Some(change))
    }

    /// Whether an entry of a section can be read: an object with a name and no key the generator does not read.
    fn readable(&mut self, section: &str, at: &str, e: &Value, allowed: &[&str]) -> bool {
        let Some(m) = e.as_map() else {
            self.diag(UNSUPPORTED_CONSTRUCT, at, format!("an entry of {section} is an object"));
            return false;
        };
        let mut ok = true;
        for k in m.keys().filter(|k| !allowed.contains(&k.as_str())) {
            self.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/{k}"), format!("{k:?} is not something the generator reads in {section} (it reads {}); nothing is generated from the entry it is in", allowed.join(", ")));
            ok = false;
        }
        if text(e, "name").is_empty() {
            self.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/name"), format!("an entry of {section} needs a name"));
            ok = false;
        }
        ok
    }

    /// The entries of a section that can be read, with their index; a name stated twice is taken from neither.
    fn entries(&mut self, design: &'a Value, section: &str, allowed: &[&str]) -> Vec<(usize, &'a Value)> {
        let all = list(design, section);
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        all.iter().for_each(|e| *count.entry(text(e, "name")).or_default() += 1);
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut out = Vec::new();
        for (i, e) in all.iter().enumerate() {
            let at = format!("{section}/{i}");
            let ok = self.readable(section, &at, e, allowed);
            let name = text(e, "name");
            if !name.is_empty() && count[name] > 1 {
                if !seen.insert(name) {
                    self.diag(INCOMPATIBLE_ASSUMPTION, at, format!("{section} names {name:?} more than once; one name has one definition, so neither is taken"));
                }
                continue;
            }
            if ok {
                out.push((i, e));
            }
        }
        out
    }

    /// A noun the project already defines, by id: its entity type as the document has it.
    fn project_noun(&self, id: &str) -> Option<Noun> {
        self.vocab.get(SymbolKind::EntityType, id)?;
        let t = self.existing("entity_types", id)?;
        Some(Noun {
            def: Def { id: id.to_string(), change: None },
            holds: t.get("holds_resources") == Some(&Value::Bool(true)),
            facts: list(t, "attributes").iter().map(|a| (text(a, "key").to_string(), text(a, "type").to_string())).collect(),
            fact_changes: BTreeMap::new(),
        })
    }

    fn project_place(&self, id: &str) -> Option<Place> {
        let e = self.existing("entities", id)?;
        Some(Place { def: Def { id: id.to_string(), change: None }, noun: self.project_noun(text(e, "type"))? })
    }

    /// The facts a design entry states of a noun (`{fact: value}`), checked against the noun: an unknown fact is
    /// unresolved, a value of another type is an incompatible assumption.
    fn facts_of(&mut self, noun: &Noun, stated: Option<&Value>, at: &str) -> Option<BTreeMap<nexus::Text, Value>> {
        let mut out = BTreeMap::new();
        let mut ok = true;
        for (k, v) in stated.and_then(Value::as_map).into_iter().flatten() {
            match noun.facts.get(k.as_str()) {
                None => {
                    self.diag(UNRESOLVED_REFERENCE, format!("{at}/{k}"), format!("{k:?} is not a fact of {}; it has {}", noun.def.id, if noun.facts.is_empty() { "none".to_string() } else { noun.facts.keys().cloned().collect::<Vec<_>>().join(", ") }));
                    ok = false;
                }
                Some(ty) if !fits(ty, v) => {
                    self.diag(INCOMPATIBLE_ASSUMPTION, format!("{at}/{k}"), format!("{k} of {} is {ty}, and the design gives it {}", noun.def.id, json::encode(v)));
                    ok = false;
                }
                Some(_) => {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        ok.then_some(out)
    }
}

/// The proposal for a design against a project document. Nothing is changed: the proposal is data to review.
pub fn propose(doc: &Value, design: &Value) -> GenerationProposal {
    propose_in(None, doc, design)
}

/// As `propose`, for a project in a folder: its imports are resolved, so the design may name what they define.
pub fn propose_in(dir: Option<&Path>, doc: &Value, design: &Value) -> GenerationProposal {
    let composed = crate::imports::resolve(dir, doc).compose(doc);
    let project = doc.get("project").cloned().unwrap_or(Value::Null);
    let provenance = Value::map([
        ("generator", GENERATOR.into()),
        ("generator_version", env!("CARGO_PKG_VERSION").into()),
        ("input_format", design.get("format").cloned().unwrap_or(Value::Null)),
        ("input_hash", json::hash(design).as_str().into()),
        ("source", design.get("source").cloned().unwrap_or(Value::Null)),
        ("base", Value::map([("project", text(&project, "id").into()), ("version", text(&project, "version").into()), ("doc_hash", json::hash(doc).as_str().into())])),
    ]);
    let mut g = Gen {
        dir,
        local_doc: doc,
        doc: &composed,
        vocab: crate::symbols::project_vocabulary(&composed).0,
        imported: crate::imports::resolved_entries(&composed),
        ns: String::new(),
        changes: Vec::new(),
        defined: BTreeMap::new(),
        used: BTreeMap::new(),
        assumptions: BTreeMap::new(),
        diagnostics: Vec::new(),
        base_build: None,
        module_checks: BTreeMap::new(),
    };
    generate(&mut g, design);
    let links = g
        .defined
        .iter()
        .map(|((kind, id), by)| {
            let users = g.used.get(&(*kind, id.clone())).cloned().unwrap_or_default();
            let package = |change: &str| g.changes.iter().find(|c| text(c, "id") == change).map(|c| text(c, "package").to_string());
            let packages: BTreeSet<String> = users.iter().filter_map(|u| package(u)).chain(package(by)).collect();
            Value::map([
                ("kind", (*kind).into()),
                ("symbol", id.as_str().into()),
                ("defined_by", by.as_str().into()),
                ("used_by", Value::List(users.iter().map(|u| u.as_str().into()).collect())),
                ("packages", Value::List(packages.iter().map(|p| p.as_str().into()).collect())),
            ])
        })
        .collect();
    let assumptions = g
        .assumptions
        .iter()
        .enumerate()
        .map(|(n, (key, (words, about)))| Value::map([("id", format!("a{}", n + 1).as_str().into()), ("key", key.as_str().into()), ("text", words.as_str().into()), ("about", Value::List(about.iter().map(|c| c.as_str().into()).collect()))]))
        .collect();
    let mut p = GenerationProposal { id: String::new(), provenance, changes: g.changes, links, assumptions, diagnostics: g.diagnostics };
    p.seal();
    p
}

fn generate<'a>(g: &mut Gen<'a>, design: &'a Value) {
    // ---- the envelope: a design of the version this generator reads, and nothing else read as one.
    if text(design, "format") != DESIGN_FORMAT {
        g.diag(UNSUPPORTED_CONSTRUCT, "format", format!("the input is not a {DESIGN_FORMAT} document; nothing is generated from it"));
        return;
    }
    if design.get("format_version").and_then(Value::as_int) != Some(DESIGN_FORMAT_VERSION) {
        g.diag(UNSUPPORTED_CONSTRUCT, "format_version", format!("the generator reads {DESIGN_FORMAT} version {DESIGN_FORMAT_VERSION}; nothing is generated from another version"));
        return;
    }
    for key in design.as_map().into_iter().flatten().map(|(k, _)| k.as_str()) {
        if !["format", "format_version", "source", "namespace", "assumes"].contains(&key) && !SECTIONS.contains(&key) {
            g.diag(UNSUPPORTED_CONSTRUCT, key, format!("{key:?} is not a section the generator reads (it reads {}); nothing is generated from it", SECTIONS.join(", ")));
        }
    }
    let project = g.doc.get("project").cloned().unwrap_or(Value::Null);
    g.ns = match text(design, "namespace") {
        "" => text(&project, "id").split(':').next().unwrap_or("local").to_string(),
        ns if ns.contains(':') => {
            g.diag(UNSUPPORTED_CONSTRUCT, "namespace", "a namespace is one word without a colon; nothing is generated");
            return;
        }
        ns => ns.to_string(),
    };
    let no_namespace = text(design, "namespace").is_empty();
    // What the design takes the project to be.
    for (k, v) in design.get("assumes").and_then(Value::as_map).into_iter().flatten() {
        match k.as_str() {
            "profile" if v.as_str() == Some(text(&project, "profile")) => {}
            "profile" => g.diag(INCOMPATIBLE_ASSUMPTION, "assumes/profile", format!("the design assumes the world profile {}, and the project's is {:?}; the project's profile is not changed", json::encode(v), text(&project, "profile"))),
            other => g.diag(UNSUPPORTED_CONSTRUCT, format!("assumes/{other}"), format!("{other:?} is not an assumption the generator can check (it checks profile)")),
        }
    }

    // ---- units
    let mut units: BTreeMap<String, Def> = BTreeMap::new();
    for (i, e) in g.entries(design, "units", &["name", "label"]) {
        let (at, id) = (format!("units/{i}"), text(e, "name").to_string());
        match g.add("units", Value::map([("id", id.as_str().into()), ("label", label_of(e).as_str().into())]), &at, &[]) {
            Added::Change(c) => drop(units.insert(id.clone(), Def { id, change: Some(c) })),
            Added::Linked => drop(units.insert(id.clone(), Def { id, change: None })),
            Added::Conflict => {}
        }
    }

    // ---- facts, by the noun they are of; then nouns as entity types and facts as predicates
    let fact_entries = g.entries(design, "facts", &["name", "of", "type"]);
    let noun_entries = g.entries(design, "nouns", &["name", "label", "holds_resources"]);
    let noun_names: BTreeSet<&str> = list(design, "nouns").iter().map(|n| text(n, "name")).collect();
    let mut facts_by_noun: BTreeMap<String, Vec<(usize, String, String)>> = BTreeMap::new();
    let mut predicate_type: BTreeMap<String, String> = BTreeMap::new();
    // A design fact names a noun of the design; a fact on a type the project defines would change that definition.
    for (i, f) in fact_entries {
        let (at, name, of, ty) = (format!("facts/{i}"), text(f, "name"), text(f, "of"), text(f, "type"));
        if !FACT_TYPES.contains(&ty) {
            g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/type"), format!("a fact is {}; {ty:?} is not a type the world keeps, and no other type is put in its place", FACT_TYPES.join(", ")));
            continue;
        }
        if !noun_names.contains(of) {
            let known = g.vocab.contains(SymbolKind::EntityType, of);
            g.diag(
                if known { UNSUPPORTED_CONSTRUCT } else { UNRESOLVED_REFERENCE },
                format!("{at}/of"),
                if known { format!("{of} is defined by the project; a fact added to it would change that definition, which a proposal of additions does not do") } else { format!("no noun {of:?} in the design") },
            );
            continue;
        }
        let have = g.existing("predicates", name).map(|p| text(p, "type").to_string());
        match predicate_type.get(name).cloned().or(have) {
            Some(other) if other != ty => {
                g.diag(INCOMPATIBLE_ASSUMPTION, at, format!("the fact {name} is {other} elsewhere and {ty} here; one name has one type"));
                continue;
            }
            _ => drop(predicate_type.insert(name.to_string(), ty.to_string())),
        }
        facts_by_noun.entry(of.to_string()).or_default().push((i, name.to_string(), ty.to_string()));
    }
    let mut nouns: BTreeMap<String, Noun> = BTreeMap::new();
    for (i, n) in noun_entries {
        let (at, name) = (format!("nouns/{i}"), text(n, "name"));
        let id = g.qualify(name);
        // Check each fact's predicate compatibility before constructing the entity type so a conflicting predicate is
        // never proposed as an attribute of the noun or as a fact for dependent places/actions/goals/actors (CG-008).
        let mut valid_facts: Vec<(usize, String, String, Value, bool)> = Vec::new();
        for (fi, k, ty) in facts_by_noun.get(name).cloned().unwrap_or_default() {
            let predicate = Value::map([("id", k.as_str().into()), ("type", ty.as_str().into())]);
            match g.check_add("predicates", &predicate, &format!("facts/{fi}")) {
                AddCheck::New => valid_facts.push((fi, k, ty, predicate, true)),
                AddCheck::Linked => valid_facts.push((fi, k, ty, predicate, false)),
                AddCheck::Conflict => {}
            }
        }
        let holds = n.get("holds_resources") == Some(&Value::Bool(true));
        let entry = Value::map([
            ("id", id.as_str().into()),
            ("label", label_of(n).as_str().into()),
            ("holds_resources", holds.into()),
            ("attributes", Value::List(valid_facts.iter().map(|(_, k, ty, _, _)| Value::map([("key", k.as_str().into()), ("type", ty.as_str().into())])).collect())),
        ]);
        // Any predicate that will be proposed as a new change is required by the entity type that declares it.
        let pred_requires: Vec<Option<String>> = valid_facts.iter().filter(|(_, _, _, _, is_new)| *is_new).map(|(_, k, _, _, _)| Some(format!("predicates/{k}"))).collect();
        let change = match g.add("entity_types", entry, &at, &pred_requires) {
            Added::Change(c) => Some(c),
            Added::Linked => None,
            Added::Conflict => continue,
        };
        // The facts of the noun are predicates of the shared vocabulary: one per name.
        let mut fact_changes = BTreeMap::new();
        for (fi, k, _, predicate, _) in &valid_facts {
            match g.add("predicates", predicate.clone(), &format!("facts/{fi}"), &[]) {
                Added::Change(pc) => {
                    if let Some(t) = &change {
                        g.link(SymbolKind::Predicate, k, t);
                    }
                    fact_changes.insert(k.clone(), Some(pc));
                }
                Added::Linked => {
                    if let Some(t) = &change {
                        g.link(SymbolKind::Predicate, k, t);
                    }
                    fact_changes.insert(k.clone(), None);
                }
                Added::Conflict => {}
            }
        }
        nouns.insert(
            name.to_string(),
            Noun {
                def: Def { id, change },
                holds,
                facts: valid_facts.into_iter().map(|(_, k, ty, _, _)| (k, ty)).collect(),
                fact_changes,
            },
        );
    }
    // A noun by the design's name, or by the id of a type the project defines.
    let noun = |g: &Gen<'a>, name: &str| -> Option<Noun> { nouns.get(name).cloned().or_else(|| g.project_noun(name)) };

    // ---- resources
    let mut resources: BTreeMap<String, Def> = BTreeMap::new();
    for (i, r) in g.entries(design, "resources", &["name", "label", "unit"]) {
        let (at, name, unit) = (format!("resources/{i}"), text(r, "name"), text(r, "unit"));
        let id = g.qualify(name);
        let entry = Value::map([("id", id.as_str().into()), ("label", label_of(r).as_str().into()), ("unit", unit.into())]);
        // A resource the project already has is compared as stated, before its unit is looked for.
        let unit_def = match (g.existing("resources", &id).is_some(), units.get(unit).cloned()) {
            (true, _) => None,
            (false, Some(u)) => Some(u),
            (false, None) if g.vocab.contains(SymbolKind::Unit, unit) => Some(Def { id: unit.to_string(), change: None }),
            (false, None) => {
                g.diag(UNRESOLVED_REFERENCE, format!("{at}/unit"), format!("no unit {unit:?} in the design or the project; a resource is counted in a unit, and none is made up for it"));
                continue;
            }
        };
        match g.add("resources", entry, &at, &[unit_def.as_ref().and_then(|u| u.change.clone())]) {
            Added::Change(c) => {
                if let Some(u) = &unit_def {
                    g.link_def(SymbolKind::Unit, "units", u, &c);
                }
                resources.insert(name.to_string(), Def { id, change: Some(c) });
            }
            Added::Linked => drop(resources.insert(name.to_string(), Def { id, change: None })),
            Added::Conflict => {}
        }
    }
    let resource = |g: &Gen<'a>, name: &str| -> Option<Def> { resources.get(name).cloned().or_else(|| g.vocab.contains(SymbolKind::Resource, name).then(|| Def { id: name.to_string(), change: None })) };

    // ---- events
    let mut events: BTreeMap<String, Event> = BTreeMap::new();
    for (i, e) in g.entries(design, "events", &["name", "label", "fields"]) {
        let (at, name) = (format!("events/{i}"), text(e, "name"));
        let id = g.qualify(name);
        let fields = strs(e, "fields");
        if fields.len() != list(e, "fields").len() {
            g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/fields"), "the fields of an event are names; each names an entity the event is about");
            continue;
        }
        let entry = Value::map([
            ("id", id.as_str().into()),
            ("label", label_of(e).as_str().into()),
            ("fields", Value::List(fields.iter().map(|f| Value::map([("name", f.as_str().into()), ("kind", "entity".into())])).collect())),
        ]);
        match g.add("event_types", entry, &at, &[]) {
            Added::Change(c) => {
                if !fields.is_empty() {
                    g.assume("event_fields", "each field of an event names an entity", &c);
                }
                events.insert(name.to_string(), Event { def: Def { id, change: Some(c) }, fields });
            }
            Added::Linked => drop(events.insert(name.to_string(), Event { def: Def { id, change: None }, fields })),
            Added::Conflict => {}
        }
    }
    let event = |g: &Gen<'a>, name: &str| -> Option<Event> {
        events.get(name).cloned().or_else(|| {
            g.vocab.get(SymbolKind::Event, name)?;
            let e = g.existing("event_types", name)?;
            Some(Event { def: Def { id: name.to_string(), change: None }, fields: list(e, "fields").iter().map(|f| text(f, "name").to_string()).collect() })
        })
    };

    // ---- places: things in the world
    let mut places: BTreeMap<String, Place> = BTreeMap::new();
    for (i, p) in g.entries(design, "places", &["name", "noun", "facts", "holds"]) {
        let (at, name) = (format!("places/{i}"), text(p, "name"));
        let Some(kind) = noun(g, text(p, "noun")) else {
            g.diag(UNRESOLVED_REFERENCE, format!("{at}/noun"), format!("no noun {:?} in the design (or one it has could not be generated) and no entity type of that id in the project; the place is not given another kind", text(p, "noun")));
            continue;
        };
        let Some(attrs) = g.facts_of(&kind, p.get("facts"), &format!("{at}/facts")) else { continue };
        let mut balances = BTreeMap::new();
        let mut needs = vec![kind.def.change.clone()];
        let mut attr_preds: Vec<Def> = Vec::new();
        for k in attrs.keys() {
            let pc = kind.fact_changes.get(k.as_str()).cloned().flatten();
            needs.push(pc.clone());
            attr_preds.push(Def { id: k.to_string(), change: pc });
        }
        let mut ok = true;
        let held = p.get("holds").and_then(Value::as_map).cloned().unwrap_or_default();
        if !held.is_empty() && !kind.holds {
            g.diag(INCOMPATIBLE_ASSUMPTION, format!("{at}/holds"), format!("the design has {name} hold resources, and {} does not hold resources", kind.def.id));
            continue;
        }
        let mut held_ids = Vec::new();
        for (r, q) in &held {
            match (resource(g, r), q) {
                (Some(def), Value::Int(n)) if *n >= 0 => {
                    balances.insert(def.id.as_str().into(), q.clone());
                    needs.push(def.change.clone());
                    held_ids.push(def);
                }
                (Some(_), _) => {
                    g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/holds/{r}"), "a quantity held is a whole number, zero or more");
                    ok = false;
                }
                (None, _) => {
                    g.diag(UNRESOLVED_REFERENCE, format!("{at}/holds/{r}"), format!("no resource {r:?} in the design (or it could not be generated) or the project"));
                    ok = false;
                }
            }
        }
        if !ok {
            continue;
        }
        let id = format!("{}:{name}", kind.def.id.rsplit(':').next().unwrap_or(""));
        let entry = Value::map([("id", id.as_str().into()), ("type", kind.def.id.as_str().into()), ("attrs", Value::Map(attrs.into())), ("balances", Value::Map(balances.into()))]);
        let change = match g.add("entities", entry, &at, &needs) {
            Added::Change(c) => {
                g.assume("entity_ids", "a place is given the id noun:name", &c);
                g.link_def(SymbolKind::EntityType, "entity_types", &kind.def, &c);
                for pd in &attr_preds {
                    if pd.change.is_some() || g.existing("predicates", &pd.id).is_some() {
                        g.link_def(SymbolKind::Predicate, "predicates", pd, &c);
                    }
                }
                for r in &held_ids {
                    g.link_def(SymbolKind::Resource, "resources", r, &c);
                }
                Some(c)
            }
            Added::Linked => None,
            Added::Conflict => continue,
        };
        places.insert(name.to_string(), Place { def: Def { id, change }, noun: kind });
    }
    let place = |g: &Gen<'a>, name: &str| -> Option<Place> { places.get(name).cloned().or_else(|| g.project_place(name)) };
    // A statement about a place: `{"place.fact": value}` as `{"entity.fact": value}`, with what it needs (place and predicate).
    let about_places = |g: &mut Gen<'a>, stated: Option<&Value>, at: &str| -> Option<(BTreeMap<nexus::Text, Value>, Vec<Option<String>>, Vec<Def>)> {
        let (mut out, mut needs, mut preds, mut ok) = (BTreeMap::new(), Vec::new(), Vec::new(), true);
        for (k, v) in stated.and_then(Value::as_map).into_iter().flatten() {
            let found = k.rsplit_once('.').and_then(|(p, f)| place(g, p).map(|pl| (pl, f)));
            match found {
                None => {
                    g.diag(UNRESOLVED_REFERENCE, format!("{at}/{k}"), format!("{k:?} names no place.fact of the design (or the place could not be generated) and no entity of the project"));
                    ok = false;
                }
                Some((pl, f)) => match pl.noun.facts.get(f) {
                    None => {
                        g.diag(UNRESOLVED_REFERENCE, format!("{at}/{k}"), format!("{f:?} is not a fact of {}", pl.noun.def.id));
                        ok = false;
                    }
                    Some(ty) if !fits(ty, v) => {
                        g.diag(INCOMPATIBLE_ASSUMPTION, format!("{at}/{k}"), format!("{f} of {} is {ty}, and the design gives it {}", pl.noun.def.id, json::encode(v)));
                        ok = false;
                    }
                    Some(_) => {
                        out.insert(format!("{}.{f}", pl.def.id).into(), v.clone());
                        needs.push(pl.def.change.clone());
                        let pc = pl.noun.fact_changes.get(f).cloned().flatten();
                        needs.push(pc.clone());
                        preds.push(Def { id: f.to_string(), change: pc });
                    }
                },
            }
        }
        ok.then_some((out, needs, preds))
    };

    // ---- actions: the world's action (what may change) and the actors' action that performs it
    // The actors' actions made, with the archetypes that may take them (none named: every archetype).
    let mut actor_actions: Vec<(String, String, Vec<String>)> = Vec::new();
    for (i, a) in g.entries(design, "actions", &["name", "label", "event", "target", "requires", "sets", "by"]) {
        let (at, name) = (format!("actions/{i}"), text(a, "name"));
        let Some(ev) = event(g, text(a, "event")) else {
            g.diag(UNRESOLVED_REFERENCE, format!("{at}/event"), format!("no event {:?} in the design (or it could not be generated) or the project; an action is the event it makes happen", text(a, "event")));
            continue;
        };
        let Some(kind) = noun(g, text(a, "target")) else {
            g.diag(UNRESOLVED_REFERENCE, format!("{at}/target"), format!("no noun {:?} in the design (or it could not be generated) or the project; an action changes a thing of some kind", text(a, "target")));
            continue;
        };
        let Some(field) = ev.fields.first().cloned() else {
            g.diag(INCOMPATIBLE_ASSUMPTION, format!("{at}/event"), format!("the action is done to a {}, and {} has no field to name it", kind.def.id, ev.def.id));
            continue;
        };
        let (Some(requires), Some(sets)) = (g.facts_of(&kind, a.get("requires"), &format!("{at}/requires")), g.facts_of(&kind, a.get("sets"), &format!("{at}/sets"))) else { continue };
        if requires.is_empty() {
            g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/requires"), "an action requires at least one fact of its target: it is how the world permits it and how an actor finds a target");
            continue;
        }
        if sets.is_empty() {
            g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/sets"), "an action sets at least one fact of its target: an action that changes nothing serves no goal");
            continue;
        }
        let by = strs(a, "by");
        let target = Value::map([("event_field", field.as_str().into())]);
        let holds = |k: &nexus::Text, v: &Value| Value::map([("op", "eq".into()), ("args", Value::List(vec![Value::map([("attr", Value::map([("entity", target.clone()), ("key", k.as_str().into())]))]), Value::map([("lit", v.clone())])]))]);
        let mut conditions: Vec<Value> = requires.iter().map(|(k, v)| holds(k, v)).collect();
        let precondition = if conditions.len() == 1 { conditions.remove(0) } else { Value::map([("op", "and".into()), ("args", Value::List(conditions))]) };
        let world_entry = Value::map([
            ("id", ev.def.id.as_str().into()),
            ("label", label_of(a).as_str().into()),
            ("command", "core:emit".into()),
            ("inputs", Value::List(vec![field.as_str().into()])),
            ("precondition", precondition),
            (
                "effects",
                Value::List(sets.iter().map(|(k, v)| Value::map([("type", "core:set_attr".into()), ("args", Value::map([("entity", target.clone()), ("key", k.as_str().into()), ("value", Value::map([("lit", v.clone())]))]))])).collect()),
            ),
        ]);
        let used_fact_keys: BTreeSet<&nexus::Text> = requires.keys().chain(sets.keys()).collect();
        let pred_defs: Vec<Def> = used_fact_keys.iter().map(|k| Def { id: k.to_string(), change: kind.fact_changes.get(k.as_str()).cloned().flatten() }).collect();
        let mut world_needs: Vec<Option<String>> = vec![ev.def.change.clone(), kind.def.change.clone()];
        world_needs.extend(pred_defs.iter().map(|d| d.change.clone()));
        let snap = g.snapshot();
        let world_change = match g.add("world_actions", world_entry, &at, &world_needs) {
            Added::Change(c) => {
                g.assume("world_action", "an action reaches the world as the world action named for its event: the world emits the event when the required facts hold of the target, and sets the facts the action sets", &c);
                g.link_def(SymbolKind::Event, "event_types", &ev.def, &c);
                for pd in &pred_defs {
                    if pd.change.is_some() || g.existing("predicates", &pd.id).is_some() {
                        g.link_def(SymbolKind::Predicate, "predicates", pd, &c);
                    }
                }
                Some(c)
            }
            Added::Linked => None,
            Added::Conflict => {
                g.rollback(snap);
                continue;
            }
        };
        let placeholder = format!("{{{field}}}");
        let (first_fact, first_value) = requires.iter().next().map(|(k, v)| (k.clone(), v.clone())).expect("requires is not empty");
        let actor_id = format!("action:{}", name.rsplit(':').next().unwrap_or(name));
        let actor_entry = Value::map([
            ("id", actor_id.as_str().into()),
            ("label", label_of(a).as_str().into()),
            ("requires", Value::Map(requires.iter().map(|(k, v)| (format!("{placeholder}.{k}").into(), v.clone())).collect())),
            ("produces", Value::Map(sets.iter().map(|(k, v)| (format!("{placeholder}.{k}").into(), v.clone())).collect())),
            ("targets", Value::List(vec![Value::map([("name", field.as_str().into()), ("believed", first_fact.as_str().into()), ("equals", first_value)])])),
            ("performs", Value::map([("command", ev.def.id.as_str().into()), ("params", Value::Map(BTreeMap::from([(field.into(), Value::from(placeholder.as_str()))]).into()))])),
        ]);
        let mut actor_needs: Vec<Option<String>> = vec![world_change.clone(), ev.def.change.clone()];
        actor_needs.extend(pred_defs.iter().map(|d| d.change.clone()));
        match g.add("actions", actor_entry, &at, &actor_needs) {
            Added::Change(c) => {
                g.assume("actor_action", "an actor finds a target for an action among the things it believes the action's first required fact of, and expects the action to set what the design says it sets", &c);
                g.link_def(SymbolKind::Event, "event_types", &ev.def, &c);
                g.link(SymbolKind::Action, &ev.def.id, &c);
                for pd in &pred_defs {
                    if pd.change.is_some() || g.existing("predicates", &pd.id).is_some() {
                        g.link_def(SymbolKind::Predicate, "predicates", pd, &c);
                    }
                }
                if by.is_empty() {
                    g.assume("action_by", "an action that names no archetype may be taken by every archetype of the design", &c);
                }
                actor_actions.push((actor_id, c, by));
            }
            Added::Linked => {}
            Added::Conflict => {
                g.rollback(snap);
            }
        }
    }

    // ---- goals
    let mut goals: Vec<(String, String, String)> = Vec::new();
    for (i, e) in g.entries(design, "goals", &["name", "label", "for", "wants", "urgency"]) {
        let (at, name) = (format!("goals/{i}"), text(e, "name"));
        if text(e, "for").is_empty() {
            g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/for"), "a goal is some archetype's: say whose with \"for\"");
            continue;
        }
        let Some((wants, needs, used_preds)) = about_places(g, e.get("wants"), &format!("{at}/wants")) else { continue };
        if wants.is_empty() {
            g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/wants"), "a goal wants at least one fact of a place");
            continue;
        }
        let urgency = match e.get("urgency") {
            None => 100,
            Some(Value::Int(u)) => *u,
            Some(_) => {
                g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/urgency"), "an urgency is a whole number");
                continue;
            }
        };
        let id = format!("goal:{name}");
        let entry = Value::map([("id", id.as_str().into()), ("label", label_of(e).as_str().into()), ("wants", Value::Map(wants.into())), ("urgency", urgency.into())]);
        if let Added::Change(c) = g.add("goals", entry, &at, &needs) {
            if e.get("urgency").is_none() {
                g.assume("urgency", "a goal that states no urgency has urgency 100", &c);
            }
            for pd in &used_preds {
                if pd.change.is_some() || g.existing("predicates", &pd.id).is_some() {
                    g.link_def(SymbolKind::Predicate, "predicates", pd, &c);
                }
            }
            goals.push((id, c, text(e, "for").to_string()));
        }
    }

    // ---- actors, and the archetypes the validated actors and goals name (CG-008: validate each actor before
    // proposing its entity, its archetype, or turning on the actors module).
    enum ActorBody {
        Existing(Def),
        NewEntity { kind: Noun, id: String, entry: Value },
    }
    struct ValidActor {
        at: String,
        archetype: String,
        body: ActorBody,
        needs: Vec<Option<String>>,
        used_preds: Vec<Def>,
        entry: Value,
    }
    let actor_entries = g.entries(design, "actors", &["name", "label", "is", "noun", "archetype", "believes"]);
    let mut valid_actors: Vec<ValidActor> = Vec::new();
    for (i, a) in actor_entries {
        let (at, name) = (format!("actors/{i}"), text(a, "name"));
        let arch = text(a, "archetype");
        if arch.is_empty() {
            g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/archetype"), "an actor is of an archetype; \"\" is not one the design could make");
            continue;
        }
        // Who the actor is in the world: a place of the design or an entity of the project, or a new thing of a noun.
        let (who_id, body) = match (text(a, "is"), text(a, "noun")) {
            ("", "") | (_, _) if !text(a, "is").is_empty() && !text(a, "noun").is_empty() || text(a, "is").is_empty() && text(a, "noun").is_empty() => {
                g.diag(UNSUPPORTED_CONSTRUCT, at.clone(), "an actor says who it is in the world with exactly one of \"is\" (a place or an entity) and \"noun\" (a new thing of that kind)");
                continue;
            }
            (is, "") => match place(g, is) {
                Some(p) => (p.def.id.clone(), ActorBody::Existing(p.def)),
                None => {
                    g.diag(UNRESOLVED_REFERENCE, format!("{at}/is"), format!("{is:?} is no place of the design (or it could not be generated) and no entity of the project; the actor is not bound to another"));
                    continue;
                }
            },
            (_, of) => {
                let Some(kind) = noun(g, of) else {
                    g.diag(UNRESOLVED_REFERENCE, format!("{at}/noun"), format!("no noun {of:?} in the design (or it could not be generated) or the project"));
                    continue;
                };
                let id = format!("{}:{name}", kind.def.id.rsplit(':').next().unwrap_or(""));
                let entry = Value::map([("id", id.as_str().into()), ("type", kind.def.id.as_str().into()), ("attrs", Value::Map(BTreeMap::new().into())), ("balances", Value::Map(BTreeMap::new().into()))]);
                (id.clone(), ActorBody::NewEntity { kind, id, entry })
            }
        };
        let Some((knows, needs, used_preds)) = about_places(g, a.get("believes"), &format!("{at}/believes")) else { continue };
        let actor_entry = Value::map([
            ("id", format!("agent:{name}").as_str().into()),
            ("archetype", format!("archetype:{arch}").as_str().into()),
            ("entity", who_id.as_str().into()),
            ("knows", Value::Map(knows.into())),
        ]);
        let perception_needs_world = !list(g.doc, "perception").iter().any(|p| text(p, "event_type") == "entity.attribute_set")
            && !g.vocab.contains(SymbolKind::Event, "entity.attribute_set");
        let mut new_entity = false;
        if let ActorBody::NewEntity { entry, .. } = &body {
            match g.check_add("entities", entry, &at) {
                AddCheck::Conflict => continue,
                AddCheck::New => {
                    if g.check_module("world", &at).is_err() {
                        continue;
                    }
                    new_entity = true;
                }
                AddCheck::Linked => {}
            }
        }
        match g.check_add("actors", &actor_entry, &at) {
            AddCheck::Conflict => continue,
            AddCheck::New => {
                if g.check_module("actors", &at).is_err() {
                    continue;
                }
                if perception_needs_world && !new_entity && g.check_module("world", &at).is_err() {
                    continue;
                }
            }
            AddCheck::Linked => {}
        }
        valid_actors.push(ValidActor { at, archetype: arch.to_string(), body, needs, used_preds, entry: actor_entry });
    }
    let mut archetype_names: Vec<String> = Vec::new();
    for name in goals.iter().map(|(_, _, a)| a.clone()).chain(valid_actors.iter().map(|a| a.archetype.clone())) {
        if !archetype_names.contains(&name) {
            archetype_names.push(name);
        }
    }
    let mut archetypes: BTreeMap<String, Def> = BTreeMap::new();
    for name in &archetype_names {
        let id = format!("archetype:{name}");
        let mine: Vec<&(String, String, String)> = goals.iter().filter(|(_, _, a)| a == name).collect();
        let can: Vec<&(String, String, Vec<String>)> = actor_actions.iter().filter(|(_, _, by)| by.is_empty() || by.contains(name)).collect();
        let entry = Value::map([
            ("id", id.as_str().into()),
            ("label", label_of(&Value::map([("name", name.as_str().into())])).as_str().into()),
            ("goals", Value::List(mine.iter().map(|(g, _, _)| g.as_str().into()).collect())),
            ("actions", Value::List(can.iter().map(|(a, _, _)| a.as_str().into()).collect())),
        ]);
        let needs: Vec<Option<String>> = mine.iter().map(|(_, c, _)| Some(c.clone())).chain(can.iter().map(|(_, c, _)| Some(c.clone()))).collect();
        match g.add("archetypes", entry, "actors", &needs) {
            Added::Change(c) => {
                g.assume("archetypes", "an archetype is made for each one the actors and goals name; it pursues the goals that are for it and may take the actions that are by it", &c);
                archetypes.insert(name.clone(), Def { id, change: Some(c) });
            }
            Added::Linked => drop(archetypes.insert(name.clone(), Def { id, change: None })),
            Added::Conflict => {}
        }
    }
    let mut any_actor = None;
    for mut actor in valid_actors {
        let Some(archetype) = archetypes.get(&actor.archetype).cloned() else {
            g.diag(UNRESOLVED_REFERENCE, format!("{}/archetype", actor.at), format!("an actor is of an archetype; {:?} is not one the design could make", actor.archetype));
            continue;
        };
        let snap = g.snapshot();
        let who = match actor.body {
            ActorBody::Existing(def) => def,
            ActorBody::NewEntity { kind, id, entry } => match g.add("entities", entry, &actor.at, &[kind.def.change.clone()]) {
                Added::Change(c) => {
                    g.link_def(SymbolKind::EntityType, "entity_types", &kind.def, &c);
                    Def { id, change: Some(c) }
                }
                Added::Linked => Def { id, change: None },
                Added::Conflict => {
                    g.rollback(snap);
                    continue;
                }
            },
        };
        actor.needs.extend([archetype.change.clone(), who.change.clone()]);
        match g.add("actors", actor.entry, &actor.at, &actor.needs) {
            Added::Change(c) => {
                for pd in &actor.used_preds {
                    if pd.change.is_some() || g.existing("predicates", &pd.id).is_some() {
                        g.link_def(SymbolKind::Predicate, "predicates", pd, &c);
                    }
                }
                any_actor.get_or_insert(c);
            }
            Added::Linked => {}
            Added::Conflict => {
                g.rollback(snap);
            }
        }
    }
    // Actors learn of changes by perceiving them: without a rule for attribute changes they would never see a goal met.
    // The rule references EDICT's built-in `entity.attribute_set`, which `symbols::full_vocabulary` loads only when
    // the `world` module is active, so it also requires `modules/world` unless the event is already declared.
    if let Some(actor) = any_actor {
        if !list(g.doc, "perception").iter().any(|p| text(p, "event_type") == "entity.attribute_set") {
            let payload = |k: &str| Value::map([("payload", k.into())]);
            let entry = Value::map([
                ("id", "perception:attribute".into()),
                ("label", "Seeing a change".into()),
                ("event_type", "entity.attribute_set".into()),
                ("subject", payload("entity")),
                ("predicate", payload("key")),
                ("value", payload("value")),
            ]);
            let extra: &[&str] = if !g.vocab.contains(SymbolKind::Event, "entity.attribute_set") { &["world"] } else { &[] };
            if let Added::Change(c) = g.add_with_modules("perception", entry, "actors", &[], extra) {
                g.assume("perception", "actors see the world's changes of a fact: a perception rule for entity.attribute_set is added, since the project has none and without one an actor never learns that an action worked", &c);
                let _ = actor;
            }
        }
    }

    // ---- developments: the narrative's graphs. A development with a finding in any part is left out whole.
    for (i, d) in g.entries(design, "developments", &["name", "label", "roles", "obligations", "steps"]) {
        let (at, name) = (format!("developments/{i}"), text(d, "name"));
        let before = g.diagnostics.len();
        let mut needs: Vec<Option<String>> = Vec::new();
        let mut uses_events: Vec<Def> = Vec::new();
        let mut uses_types: Vec<Def> = Vec::new();
        let mut uses_world_emit = false;
        // Roles.
        let mut roles: BTreeMap<nexus::Text, Value> = BTreeMap::new();
        for (j, r) in list(d, "roles").iter().enumerate() {
            let rat = format!("{at}/roles/{j}");
            if !g.readable("roles", &rat, r, &["name", "noun", "is"]) {
                continue;
            }
            let Some(kind) = noun(g, text(r, "noun")) else {
                g.diag(UNRESOLVED_REFERENCE, format!("{rat}/noun"), format!("no noun {:?} in the design (or it could not be generated) or the project", text(r, "noun")));
                continue;
            };
            let id = g.qualify(text(r, "name"));
            let mut role = BTreeMap::from([("id".into(), Value::from(id.as_str())), ("entity_type".into(), kind.def.id.as_str().into())]);
            match text(r, "is") {
                "" => drop(role.insert("mode".into(), "dynamic".into())),
                is => match place(g, is) {
                    None => {
                        g.diag(UNRESOLVED_REFERENCE, format!("{rat}/is"), format!("{is:?} is no place of the design (or it could not be generated) and no entity of the project"));
                        continue;
                    }
                    Some(p) if p.noun.def.id != kind.def.id => {
                        g.diag(INCOMPATIBLE_ASSUMPTION, format!("{rat}/is"), format!("the role is a {}, and {} is a {}", kind.def.id, p.def.id, p.noun.def.id));
                        continue;
                    }
                    Some(p) => {
                        role.insert("mode".into(), "fixed".into());
                        role.insert("entity".into(), p.def.id.as_str().into());
                        needs.push(p.def.change.clone());
                    }
                },
            }
            needs.push(kind.def.change.clone());
            uses_types.push(kind.def.clone());
            roles.insert((text(r, "name").to_string()).into(), Value::Map(role.into()));
        }
        // Obligations, by name: checked against the steps below.
        let step_names: BTreeSet<&str> = list(d, "steps").iter().map(|s| text(s, "name")).collect();
        let mut obligations: BTreeMap<String, (String, Vec<String>, Value)> = BTreeMap::new();
        let mut assumed_deadline = false;
        for (j, o) in list(d, "obligations").iter().enumerate() {
            let oat = format!("{at}/obligations/{j}");
            if !g.readable("obligations", &oat, o, &["name", "opened_by", "dispositions", "deadline_ticks"]) {
                continue;
            }
            if !step_names.contains(text(o, "opened_by")) || text(o, "opened_by").is_empty() {
                g.diag(UNRESOLVED_REFERENCE, format!("{oat}/opened_by"), format!("no step {:?} in the development; an obligation is opened by one of its steps", text(o, "opened_by")));
                continue;
            }
            let dispositions = strs(o, "dispositions");
            if dispositions.is_empty() || dispositions.len() != list(o, "dispositions").len() {
                g.diag(UNSUPPORTED_CONSTRUCT, format!("{oat}/dispositions"), "an obligation names the dispositions it may end with");
                continue;
            }
            let deadline = match o.get("deadline_ticks") {
                None => {
                    assumed_deadline = true;
                    20
                }
                Some(Value::Int(n)) if *n > 0 => *n,
                Some(_) => {
                    g.diag(UNSUPPORTED_CONSTRUCT, format!("{oat}/deadline_ticks"), "a deadline is a number of ticks, more than zero");
                    continue;
                }
            };
            let id = g.qualify(text(o, "name"));
            let entry = Value::map([
                ("id", id.as_str().into()),
                ("open_on", g.qualify(text(o, "opened_by")).as_str().into()),
                ("permitted_dispositions", Value::List(dispositions.iter().map(|x| x.as_str().into()).collect())),
                ("deadline_ticks", deadline.into()),
                ("closure_required", true.into()),
            ]);
            obligations.insert(text(o, "name").to_string(), (id, dispositions, entry));
        }
        // Steps.
        let mut nodes = Vec::new();
        for (j, s) in list(d, "steps").iter().enumerate() {
            let sat = format!("{at}/steps/{j}");
            if !g.readable("steps", &sat, s, &["name", "label", "when", "with", "request", "outcome", "disposes"]) {
                continue;
            }
            // When: the one form the generator writes is "an event of this type has happened".
            let when = s.get("when").cloned().unwrap_or(Value::Null);
            let only_event = when.as_map().map_or(false, |m| m.len() == 1 && m.get("event").and_then(Value::as_str).is_some());
            if !only_event {
                g.diag(UNSUPPORTED_CONSTRUCT, format!("{sat}/when"), format!("a step happens when an event has happened (\"when\": {{\"event\": name}}); {} is not a condition the generator writes, and no other condition is put in its place", json::encode(&when)));
                continue;
            }
            let Some(trigger) = event(g, text(&when, "event")) else {
                g.diag(UNRESOLVED_REFERENCE, format!("{sat}/when/event"), format!("no event {:?} in the design (or it could not be generated) or the project", text(&when, "event")));
                continue;
            };
            let mut ok = true;
            let mut with = Vec::new();
            for r in strs(s, "with") {
                match roles.get(r.as_str()) {
                    Some(role) => with.push(text(role, "id").to_string()),
                    None => {
                        g.diag(UNRESOLVED_REFERENCE, format!("{sat}/with/{r}"), format!("no role {r:?} in the development (or it could not be generated)"));
                        ok = false;
                    }
                }
            }
            let request = match s.get("request") {
                None => None,
                Some(r) if r.as_map().map_or(false, |m| m.len() == 1 && m.get("event").and_then(Value::as_str).is_some()) => match event(g, text(r, "event")) {
                    Some(e) => Some(e),
                    None => {
                        g.diag(UNRESOLVED_REFERENCE, format!("{sat}/request/event"), format!("no event {:?} in the design (or it could not be generated) or the project", text(r, "event")));
                        ok = false;
                        None
                    }
                },
                Some(r) => {
                    g.diag(UNSUPPORTED_CONSTRUCT, format!("{sat}/request"), format!("a step asks the world to make an event happen (\"request\": {{\"event\": name}}); {} is not a request the generator writes", json::encode(r)));
                    ok = false;
                    None
                }
            };
            if text(s, "outcome").is_empty() {
                g.diag(UNSUPPORTED_CONSTRUCT, format!("{sat}/outcome"), "a step names its outcome");
                ok = false;
            }
            let mut effects = Vec::new();
            if let Some(x) = s.get("disposes") {
                match obligations.get(text(x, "obligation")) {
                    None => {
                        g.diag(UNRESOLVED_REFERENCE, format!("{sat}/disposes/obligation"), format!("no obligation {:?} in the development (or it could not be generated)", text(x, "obligation")));
                        ok = false;
                    }
                    Some((_, permitted, _)) if !permitted.iter().any(|p| p == text(x, "as")) => {
                        g.diag(INCOMPATIBLE_ASSUMPTION, format!("{sat}/disposes/as"), format!("the step disposes the obligation as {:?}, and the obligation permits {}", text(x, "as"), permitted.join(", ")));
                        ok = false;
                    }
                    Some((id, _, _)) => effects.push(Value::map([("type", "dispose_obligation".into()), ("obligation", id.as_str().into()), ("disposition", text(x, "as").into()), ("status", "fulfilled".into())])),
                }
            }
            if !ok {
                continue;
            }
            let occurred = Value::map([("op", "event_occurred".into()), ("event_type", trigger.def.id.as_str().into())]);
            let eligibility = if with.is_empty() {
                occurred
            } else {
                Value::map([("op", "all".into()), ("args", Value::List(std::iter::once(occurred).chain(with.iter().map(|r| Value::map([("op", "available".into()), ("role", r.as_str().into())]))).collect()))])
            };
            let mut outcome = BTreeMap::from([("id".into(), Value::from(text(s, "outcome"))), ("order".into(), 1.into()), ("effects".into(), Value::List(effects))]);
            let mut node = BTreeMap::from([
                ("id".into(), Value::from(g.qualify(text(s, "name")).as_str())),
                ("label".into(), label_of(s).as_str().into()),
                ("arc_id".into(), "main".into()),
                ("kind".into(), if request.is_some() { "world_action" } else { "narrative" }.into()),
                ("priority".into(), (100 - 10 * j as i64).max(1).into()),
                ("eligibility".into(), eligibility),
            ]);
            if !with.is_empty() {
                node.insert("roles".into(), Value::List(with.iter().map(|r| r.as_str().into()).collect()));
            }
            if let Some(asked) = &request {
                node.insert("start_effects".into(), Value::List(vec![Value::map([("type", "request_world_action".into()), ("action", "core:emit".into()), ("parameters", Value::map([("event_type", asked.def.id.as_str().into())]))])]));
                outcome.insert("when".into(), Value::map([("op", "request_result_is".into()), ("value", "completed".into())]));
                needs.push(asked.def.change.clone());
                uses_events.push(asked.def.clone());
                uses_world_emit = true;
            }
            node.insert("outcomes".into(), Value::List(vec![Value::Map(outcome.into())]));
            needs.push(trigger.def.change.clone());
            uses_events.push(trigger.def.clone());
            nodes.push(Value::Map(node.into()));
        }
        if g.diagnostics.len() > before {
            // Half a development would be another development: none of it is proposed.
            continue;
        }
        if nodes.is_empty() {
            g.diag(UNSUPPORTED_CONSTRUCT, format!("{at}/steps"), "a development has at least one step");
            continue;
        }
        let id = g.qualify(name);
        let mut graph = BTreeMap::from([
            ("id".into(), Value::from(id.as_str())),
            ("label".into(), label_of(d).as_str().into()),
            ("version".into(), 1.into()),
            ("arcs".into(), Value::List(vec!["main".into()])),
            ("obligations".into(), Value::List(obligations.values().map(|(_, _, e)| e.clone()).collect())),
            ("nodes".into(), Value::List(nodes)),
            ("edges".into(), Value::List(vec![])),
        ]);
        if !roles.is_empty() {
            graph.insert("roles".into(), Value::List(list(d, "roles").iter().filter_map(|r| roles.get(text(r, "name")).cloned()).collect()));
        }
        // A step with `request` emits `request_world_action` for EDICT's built-in `core:emit`, which
        // `symbols::full_vocabulary` loads only when the `world` module is active.
        let extra: &[&str] = if uses_world_emit && !g.vocab.contains(SymbolKind::Action, "core:emit") { &["world"] } else { &[] };
        if let Added::Change(c) = g.add_with_modules("graphs", Value::Map(graph.into()), &at, &needs, extra) {
            g.assume("graph_shape", "a development is one graph with one arc; its steps take priority in the order listed, a step that asks the world for an event ends when the world has answered, and disposing an obligation fulfils it", &c);
            if assumed_deadline {
                g.assume("deadline", "an obligation that states no deadline has 20 ticks", &c);
            }
            for e in &uses_events {
                g.link_def(SymbolKind::Event, "event_types", e, &c);
            }
            for t in &uses_types {
                g.link_def(SymbolKind::EntityType, "entity_types", t, &c);
            }
        }
    }
    if no_namespace {
        if let Some(first) = g.changes.first().map(|c| text(c, "id").to_string()) {
            let words = format!("the design states no namespace; its names are placed in the project's, {}", g.ns);
            for c in g.changes.iter().map(|c| text(c, "id").to_string()).collect::<Vec<_>>() {
                g.assume("namespace", words.clone(), &c);
            }
            let _ = first;
        }
    }
}

fn refusal(code: &str, message: impl Into<String>, more: Vec<(&str, Value)>) -> Value {
    let mut m: BTreeMap<nexus::Text, Value> = more.into_iter().map(|(k, v)| (k.into(), v)).collect();
    m.insert("code".into(), code.into());
    m.insert("message".into(), message.into().as_str().into());
    Value::Map(m.into())
}

/// A refusal as one line: `CODE: message`.
pub fn refusal_text(r: &Value) -> String {
    format!("{}: {}", text(r, "code"), text(r, "message"))
}

/// Carries out the author's decision about a proposal. See `apply_in`.
pub fn apply(doc: &Value, proposal: &GenerationProposal, decision: &Decision) -> Result<Outcome, Value> {
    apply_in(None, doc, proposal, decision)
}

/// Carries out the author's decision about a proposal on a project document (in a folder, when its imports are to be
/// resolved): the changes accepted are added, the acceptance is recorded under `generated`, and the engines'
/// validation runs on the result. A refusal (`{code, message, ...}`) leaves the document as it was; so does a
/// rejection, which is not a refusal.
pub fn apply_in(dir: Option<&Path>, doc: &Value, proposal: &GenerationProposal, decision: &Decision) -> Result<Outcome, Value> {
    let mut sealed = proposal.clone();
    sealed.seal();
    if sealed.id != proposal.id {
        return Err(refusal("PROPOSAL_CHANGED", "the proposal's content is not what its id says: it is not the proposal that was made and reviewed", vec![("id", proposal.id.as_str().into()), ("content", sealed.id.as_str().into())]));
    }
    let against = proposal.provenance.get("base").map(|b| text(b, "doc_hash")).unwrap_or("");
    let now = json::hash(doc);
    if against != now {
        return Err(refusal("STALE_PROPOSAL", "the proposal was made against another state of the project document; propose again and review that", vec![("proposed_against", against.into()), ("document", now.as_str().into())]));
    }
    let all: Vec<String> = proposal.changes.iter().map(|c| text(c, "id").to_string()).collect();
    let accepted: BTreeSet<String> = match decision {
        Decision::AcceptAll => all.iter().cloned().collect(),
        Decision::Reject => BTreeSet::new(),
        Decision::Accept(ids) => {
            let unknown: Vec<Value> = ids.iter().filter(|i| !all.contains(i)).map(|i| i.as_str().into()).collect();
            if !unknown.is_empty() {
                return Err(refusal("UNKNOWN_CHANGE", "the proposal has no such change; only what was proposed can be accepted", vec![("unknown", Value::List(unknown))]));
            }
            ids.iter().cloned().collect()
        }
    };
    let needs: BTreeSet<String> = proposal.changes.iter().filter(|c| accepted.contains(text(c, "id"))).flat_map(|c| strs(c, "requires")).filter(|r| !accepted.contains(r)).collect();
    if !needs.is_empty() {
        return Err(refusal(
            "MISSING_REQUIREMENT",
            format!("the changes accepted need these too: {}", needs.iter().cloned().collect::<Vec<_>>().join(", ")),
            vec![("needs", Value::List(needs.iter().map(|n| n.as_str().into()).collect()))],
        ));
    }
    let left: Vec<String> = all.iter().filter(|i| !accepted.contains(*i)).cloned().collect();
    if accepted.is_empty() {
        return Ok(Outcome { doc: doc.clone(), applied: Vec::new(), left, diagnostics: Vec::new() });
    }
    let Value::Map(mut m) = doc.clone() else {
        return Err(refusal("NOT_A_PROJECT", "the document is not a project document", vec![]));
    };
    let mut applied = Vec::new();
    for c in proposal.changes.iter().filter(|c| accepted.contains(text(c, "id"))) {
        let (section, id) = (text(c, "section"), text(c, "entry_id"));
        match text(c, "op") {
            "set" => match m.entry(section.into()).or_insert_with(|| Value::Map(BTreeMap::new().into())) {
                Value::Map(flags) => drop(flags.insert(id.into(), c.get("value").cloned().unwrap_or(Value::Null))),
                _ => return Err(refusal("CONFLICT", format!("{section} of the document is not a map"), vec![("change", text(c, "id").into())])),
            },
            "add" => {
                let entry = c.get("entry").cloned().unwrap_or(Value::Null);
                match m.entry(section.into()).or_insert_with(|| Value::List(Vec::new())) {
                    Value::List(entries) if !entries.iter().any(|e| text(e, "id") == id) && text(&entry, "id") == id => entries.push(entry),
                    _ => return Err(refusal("CONFLICT", format!("{section} of the document already has {id}, or is not a list; nothing is replaced"), vec![("change", text(c, "id").into())])),
                }
            }
            other => return Err(refusal("UNSUPPORTED_CHANGE", format!("a change adds an entry or sets a module, not {other:?}"), vec![("change", text(c, "id").into())])),
        }
        applied.push(text(c, "id").to_string());
    }
    // Where the content came from stays with the document.
    let record = Value::map([
        ("proposal", proposal.id.as_str().into()),
        ("generator", proposal.provenance.get("generator").cloned().unwrap_or(Value::Null)),
        ("generator_version", proposal.provenance.get("generator_version").cloned().unwrap_or(Value::Null)),
        ("input_hash", proposal.provenance.get("input_hash").cloned().unwrap_or(Value::Null)),
        ("source", proposal.provenance.get("source").cloned().unwrap_or(Value::Null)),
        ("accepted", Value::List(applied.iter().map(|i| i.as_str().into()).collect())),
        ("left", Value::List(left.iter().map(|i| i.as_str().into()).collect())),
        ("assumptions", Value::List(proposal.assumptions.iter().filter(|a| strs(a, "about").iter().any(|c| accepted.contains(c))).cloned().collect())),
    ]);
    match m.entry(GENERATED_SECTION.into()).or_insert_with(|| Value::List(Vec::new())) {
        Value::List(records) => records.push(record),
        _ => return Err(refusal("CONFLICT", format!("{GENERATED_SECTION} of the document is not a list"), vec![])),
    }
    let new_doc = Value::Map(m);
    // The engines decide whether the result is valid content: SCRIBE's build runs each module's own compiler.
    // Newly introduced unresolved references (warnings in drafts, refused on export) are also refused so no
    // accepted proposal writes a project that export refuses (CG-003, CG-014).
    let before_build = crate::build_in(dir, doc);
    let after_build = crate::build_in(dir, &new_doc);
    let diagnostics = after_build.diagnostics();
    let new: Vec<Value> = validation_regressions(&before_build, &after_build)
        .into_iter()
        .map(|(source, path, message)| Value::map([("severity", "error".into()), ("source", source.as_str().into()), ("path", path.as_str().into()), ("message", message.as_str().into())]))
        .collect();
    if !new.is_empty() {
        return Err(refusal("VALIDATION_FAILED", format!("the engines' validation refuses the result ({} error(s)); the document is as it was", new.len()), vec![("diagnostics", Value::List(new))]));
    }
    Ok(Outcome { doc: new_doc, applied, left, diagnostics })
}

/// Newly introduced engine/compiler errors or unresolved vocabulary references between two builds.
fn validation_regressions(before_build: &crate::Build, after_build: &crate::Build) -> Vec<(String, String, String)> {
    let errors = |d: &[Diagnostic]| -> BTreeSet<(String, String, String)> {
        d.iter().filter(|x| x.severity == Severity::Error).map(|x| (x.source.to_string(), x.path.clone(), x.message.clone())).collect()
    };
    let unresolved = |b: &crate::Build| -> BTreeSet<(String, String, String)> {
        b.unresolved
            .iter()
            .map(|r| ("vocabulary".to_string(), r.at.clone(), format!("unresolved {} `{}`", r.kind.as_str(), r.id)))
            .collect()
    };
    let mut out: Vec<(String, String, String)> = errors(&after_build.diagnostics())
        .difference(&errors(&before_build.diagnostics()))
        .cloned()
        .collect();
    out.extend(unresolved(after_build).difference(&unresolved(before_build)).cloned());
    out
}
