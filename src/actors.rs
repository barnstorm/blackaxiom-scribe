//! Actor authoring for ANIMUS: compile the project's needs, goals, actions and actors to an agent package, and
//! run it on the ANIMUS kernel.
//!
//! The kernel is the authority for what an actor decides: which goal it selects, which plan it makes from its
//! own beliefs, and which action it starts. This module never decides for it. A run needs something to play
//! the part of the host that carries actions out; here that is a stand-in host with simple, stated rules:
//!
//! - an action takes its authored duration, then completes;
//! - if the action performs a world command and the project has a world, the command runs on a real EDICT
//!   world and its receipt decides whether the action succeeded;
//! - on success the actor is told that the action's predicted effects hold, and the need the action satisfies
//!   is reduced; a run step can make a named action fail instead.
//!
//! Two parts of the report are derived by the studio and labelled so: the goal comparison table (computed
//! with the kernel's own utility functions) and the explanation of why no plan was found.

use crate::workspace::{account_id, list, text, uses};
use crate::world::{Diagnostic, Severity};
use animus::content::{split_fact, AgentPackage};
use animus::motivation::{plan_verdict, PlanVerdict};
use animus::{ActionOutcome, GoalDef, IntentStatus, Observation, PerceptionSource};
use edict::WorldPackage;
use blackaxiom_host::session::PromotionRule;
use nexus::{FieldType, Intent, Status, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const HOST_ISSUER: &str = "host:actors_run";

#[derive(Clone, Debug)]
pub struct ActorsCompiled {
    pub diagnostics: Vec<Diagnostic>,
    pub package: Option<AgentPackage>,
}

impl ActorsCompiled {
    pub fn errors(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.severity == Severity::Error).count()
    }
}

fn map_of(v: &Value, key: &str) -> Value {
    match v.get(key) {
        Some(Value::Map(m)) => Value::Map(m.clone()),
        _ => Value::Map(BTreeMap::new().into()),
    }
}

fn int(v: &Value, key: &str, default: i64) -> Value {
    Value::Int(v.get(key).and_then(Value::as_int).unwrap_or(default))
}

fn strings(v: &Value, key: &str) -> Value {
    Value::List(list(v, key).iter().filter(|x| x.as_str().is_some()).cloned().collect())
}

/// How a field of a definition is read into the agent package: as it is when it is of its kind, as the default
/// when it is absent, and as the default with a diagnostic at the field when it is there and of another kind (a
/// number where text is wanted): never read as something else without a word (BA-CAR-002 SC-R01.T2).
struct Read<'a> {
    path: String,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl<'a> Read<'a> {
    fn wrong(&mut self, key: &str, wanted: &str, found: &Value, default: &str) {
        self.diagnostics.push(Diagnostic::new(
            Severity::Error,
            "editor",
            "INVALID_FIELD",
            format!("{}/{key}", self.path),
            format!("{key} must be {wanted}, not {}; the agent package would carry {default}", nexus::json::encode(found)),
        ));
    }
    fn int(&mut self, v: &Value, key: &str, default: i64) -> Value {
        match v.get(key) {
            None | Some(Value::Null) => default.into(),
            Some(x @ Value::Int(_)) => x.clone(),
            Some(other) => {
                self.wrong(key, "a whole number", other, &default.to_string());
                default.into()
            }
        }
    }
    fn word(&mut self, v: &Value, key: &str) -> Value {
        match v.get(key) {
            None | Some(Value::Null) => Value::Null,
            Some(x @ Value::Str(_)) => x.clone(),
            Some(other) => {
                self.wrong(key, "text", other, "nothing");
                Value::Null
            }
        }
    }
    fn words(&mut self, v: &Value, key: &str) -> Value {
        match v.get(key) {
            None | Some(Value::Null) => Value::List(Vec::new()),
            Some(Value::List(l)) => match l.iter().find(|x| x.as_str().is_none()) {
                None => Value::List(l.clone()),
                Some(other) => {
                    self.wrong(key, "a list of names", other, "no names");
                    Value::List(Vec::new())
                }
            },
            Some(other) => {
                self.wrong(key, "a list of names", other, "no names");
                Value::List(Vec::new())
            }
        }
    }
    fn map(&mut self, v: &Value, key: &str) -> Value {
        match v.get(key) {
            None | Some(Value::Null) => Value::Map(BTreeMap::new().into()),
            Some(x @ Value::Map(_)) => x.clone(),
            Some(other) => {
                self.wrong(key, "an object", other, "nothing");
                Value::Map(BTreeMap::new().into())
            }
        }
    }
    fn flag(&mut self, v: &Value, key: &str) -> Value {
        match v.get(key) {
            None | Some(Value::Null) => Value::Bool(true),
            Some(x @ Value::Bool(_)) => x.clone(),
            Some(other) => {
                self.wrong(key, "true or false", other, "true");
                Value::Bool(true)
            }
        }
    }
}

/// The agent package in the runtime's own format, built from the project's actor sections. A field of the wrong
/// kind is reported at the field and read as its default, so the package that is built is the one ANIMUS is shown.
fn package_value(doc: &Value, diagnostics: &mut Vec<Diagnostic>) -> Value {
    let project = doc.get("project").cloned().unwrap_or(Value::Null);
    let at = |section: &str, v: &Value| format!("{section}/{}", text(v, "id"));
    let need_rules = list(doc, "needs")
        .iter()
        .map(|n| {
            let mut r = Read { path: at("needs", n), diagnostics };
            Value::map([("need", text(n, "id").into()), ("rate_per_tick", r.int(n, "rate_per_tick", 0)), ("threshold", r.int(n, "threshold", 0))])
        })
        .collect();
    let goals = list(doc, "goals")
        .iter()
        .map(|g| {
            let weights = list(g, "weights");
            let gpath = at("goals", g);
            let terms = weights
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    let mut rw = Read { path: format!("{gpath}/weights/{i}"), diagnostics };
                    let input = ["need", "preference", "belief"].iter().find(|k| w.get(**k).is_some()).map_or(Value::Null, |k| Value::map([(*k, w.get(*k).cloned().unwrap_or(Value::Null))]));
                    Value::map([("input", input), ("weight", rw.int(w, "weight", 0))])
                })
                .collect::<Vec<_>>();
            let mut r = Read { path: gpath.clone(), diagnostics };
            let trigger = if text(g, "need").is_empty() { Value::Null } else { Value::map([("need", text(g, "need").into()), ("min", r.int(g, "need_min", 0))]) };
            Value::map([
                ("id", text(g, "id").into()),
                ("priority_class", r.int(g, "priority_class", 0)),
                ("urgency", r.int(g, "urgency", 0)),
                ("preference", r.int(g, "preference", 0)),
                ("obligation", r.int(g, "obligation", 0)),
                ("expected_benefit", r.int(g, "expected_benefit", 0)),
                ("estimated_cost", r.int(g, "estimated_cost", 0)),
                ("risk", r.int(g, "risk", 0)),
                ("desired_state", r.map(g, "wants")),
                ("min_commitment_ticks", r.int(g, "min_commitment_ticks", 0)),
                ("interruptible", r.flag(g, "interruptible")),
                ("need_trigger", trigger),
                // A goal pursued only while these beliefs hold (spec 9.2 eligibility).
                ("eligibility", r.map(g, "only_if")),
                // Weighted inputs to its appeal: [{"need"|"preference"|"belief": name, "weight": n}].
                ("terms", Value::List(terms)),
            ])
        })
        .collect();
    let actions = list(doc, "actions")
        .iter()
        .map(|a| {
            let targets = list(a, "targets");
            let apath = at("actions", a);
            let parameters = targets
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let mut rt = Read { path: format!("{apath}/targets/{i}"), diagnostics };
                    let mut m = vec![("name", rt.word(t, "name")), ("believed", rt.word(t, "believed"))];
                    if let Some(e) = t.get("equals") {
                        m.push(("equals", e.clone()));
                    }
                    if !text(t, "rank_by").is_empty() {
                        m.push(("rank_by", text(t, "rank_by").into()));
                    }
                    // Further beliefs the target must match: {predicate: value}; "$location" is where the actor is.
                    if let Some(also @ Value::Map(a)) = t.get("also") {
                        if !a.is_empty() {
                            m.push(("also", also.clone()));
                        }
                    }
                    Value::map(m)
                })
                .collect::<Vec<_>>();
            let mut r = Read { path: apath.clone(), diagnostics };
            Value::map([
                ("id", text(a, "id").into()),
                ("preconditions", r.map(a, "requires")),
                ("predicted_effects", r.map(a, "produces")),
                ("cost", r.int(a, "cost", 1)),
                ("duration_ticks", r.int(a, "duration_ticks", 1)),
                ("required_capabilities", r.words(a, "capabilities")),
                // What the action holds while it is under way, acquired as one bundle (spec 10.1, 11.3).
                ("required_reservations", r.words(a, "reservations")),
                ("interruptible", r.flag(a, "interruptible")),
                // What the action is aimed at, chosen from what the actor believes (spec 10.2).
                ("parameters", Value::List(parameters)),
            ])
        })
        .collect();
    let agents = list(doc, "actors")
        .iter()
        .map(|actor| {
            let mut r = Read { path: at("actors", actor), diagnostics };
            let archetype = list(doc, "archetypes").iter().find(|a| text(a, "id") == text(actor, "archetype")).cloned().unwrap_or(Value::Null);
            let mut needs = map_of(&archetype, "needs").as_map().cloned().unwrap_or_default();
            needs.extend(r.map(actor, "needs").as_map().cloned().unwrap_or_default());
            let mut preferences = map_of(&archetype, "preferences").as_map().cloned().unwrap_or_default();
            preferences.extend(r.map(actor, "preferences").as_map().cloned().unwrap_or_default());
            let knows = r.map(actor, "knows");
            let beliefs = knows
                .as_map()
                .into_iter()
                .flatten()
                .filter_map(|(fact, value)| split_fact(fact).map(|(s, p)| Value::map([("subject", s.into()), ("predicate", p.into()), ("value", value.clone()), ("confidence", 1000.into())])))
                .collect();
            Value::map([
                ("id", text(actor, "id").into()),
                ("archetype", r.word(actor, "archetype")),
                ("location", r.word(actor, "location")),
                ("needs", Value::Map(needs.into())),
                ("capabilities", strings(&archetype, "capabilities")),
                ("memberships", r.words(actor, "groups")),
                ("preferences", Value::Map(preferences.into())),
                ("beliefs", Value::List(beliefs)),
            ])
        })
        .collect();
    let mut pkg = Value::map([
        ("format", animus::content::PACKAGE_FORMAT.into()),
        ("format_version", animus::content::PACKAGE_FORMAT_VERSION.into()),
        ("package_id", text(&project, "id").into()),
        ("version", text(&project, "version").into()),
        ("seed", int(&project, "seed", 1)),
        ("need_rules", Value::List(need_rules)),
        ("goals", Value::List(goals)),
        ("actions", Value::List(actions)),
        ("agents", Value::List(agents)),
    ]);
    // An archetype that lists goals or actions is a profile: its actors use only those (spec A6.1).
    let profiles: Vec<Value> = list(doc, "archetypes")
        .iter()
        .filter(|a| !list(a, "goals").is_empty() || !list(a, "actions").is_empty())
        .map(|a| Value::map([("id", text(a, "id").into()), ("goals", strings(a, "goals")), ("actions", strings(a, "actions"))]))
        .collect();
    let overrides: std::collections::BTreeMap<nexus::Text, Value> =
        list(doc, "actors").iter().filter(|a| !text(a, "profile").is_empty()).map(|a| (text(a, "id").into(), text(a, "profile").into())).collect();
    if let Value::Map(m) = &mut pkg {
        if !profiles.is_empty() {
            m.insert("profiles".into(), Value::List(profiles));
        }
        if !overrides.is_empty() {
            m.insert("profile_overrides".into(), Value::Map(overrides.into()));
        }
        // An action's `retry_after`: how many ticks after a failure the actor may try it on the same targets again.
        let retry: BTreeMap<nexus::Text, Value> = list(doc, "actions").iter().filter_map(|a| a.get("retry_after").and_then(Value::as_int).map(|t| (text(a, "id").into(), Value::from(t)))).collect();
        if !retry.is_empty() {
            m.insert("action_failure_cooldowns".into(), Value::Map(retry.into()));
        }
        let plain = |section: &str| -> Vec<Value> { list(doc, section).iter().map(|r| crate::world::compile::without(r, &["label", "note"])).collect() };
        // Perception: the authored rules, then the engine's ready-made sets the project switches on.
        let mut perception = plain("perception");
        if list(doc, "perception_presets").iter().any(|p| p.as_str() == Some("affordances")) {
            for r in animus::affordance_perception() {
                if !perception.iter().any(|x| text(x, "id") == r.id) {
                    perception.push(animus::content::perception_to_value(&r));
                }
            }
        }
        if !perception.is_empty() {
            m.insert("perception_rules".into(), Value::List(perception));
        }
        // What moves an estimate an actor holds (addendum A8).
        if !list(doc, "learning").is_empty() {
            m.insert("learning_rules".into(), Value::List(plain("learning")));
        }
        // What an actor concludes from what it believes (spec 8 inference rules), how beliefs fade, which actors
        // get how much detail, the groups that hand out work, and persistent activities and their routines
        // (addendum A4.1, A4.4).
        for section in ["inference_rules", "belief_decay", "collectives", "activities", "routines"] {
            if !list(doc, section).is_empty() {
                m.insert(section.into(), Value::List(plain(section)));
            }
        }
        // Who decides each stage for whom, and with what budget (addendum A6.1, A9). A stage left as an empty map is
        // a stage not set: the kernel's own decides it.
        if !list(doc, "decision_profiles").is_empty() {
            let profiles = plain("decision_profiles")
                .into_iter()
                .map(|p| match p {
                    Value::Map(mut m) => {
                        for stage in ["goal", "plan"] {
                            if matches!(m.get(stage), Some(Value::Map(s)) if s.is_empty()) {
                                m.remove(stage);
                            }
                        }
                        Value::Map(m)
                    }
                    other => other,
                })
                .collect();
            m.insert("decision_profiles".into(), Value::List(profiles));
        }
        // The kernel settings the package carries (spec 9.2, 10.2, 20), written only when the project sets them.
        if let Some(Value::Map(settings)) = doc.get("actor_settings") {
            for key in ACTOR_SETTINGS {
                if let Some(x) = settings.get(key).filter(|x| **x != Value::Null) {
                    m.insert(key.into(), x.clone());
                }
            }
        }
        if let Some(Value::Map(f)) = doc.get("fidelity") {
            if !f.is_empty() {
                let mut policy = f.clone();
                policy.insert("rules".into(), Value::List(list(doc.get("fidelity").unwrap_or(&Value::Null), "rules").iter().map(|r| crate::world::compile::without(r, &["label", "note"])).collect()));
                m.insert("fidelity".into(), Value::Map(policy));
            }
        }
    }
    pkg
}

/// What a field of type `ty` holds, in the author's words.
fn held_by(ty: FieldType) -> &'static str {
    match ty {
        FieldType::Bool => "true or false",
        FieldType::Int | FieldType::Fixed => "a whole number",
        FieldType::String => "text",
        FieldType::Entity | FieldType::Symbol => "a name",
        FieldType::List => "a list",
        FieldType::Map => "an object",
        FieldType::Any => "anything",
    }
}

/// What `value` is, when it is not what a field of type `ty` holds. None when it is, and when nothing can be said:
/// a type that holds anything, and no value at all (null or unknown), which is not a value of another type.
fn not_of_type(ty: FieldType, value: &Value) -> Option<&'static str> {
    let fits = match (ty, value) {
        (FieldType::Any, _) | (_, Value::Null | Value::Unknown) => true,
        (FieldType::Bool, Value::Bool(_)) => true,
        (FieldType::Int | FieldType::Fixed, Value::Int(_)) => true,
        (FieldType::String | FieldType::Entity | FieldType::Symbol, Value::Str(_)) => true,
        (FieldType::List, Value::List(_)) => true,
        (FieldType::Map, Value::Map(_)) => true,
        _ => false,
    };
    (!fits).then(|| match value {
        Value::Bool(_) => "true or false",
        Value::Int(_) => "a whole number",
        Value::Str(_) => "text",
        Value::List(_) => "a list",
        _ => "an object",
    })
}

/// The kernel settings an actor package carries, as the project's `actor_settings` names them.
pub const ACTOR_SETTINGS: [&str; 3] = ["goal_hysteresis", "failure_cooldown_ticks", "max_planning_expansions"];

/// Where a runtime issue belongs in the project document. A package section is the document's section of the same
/// definitions (`agents` are `actors`, `perception_rules` are `perception`, a profile is its archetype, an override
/// is its actor's `profile`); a package key is the document's key for it; and an entry the loader names by its place
/// (`goals/2`) is named by its identifier, so the author is taken to the definition.
fn doc_path(doc: &Value, runtime_path: &str) -> String {
    let mut parts: Vec<String> = runtime_path.split('/').map(str::to_string).collect();
    let section = match parts[0].as_str() {
        "agents" => "actors",
        "perception_rules" => "perception",
        "learning_rules" => "learning",
        "profiles" => "archetypes",
        "need_rules" => "needs",
        other => other,
    }
    .to_string();
    if parts[0] == "profile_overrides" && parts.len() > 1 {
        return format!("actors/{}/profile", parts[1]);
    }
    parts[0] = section.clone();
    if let Some(i) = parts.get(1).and_then(|p| p.parse::<usize>().ok()) {
        if let Some(def) = list(doc, &section).get(i) {
            parts[1] = text(def, "id").to_string();
        }
    }
    let key = |k: &str| -> String { match k {
        "desired_state" => "wants",
        "need_trigger" => "need",
        "preconditions" => "requires",
        "predicted_effects" => "produces",
        "eligibility" => "only_if",
        "terms" => "weights",
        "memberships" => "groups",
        "required_reservations" => "reservations",
        // An action's or an activity's capabilities are what the document calls them on an action.
        "required_capabilities" if section == "actions" => "capabilities",
        other => other,
    }
    .to_string() };
    for p in parts.iter_mut().skip(2) {
        *p = key(p);
    }
    parts.join("/")
}

pub fn compile(doc: &Value) -> ActorsCompiled {
    let mut diagnostics = Vec::new();
    let mut push = |severity: Severity, source: &'static str, code: &str, path: String, message: String| diagnostics.push(Diagnostic::new(severity, source, code, path, message));
    // The ids of each section, built once the first time the section is asked about (SCALE-1 part A).
    let defined_sections: std::cell::RefCell<std::collections::BTreeMap<String, std::collections::BTreeSet<String>>> =
        std::cell::RefCell::new(std::collections::BTreeMap::new());
    let defined = |section: &str, id: &str| {
        let mut cache = defined_sections.borrow_mut();
        let ids = cache
            .entry(section.to_string())
            .or_insert_with(|| list(doc, section).iter().map(|d| text(d, "id").to_string()).collect());
        ids.contains(id)
    };

    // Editor-level contracts: things the runtime has no notion of.
    for section in ["needs", "goals", "actions", "archetypes", "actors"] {
        for d in list(doc, section) {
            if !text(d, "id").contains(':') {
                push(Severity::Error, "editor", "INVALID_IDENTIFIER", format!("{section}/{}", text(d, "id")), "identifier must look like namespace:name".into());
            }
        }
    }
    for a in list(doc, "archetypes") {
        let path = format!("archetypes/{}", text(a, "id"));
        let ty = text(a, "entity_type");
        if !ty.is_empty() && !defined("entity_types", ty) {
            push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("entity type {ty:?} is not declared in Shared symbols"));
        }
        for need in map_of(a, "needs").as_map().into_iter().flatten().map(|(k, _)| k) {
            if !defined("needs", need) {
                push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("starting level for {need:?}, which is not a defined need"));
            }
        }
    }
    // What the society creates, and the places among its creations, built once (SCALE-1 part A).
    let society_ids: std::collections::BTreeSet<String> =
        list(doc, "society").iter().filter_map(|e| e.get("params")).map(|p| text(p, "id").to_string()).collect();
    let place_ids: std::collections::BTreeSet<String> = list(doc, "society")
        .iter()
        .filter(|e| text(e, "command") == "core:create_place")
        .filter_map(|e| e.get("params"))
        .map(|p| text(p, "id").to_string())
        .collect();
    for actor in list(doc, "actors") {
        let path = format!("actors/{}", text(actor, "id"));
        if !defined("archetypes", text(actor, "archetype")) {
            push(Severity::Error, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("archetype {:?} does not exist", text(actor, "archetype")));
        }
        let entity = text(actor, "entity");
        // An actor's world body may be an entity, or an individual (or other record) the world's society creates.
        let in_society = society_ids.contains(entity);
        if !entity.is_empty() && uses(doc, "world") && !defined("entities", entity) && !in_society {
            push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("{entity:?} is not an instance in the world's initial state"));
        }
        for fact in map_of(actor, "knows").as_map().into_iter().flatten().map(|(k, _)| k) {
            if split_fact(fact).is_none() {
                push(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/knows"), format!("fact {fact:?} must look like subject.predicate"));
            }
        }
    }
    for a in list(doc, "actions") {
        let path = format!("actions/{}", text(a, "id"));
        if let Some(s) = a.get("satisfies").filter(|s| !text(s, "need").is_empty()) {
            if !defined("needs", text(s, "need")) {
                push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", format!("{path}/satisfies"), format!("need {:?} is not defined", text(s, "need")));
            }
        }
        if let Some(p) = a.get("performs").filter(|p| !text(p, "command").is_empty()) {
            let command = text(p, "command");
            if !uses(doc, "world") {
                push(Severity::Warning, "editor", "NOT_RUN", format!("{path}/performs"), "the project does not use the world module, so the command is not run; the action simply succeeds".into());
            } else if let Some(spec) = edict::schema::command(command) {
                for param in spec.params.iter().filter(|p| p.required) {
                    if p.get("params").and_then(|x| x.get(param.name)).is_none() {
                        push(Severity::Warning, "editor", "MISSING_FIELD", format!("{path}/performs"), format!("{command} needs {:?}", param.name));
                    }
                }
            } else if list(doc, "world_actions").iter().any(|w| text(w, "id") == command) {
                // A world action: the world checks its precondition when the intent resolves.
            } else if !edict::ops::COMMAND_TYPES.contains(&command) {
                push(Severity::Error, "editor", "UNKNOWN_REFERENCE", format!("{path}/performs"), format!("{command:?} is not a world command"));
            }
        }
    }
    // What ANIMUS's loader would drop or clamp without a word: a whole number where it reads one, a fact written
    // subject.predicate where it reads one, a non-negative retry. The engine judges the rest (`validate`, below).
    let whole = |v: &Value| v.as_int().is_some();
    for g in list(doc, "goals") {
        let path = format!("goals/{}", text(g, "id"));
        for fact in map_of(g, "only_if").as_map().into_iter().flatten().map(|(k, _)| k) {
            if split_fact(fact).is_none() {
                push(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/only_if"), format!("fact {fact:?} must look like subject.predicate"));
            }
        }
        for w in list(g, "weights") {
            if let Some(n) = w.get("need").and_then(Value::as_str).filter(|n| !defined("needs", n)) {
                push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", format!("{path}/weights"), format!("need {n:?} is not defined, so the term adds nothing"));
            }
            if let Some(b) = w.get("belief").and_then(Value::as_str).filter(|b| split_fact(b).is_none()) {
                push(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/weights"), format!("belief {b:?} must look like subject.predicate"));
            }
            if w.get("weight").is_some_and(|x| !whole(x)) {
                push(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/weights"), "a weight is a whole number".into());
            }
        }
        // The execution window the host sets (ANIMUS `TemporalConstraint`, whose `feasible` refuses every plan when
        // the window opens after its deadline).
        for key in ["earliest_tick", "deadline_tick"] {
            if g.get(key).filter(|x| **x != Value::Null).is_some_and(|x| x.as_int().map_or(true, |t| t < 0)) {
                push(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/{key}"), "a tick is a whole number, 0 or more".into());
            }
        }
        if let (Some(e), Some(d)) = (g.get("earliest_tick").and_then(Value::as_int), g.get("deadline_tick").and_then(Value::as_int)) {
            if e > d {
                push(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/deadline_tick"), format!("the deadline, tick {d}, is before the window opens at tick {e}, so no plan can meet it"));
            }
        }
    }
    for a in list(doc, "actions") {
        if let Some(r) = a.get("retry_after") {
            if r.as_int().map_or(true, |t| t < 0) {
                push(Severity::Error, "editor", "INVALID_FIELD", format!("actions/{}/retry_after", text(a, "id")), "the retry is a whole number of ticks, 0 or more".into());
            }
        }
    }
    let int_map_check = |push: &mut dyn FnMut(Severity, &'static str, &str, String, String), def: &Value, key: &str, path: &str| {
        for (name, x) in map_of(def, key).as_map().into_iter().flatten() {
            if !whole(x) {
                push(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/{key}"), format!("{name} must be a whole number"));
            }
        }
    };
    for t in list(doc, "archetypes") {
        let path = format!("archetypes/{}", text(t, "id"));
        int_map_check(&mut push, t, "needs", &path);
        int_map_check(&mut push, t, "preferences", &path);
    }
    let policies_named = list(doc, "actors").iter().any(|a| !list(a, "sees").is_empty());
    let vocab = if policies_named { Some(crate::symbols::full_vocabulary(doc).0) } else { None };
    for actor in list(doc, "actors") {
        let path = format!("actors/{}", text(actor, "id"));
        int_map_check(&mut push, actor, "needs", &path);
        int_map_check(&mut push, actor, "preferences", &path);
        for need in map_of(actor, "needs").as_map().into_iter().flatten().map(|(k, _)| k) {
            if !defined("needs", need) {
                push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", format!("{path}/needs"), format!("starting level for {need:?}, which is not a defined need"));
            }
        }
        let place = text(actor, "location");
        let places = place_ids.contains(place);
        if !place.is_empty() && uses(doc, "world") && !places && !defined("entities", place) {
            push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", format!("{path}/location"), format!("{place:?} is not a place the world's society creates"));
        }
        // A visibility policy is a shared name (NEXUS 8, 15): declared in Shared symbols or one of NEXUS's own.
        for p in list(actor, "sees").iter().filter_map(Value::as_str) {
            if !vocab.as_ref().is_some_and(|v| v.contains(nexus::SymbolKind::ObserverPolicy, p)) {
                push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", format!("{path}/sees"), format!("{p:?} is not a declared observer policy"));
            }
        }
    }
    // list() treats a non-list as empty. Never silently export an actor that cannot learn.
    if doc.get("learning").is_some_and(|v| v.as_list().is_none()) {
        push(Severity::Error, "editor", "INVALID_FIELD", "learning".into(), "learning must be a list of rules".into());
    }
    for section in ["perception", "learning"] {
        for p in list(doc, section) {
            let ty = text(p, "event_type");
            if !ty.is_empty() && uses(doc, "world") && !defined("event_types", ty) && edict::schema::event(ty).is_none() {
                push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", format!("{section}/{}", text(p, "id")), format!("event type {ty:?} is not declared, so only a host can publish it"));
            }
        }
    }
    // A sensor rule that teaches a fixed value of a fixed predicate gives a value of the predicate's declared type
    // (ANIMUS spec 3: a fact is a typed assertion; NEXUS 15: a predicate's signature is in the shared names). The
    // actor package carries no types, so the kernel takes the value as it comes: the text "true" on a true-or-false
    // fact is believed as text, no condition that waits for true ever holds, and the actor stands idle with nothing
    // said. A value or a predicate taken from the event is not known until the event comes. The rule is read as
    // ANIMUS reads it; one it cannot read is reported by its loader, below.
    if !list(doc, "perception").is_empty() {
        let declared = crate::symbols::predicate_types(doc);
        for p in list(doc, "perception") {
            let Ok(rule) = animus::content::perception_from_value(p) else { continue };
            let (PerceptionSource::Literal(Value::Str(predicate)), PerceptionSource::Literal(value)) = (&rule.predicate, &rule.value) else { continue };
            let Some((written, ty)) = declared.get(&**predicate) else { continue };
            if let Some(found) = not_of_type(*ty, value) {
                push(
                    Severity::Error,
                    "editor",
                    "TYPE_MISMATCH",
                    format!("perception/{}/value", rule.id),
                    format!(
                        "{} teaches {predicate} = {}, which is {found}, but {predicate} is declared {written} ({}); an actor would believe the value as given, and a goal or action that waits for a {written} value would never see one",
                        rule.id,
                        nexus::json::encode(value),
                        held_by(*ty)
                    ),
                );
            }
        }
    }
    if let Some(settings) = doc.get("actor_settings") {
        for key in ACTOR_SETTINGS {
            let least = if key == "max_planning_expansions" { 1 } else { 0 };
            if let Some(x) = settings.get(key).filter(|x| **x != Value::Null) {
                if x.as_int().map_or(true, |n| n < least) {
                    push(Severity::Error, "editor", "INVALID_FIELD", format!("actor_settings/{key}"), format!("must be a whole number, {least} or more"));
                }
            }
        }
    }
    if let Some(f) = doc.get("fidelity").filter(|x| **x != Value::Null) {
        if !matches!(f, Value::Map(_)) {
            push(Severity::Error, "editor", "INVALID_FIELD", "fidelity".into(), "fidelity must be an object".into());
        } else {
            for key in ["hysteresis", "min_residence_ticks"] {
                if let Some(x) = f.get(key).filter(|x| **x != Value::Null) {
                    if !whole(x) {
                        push(Severity::Error, "editor", "INVALID_FIELD", format!("fidelity/{key}"), "must be a whole number".into());
                    }
                }
            }
        }
    }

    // Rules for who becomes an actor during a run: one definition, the host's (blackaxiom_host::PromotionRule, the
    // data the session answers its promotion question from); SCRIBE validates the references: the roster must have
    // the archetype, the world the event type and the actor engine the needs.
    let mut seen_promotions = BTreeSet::new();
    for p in list(doc, "promotions") {
        let path = format!("promotions/{}", text(p, "id"));
        if !seen_promotions.insert(text(p, "id")) {
            push(Severity::Error, "editor", "DUPLICATE_ID", path.clone(), format!("{} is defined more than once", text(p, "id")));
        }
        match PromotionRule::from_value(p) {
            Err(e) => push(Severity::Error, "runtime", e.code.as_str(), path.clone(), e.message),
            Ok(rule) => {
                if !defined("archetypes", &rule.archetype) {
                    push(Severity::Error, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("archetype {:?} does not exist", rule.archetype));
                }
                if !uses(doc, "world") {
                    push(Severity::Warning, "editor", "NOT_RUN", path.clone(), "the project does not use the world module, so nobody is ever promoted".into());
                } else if !defined("event_types", &rule.event_type) && edict::schema::event(&rule.event_type).is_none() {
                    push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("event type {:?} is not declared", rule.event_type));
                }
                for need in rule.needs.keys().filter(|n| !defined("needs", n)) {
                    push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("starting level for {need:?}, which is not a defined need"));
                }
            }
        }
    }
    for c in list(doc, "collectives") {
        let path = format!("collectives/{}", text(c, "id"));
        let leader = text(c, "speaks_for");
        if !leader.is_empty() && !defined("actors", leader) {
            push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("{leader:?} is not an actor in the roster (it may be promoted during a run)"));
        }
        if !list(doc, "actors").iter().any(|a| list(a, "groups").iter().any(|g| g.as_str() == Some(text(c, "group")))) {
            push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path, format!("no actor in the roster is in the group {:?}", text(c, "group")));
        }
    }
    for preset in list(doc, "perception_presets") {
        if preset.as_str() != Some("affordances") {
            push(Severity::Error, "editor", "INVALID_FIELD", "perception_presets".into(), format!("unknown perception preset {}; the only one is \"affordances\"", nexus::json::encode(preset)));
        }
    }
    for run in list(doc, "actor_runs") {
        for st in list(run, "steps") {
            let path = format!("actor_runs/{}/steps/{}", text(run, "id"), text(st, "id"));
            let to = text(st, "to");
            if !to.is_empty() && to != "*" && !defined("actors", to) {
                push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("actor {to:?} does not exist"));
            }
            if text(st, "kind") == "fail" && !defined("actions", text(st, "action")) {
                push(Severity::Warning, "editor", "UNKNOWN_REFERENCE", path.clone(), format!("action {:?} does not exist", text(st, "action")));
            }
            if text(st, "kind") != "fail" && split_fact(text(st, "fact")).is_none() {
                push(Severity::Warning, "editor", "INVALID_FIELD", path, format!("fact {:?} must look like subject.predicate", text(st, "fact")));
            }
        }
    }

    // The runtime parses and validates its own format.
    let mut read = Vec::new();
    let raw = package_value(doc, &mut read);
    for d in read {
        push(d.severity, d.source, &d.code, d.path.clone(), d.message.clone());
    }
    let package = match AgentPackage::from_value(&raw) {
        Ok(p) => {
            for issue in p.validate() {
                push(if issue.error { Severity::Error } else { Severity::Warning }, "runtime", "ACTOR_PACKAGE_INVALID", doc_path(doc, &issue.path), issue.message);
            }
            Some(p)
        }
        // A load error names its place when the loader could (`details.path`, `inference_rules/0`): the author is taken there.
        Err(e) => {
            let path = e
                .details
                .get("path")
                .and_then(Value::as_str)
                .map(|p| doc_path(doc, p))
                .unwrap_or_else(|| {
                    if raw.get("fidelity").is_some_and(|f| animus::FidelityPolicy::from_value(f).err().is_some_and(|fe| fe.message == e.message)) {
                        "fidelity".into()
                    } else {
                        "actors".into()
                    }
                });
            push(Severity::Error, "runtime", e.code.as_str(), path, e.message);
            None
        }
    };
    let ok = !diagnostics.iter().any(|d| d.severity == Severity::Error);
    // A package that validates must also start: the kernel is created once here.
    let package = package.filter(|_| ok).and_then(|p| match p.instantiate() {
        Ok(_) => Some(p),
        Err(e) => {
            diagnostics.push(Diagnostic::new(Severity::Error, "runtime", "ACTOR_PACKAGE_REFUSED", "actors", e.message));
            None
        }
    });
    ActorsCompiled { diagnostics, package }
}

/// What a host needs besides the agent package: what each action does when it is really carried out, and
/// which world entity each actor stands for. The kernel does not hold these; a host does. Also what the kernel takes
/// only from a host: each actor's visibility policies (`actors.<id>.policies`, for `set_agent_observer_policies`) and
/// each goal's execution window (`goals.<id>`: `earliest_tick`, `deadline_tick`, for `set_goal_temporal`). `apply_bindings`
/// does what a host does with them.
pub fn bindings(doc: &Value) -> Value {
    let actions = list(doc, "actions")
        .iter()
        .filter(|a| a.get("satisfies").is_some() || a.get("performs").is_some())
        .map(|a| (text(a, "id").into(), Value::map([("satisfies", a.get("satisfies").cloned().unwrap_or(Value::Null)), ("performs", a.get("performs").cloned().unwrap_or(Value::Null))])))
        .collect();
    // An actor's `sees` lists the world visibility policies it may read besides public events and its own beliefs. An
    // actor is listed when it stands for a world entity or names a policy: one with policies and no entity reads
    // what is addressed to it by its own id.
    let actors = list(doc, "actors")
        .iter()
        .filter(|a| !text(a, "entity").is_empty() || !list(a, "sees").is_empty())
        .map(|a| (text(a, "id").into(), Value::map([("entity", text(a, "entity").into()), ("policies", strings(a, "sees"))])))
        .collect();
    let mut b = Value::map([("format", "scribe.actor_bindings".into()), ("format_version", 1.into()), ("actions", Value::Map(actions)), ("actors", Value::Map(actors))]);
    if let Value::Map(m) = &mut b {
        // A goal's execution window, under ANIMUS's own keys (`TemporalConstraint`): the kernel takes it from a host
        // (`set_goal_temporal`), not from the package. Only goals with a window are listed, and the key only when one is.
        let windows: BTreeMap<nexus::Text, Value> = goal_windows(doc).into_iter().map(|(g, (earliest, deadline))| (g.into(), window_value(earliest, deadline))).collect();
        if !windows.is_empty() {
            m.insert("goals".into(), Value::Map(windows.into()));
        }
        // Who becomes an actor during a run, and whether the actors see the world's setup (who is where, what is offered).
        if !list(doc, "promotions").is_empty() {
            m.insert("promotions".into(), Value::List(list(doc, "promotions").iter().map(|p| crate::world::compile::without(p, &["label", "note"])).collect()));
        }
        if doc.get("perceive_setup") == Some(&Value::Bool(true)) {
            m.insert("perceive_setup".into(), true.into());
        }
    }
    b
}

/// Each goal's execution window as the document holds it (`earliest_tick`, `deadline_tick`, each whole and 0 or more;
/// what is not is left out here and reported by `check`): goal id -> (earliest, deadline), for goals with either.
fn goal_windows(doc: &Value) -> BTreeMap<String, (Option<i64>, Option<i64>)> {
    let tick = |g: &Value, key: &str| g.get(key).and_then(Value::as_int).filter(|t| *t >= 0);
    list(doc, "goals")
        .iter()
        .map(|g| (text(g, "id").to_string(), (tick(g, "earliest_tick"), tick(g, "deadline_tick"))))
        .filter(|(_, (e, d))| e.is_some() || d.is_some())
        .collect()
}

fn window_value(earliest: Option<i64>, deadline: Option<i64>) -> Value {
    let mut m = BTreeMap::new();
    if let Some(e) = earliest {
        m.insert("earliest_tick".into(), Value::from(e));
    }
    if let Some(d) = deadline {
        m.insert("deadline_tick".into(), Value::from(d));
    }
    Value::Map(m.into())
}

/// What a host does with the actor bindings for ANIMUS, done by SCRIBE's own runs (a host too): each listed actor is
/// granted its visibility policies (`set_agent_observer_policies`) and each listed goal gets its window
/// (`set_goal_temporal`). ANIMUS's package carries neither.
pub fn apply_bindings(kernel: &mut animus::AnimusKernel, bindings: &Value) -> Result<(), String> {
    for (actor, entry) in bindings.get("actors").and_then(Value::as_map).into_iter().flatten() {
        let policies: BTreeSet<String> = strings_of(entry.get("policies"));
        if kernel.agents.contains_key(actor.as_str()) && !policies.is_empty() {
            kernel.set_agent_observer_policies(actor, policies).map_err(|e| e.message)?;
        }
    }
    for (goal, window) in bindings.get("goals").and_then(Value::as_map).into_iter().flatten() {
        let tick = |key: &str| window.get(key).and_then(Value::as_int);
        kernel.set_goal_temporal(goal, animus::motivation::TemporalConstraint { earliest_tick: tick("earliest_tick"), deadline_tick: tick("deadline_tick") });
    }
    Ok(())
}

fn strings_of(v: Option<&Value>) -> BTreeSet<String> {
    v.and_then(Value::as_list).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

// ------------------------------------------------------------------------------------------------------- run

struct Pending {
    intent_id: String,
    actor: String,
    action: String,
    due: i64,
}

/// The identity map: which world entity each actor stands for (`actors[].entity`), agent id -> world entity id.
/// The project's symbol file carries it as data (`bindings`), so a host can route an actor's action to the world
/// from the export alone; an actor with no entity is not in it. It is the identity map the session reads.
pub fn identity_map(doc: &Value) -> Value {
    Value::Map(
        list(doc, "actors")
            .iter()
            .filter_map(|a| {
                let entity = text(a, "entity");
                (!entity.is_empty()).then(|| (text(a, "id").into(), entity.into()))
            })
            .collect(),
    )
}

fn strs<'a>(items: impl IntoIterator<Item = &'a String>) -> Value {
    Value::List(items.into_iter().map(|s| s.as_str().into()).collect())
}

/// Replaces `$actor` and `$account` in a command's parameters with the acting actor's world entity and account.
fn substitute(v: &Value, entity: &str) -> Value {
    match v {
        Value::Str(s) if s == "$actor" => entity.into(),
        Value::Str(s) if s == "$account" => account_id(entity).as_str().into(),
        Value::Map(m) => Value::Map(m.iter().map(|(k, x)| (k.clone(), substitute(x, entity))).collect()),
        Value::List(l) => Value::List(l.iter().map(|x| substitute(x, entity)).collect()),
        other => other.clone(),
    }
}

fn plan_value(kernel: &animus::AnimusKernel, actor: &str) -> Value {
    match kernel.plans.get(actor) {
        Some(p) => Value::map([("goal", p.goal_id.as_str().into()), ("steps", strs(&p.steps)), ("next", (p.next_step as i64).into()), ("cost", p.cost.into()), ("valid", p.valid.into())]),
        None => Value::Null,
    }
}

/// Why the kernel has no usable plan for the goal, in the author's terms. Derived by the studio: the planner's
/// own verdict, then each wanted fact the actor does not believe and what stands in the way of each action
/// that would produce it.
fn explain_no_plan(kernel: &animus::AnimusKernel, actor: &str, goal: &GoalDef) -> Value {
    let agent = &kernel.agents[actor];
    let beliefs = &kernel.beliefs[actor];
    let own_actions = kernel.profile_for(actor).1;
    let verdict = match plan_verdict(agent, beliefs, goal, &own_actions, kernel.cfg.max_planning_expansions) {
        PlanVerdict::AlreadyMet => "the actor already believes the goal is met, so there is nothing to do",
        PlanVerdict::Planned => "a plan exists",
        PlanVerdict::ProvenInfeasible => "no sequence of this actor's actions reaches the goal from what it believes",
        PlanVerdict::BudgetExhausted => "the planner ran out of its search budget before finding a plan",
        PlanVerdict::CouldNotRun => "the planner could not run",
    };
    let believed = beliefs.to_symbolic_state();
    let mut missing = Vec::new();
    for (fact, want) in &goal.desired_state {
        if believed.get(fact) == Some(want) {
            continue;
        }
        let mut ways = Vec::new();
        for a in own_actions.iter().filter(|a| a.predicted_effects.get(fact) == Some(want)) {
            let lacks: Vec<String> = a.required_capabilities.iter().filter(|c| !agent.capabilities.contains(*c)).cloned().collect();
            let unmet: Vec<Value> = a
                .preconditions
                .iter()
                .filter(|(k, v)| believed.get(*k) != Some(*v))
                .map(|(k, v)| Value::map([("fact", k.as_str().into()), ("needs", v.clone()), ("believes", believed.get(k).cloned().unwrap_or(Value::Unknown))]))
                .collect();
            ways.push(Value::map([("action", a.id.as_str().into()), ("lacks_capabilities", strs(&lacks)), ("unmet", Value::List(unmet))]));
        }
        missing.push(Value::map([("fact", fact.as_str().into()), ("wants", want.clone()), ("believes", believed.get(fact).cloned().unwrap_or(Value::Unknown)), ("ways", Value::List(ways))]));
    }
    Value::map([("verdict", verdict.into()), ("missing", Value::List(missing))])
}

/// Runs the actors on a fresh ANIMUS kernel for one authored run, tick by tick.
pub fn run(package: &AgentPackage, doc: &Value, scenario: &Value, world_package: Option<&WorldPackage>) -> Result<Value, String> {
    let until = scenario.get("until").and_then(Value::as_int).unwrap_or(1).max(1);
    let mut kernel = package.instantiate().map_err(|e| e.message)?;
    apply_bindings(&mut kernel, &bindings(doc))?;
    kernel.register_executor("executor:default");
    let mut world = match world_package.filter(|_| uses(doc, "world")) {
        Some(wp) => Some(wp.instantiate(false).map_err(|e| e.message)?),
        None => None,
    };
    let action_doc = |id: &str| list(doc, "actions").iter().find(|a| text(a, "id") == id);
    let entity_of = |actor: &str| list(doc, "actors").iter().find(|a| text(a, "id") == actor).map(|a| text(a, "entity")).filter(|e| !e.is_empty()).unwrap_or(actor).to_string();
    let actor_ids: Vec<String> = kernel.agents.keys().cloned().collect();
    let mut pending: Vec<Pending> = Vec::new();
    let mut seen_intents: BTreeSet<String> = BTreeSet::new();
    let mut failures_used: BTreeSet<String> = BTreeSet::new();
    let (mut committed, mut failed) = (0i64, 0i64);
    let mut ticks = Vec::new();
    for tick in 1..=until {
        let mut events: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        let mut world_commands = Vec::new();
        let before_beliefs: BTreeMap<String, BTreeMap<nexus::Text, Value>> = actor_ids.iter().map(|a| (a.clone(), kernel.beliefs[a].to_symbolic_state())).collect();
        let before_goal: BTreeMap<String, Option<String>> = actor_ids.iter().map(|a| (a.clone(), kernel.agents[a].current_goal.clone())).collect();
        let before_plan: BTreeMap<nexus::Text, Value> = actor_ids.iter().map(|a| (a.into(), plan_value(&kernel, a))).collect();

        // 1. The stand-in host finishes the actions that are due.
        let (due, rest): (Vec<Pending>, Vec<Pending>) = pending.into_iter().partition(|p| p.due <= tick);
        pending = rest;
        let mut submitted: Vec<(Pending, Option<String>)> = Vec::new();
        for p in due {
            let performs = action_doc(&p.action).and_then(|a| a.get("performs")).filter(|x| !text(x, "command").is_empty());
            let op = match (performs, world.as_mut()) {
                (Some(cmd), Some(w)) => {
                    let op_id = format!("actors:{}", p.intent_id);
                    let intent = Intent {
                        operation_id: op_id.clone(),
                        issuer_id: HOST_ISSUER.into(),
                        actor_ref: None,
                        action_type: text(cmd, "command").into(),
                        schema_version: 1,
                        effective_tick: Some(w.tick() + 1),
                        expected_revisions: Default::default(),
                        execution_epoch: None,
                        parameters: substitute(&cmd.get("params").cloned().unwrap_or(Value::Map(BTreeMap::new().into())), &entity_of(&p.actor)),
                    };
                    w.submit_command(&intent).map_err(|e| format!("{op_id}: {}", e.message))?;
                    Some(op_id)
                }
                _ => None,
            };
            submitted.push((p, op));
        }
        if let Some(w) = world.as_mut() {
            w.step().map_err(|e| format!("world tick: {}", e.message))?;
        }
        for (p, op) in submitted {
            let forced = list(scenario, "steps").iter().find(|s| {
                text(s, "kind") == "fail" && text(s, "action") == p.action && (text(s, "to").is_empty() || text(s, "to") == "*" || text(s, "to") == p.actor) && s.get("tick").and_then(Value::as_int).unwrap_or(0) <= tick && !failures_used.contains(text(s, "id"))
            });
            let (mut status, mut reason) = (IntentStatus::Committed, String::new());
            if let (Some(op_id), Some(w)) = (&op, world.as_ref()) {
                let r = w.command_status(op_id).map_err(|e| e.message)?;
                let ok = r.status == Status::Completed;
                if !ok {
                    status = IntentStatus::Failed;
                    reason = format!("the world refused it: {} {}", r.code.map_or("", |c| c.as_str()), r.message);
                }
                world_commands.push(Value::map([
                    ("actor", p.actor.as_str().into()),
                    ("action", p.action.as_str().into()),
                    ("command", action_doc(&p.action).and_then(|a| a.get("performs")).map_or("", |c| text(c, "command")).into()),
                    ("status", r.status.as_str().into()),
                    ("code", r.code.map_or("", |c| c.as_str()).into()),
                    ("message", r.message.as_str().into()),
                ]));
            }
            if let Some(step) = forced {
                failures_used.insert(text(step, "id").to_string());
                status = IntentStatus::Failed;
                reason = "this run makes the action fail here".into();
            }
            let satisfies = action_doc(&p.action).and_then(|a| a.get("satisfies")).filter(|s| !text(s, "need").is_empty());
            let effects = match (status, satisfies) {
                (IntentStatus::Committed, Some(s)) => Value::map([("satisfy_need", text(s, "need").into()), ("amount", int(s, "amount", 500))]),
                _ => Value::Map(BTreeMap::new().into()),
            };
            kernel
                .apply_outcome(ActionOutcome { intent_id: p.intent_id.clone(), outcome_id: format!("out:{}", p.intent_id), status, completion_tick: tick, effects, event_refs: vec![], reason_code: if status == IntentStatus::Committed { "OK".into() } else { "FAILED".into() } })
                .map_err(|e| e.message)?;
            if status == IntentStatus::Committed {
                committed += 1;
                // The actor sees that what it expected has happened.
                let predicted = kernel.actions.iter().find(|a| a.id == p.action).map(|a| a.predicted_effects.clone()).unwrap_or_default();
                for (fact, value) in predicted {
                    if let Some((subject, predicate)) = split_fact(&fact) {
                        let _ = kernel.push_observation(Observation { evidence: nexus::Value::Null, recipient: p.actor.clone(), subject: subject.into(), predicate: predicate.into(), value, tick, source: format!("outcome:{}", p.intent_id), confidence: 1000, expiry_tick: None });
                    }
                }
            } else {
                failed += 1;
            }
            if let Some(a) = kernel.agents.get_mut(&p.actor) {
                a.next_decision_tick = tick;
            }
            events.entry(p.actor.clone()).or_default().push(Value::map([
                ("kind", if status == IntentStatus::Committed { "finished" } else { "failed" }.into()),
                ("action", p.action.as_str().into()),
                ("reason", reason.as_str().into()),
                ("satisfied", if status == IntentStatus::Committed { satisfies.cloned().unwrap_or(Value::Null) } else { Value::Null }),
            ]));
        }

        // 2. What this run tells the actors now.
        let mut told = Vec::new();
        for st in list(scenario, "steps").iter().filter(|s| text(s, "kind") != "fail" && s.get("tick").and_then(Value::as_int) == Some(tick)) {
            let Some((subject, predicate)) = split_fact(text(st, "fact")) else { continue };
            let value = st.get("value").cloned().unwrap_or(Value::Bool(true));
            let to = text(st, "to");
            let recipients: Vec<String> = if to.is_empty() || to == "*" { actor_ids.clone() } else { actor_ids.iter().filter(|a| *a == to).cloned().collect() };
            for r in &recipients {
                kernel.push_observation(Observation { evidence: nexus::Value::Null, recipient: r.clone(), subject: subject.into(), predicate: predicate.into(), value: value.clone(), tick, source: format!("run:{}", text(st, "id")), confidence: 1000, expiry_tick: None }).map_err(|e| e.message)?;
            }
            told.push(Value::map([("to", strs(&recipients)), ("fact", text(st, "fact").into()), ("value", value)]));
        }

        // 3. The kernel decides.
        kernel.step(tick, 100_000).map_err(|e| format!("tick {tick}: {}", e.message))?;

        // 4. The stand-in host takes each newly started action and holds the actor until it is done.
        let new_intents: Vec<(String, String, String)> = kernel.intents.values().filter(|i| !seen_intents.contains(&i.intent_id)).map(|i| (i.intent_id.clone(), i.agent_id.clone(), i.action_type.clone())).collect();
        for (intent_id, actor, action) in new_intents {
            seen_intents.insert(intent_id.clone());
            let duration = kernel.actions.iter().find(|a| a.id == action).map_or(1, |a| a.duration_ticks).max(1);
            if let Some(a) = kernel.agents.get_mut(&actor) {
                a.next_decision_tick = tick + duration;
            }
            events.entry(actor.clone()).or_default().push(Value::map([("kind", "started".into()), ("action", action.as_str().into()), ("until", (tick + duration).into())]));
            pending.push(Pending { intent_id, actor, action, due: tick + duration });
        }

        let mut actors = Vec::new();
        for id in &actor_ids {
            let agent = &kernel.agents[id];
            let mut evs = events.remove(id).unwrap_or_default();
            if agent.current_goal != before_goal[id] {
                evs.insert(0, Value::map([("kind", "goal".into()), ("goal", agent.current_goal.as_deref().map_or(Value::Null, Value::from)), ("was", before_goal[id].as_deref().map_or(Value::Null, Value::from))]));
            }
            let plan = plan_value(&kernel, id);
            let planned = plan != before_plan[id.as_str()] && plan.get("steps") != before_plan[id.as_str()].get("steps") || (before_plan[id.as_str()].get("valid") == Some(&Value::Bool(false)) && plan.get("valid") == Some(&Value::Bool(true)));
            if planned && plan != Value::Null {
                // A plan is made before its first action starts, and after anything that finished this tick.
                let at = evs.iter().position(|e| text(e, "kind") == "started").unwrap_or(evs.len());
                evs.insert(at, Value::map([("kind", "plan".into()), ("steps", plan.get("steps").cloned().unwrap_or(Value::Null)), ("cost", plan.get("cost").cloned().unwrap_or(Value::Null)), ("replaces", before_plan[id.as_str()].get("steps").cloned().unwrap_or(Value::Null))]));
            }
            let goal = agent.current_goal.as_ref().and_then(|g| kernel.goals.iter().find(|x| &x.id == g));
            let waiting = pending.iter().any(|p| &p.actor == id);

            let has_step = kernel.plans.get(id).is_some_and(|p| p.valid && p.goal_id == goal.map_or("", |g| g.id.as_str()) && !p.is_complete());
            let blocked = match goal {
                Some(g) if g.eligible(agent, &kernel.beliefs[id]) && !waiting && !has_step => explain_no_plan(&kernel, id, g),
                _ => Value::Null,
            };
            let after = kernel.beliefs[id].to_symbolic_state();
            let keys: BTreeSet<&nexus::Text> = before_beliefs[id].keys().chain(after.keys()).collect();
            let learned: Vec<Value> = keys
                .into_iter()
                .filter(|k| before_beliefs[id].get(*k) != after.get(*k))
                .map(|k| Value::map([("fact", k.as_str().into()), ("before", before_beliefs[id].get(k.as_str()).cloned().unwrap_or(Value::Null)), ("after", after.get(k.as_str()).cloned().unwrap_or(Value::Null))]))
                .collect();
            actors.push(Value::map([
                ("id", id.as_str().into()),
                ("needs", Value::Map(agent.needs.iter().map(|(k, v)| (k.into(), Value::Int(*v))).collect())),
                ("goal", agent.current_goal.as_deref().map_or(Value::Null, Value::from)),
                (
                    "goals",
                    Value::List(
                        // The goals this actor's profile gives it, each with the terms of its utility (why it wants it).
                        kernel
                            .profile_for(id)
                            .0
                            .iter()
                            .map(|g| {
                                let b = g.breakdown(agent, &kernel.beliefs[id]);
                                let terms = b.terms.iter().map(|(n, c)| Value::map([("term", n.as_str().into()), ("value", c.map_or(Value::Unknown, Value::Int))])).collect();
                                Value::map([("id", g.id.as_str().into()), ("eligible", b.eligible.into()), ("utility", b.utility.into()), ("priority_class", g.priority_class.into()), ("terms", Value::List(terms))])
                            })
                            .collect(),
                    ),
                ),
                ("plan", plan),
                ("doing", pending.iter().find(|p| &p.actor == id).map_or(Value::Null, |p| Value::map([("action", p.action.as_str().into()), ("until", p.due.into())]))),
                ("events", Value::List(evs)),
                ("learned", Value::List(learned)),
                ("blocked", blocked),
            ]));
        }
        ticks.push(Value::map([("tick", tick.into()), ("told", Value::List(told)), ("actors", Value::List(actors)), ("world", Value::List(world_commands)), ("state_hash", kernel.state_hash().into())]));
    }
    Ok(Value::map([
        (
            "manifest",
            Value::map([
                ("run_id", text(scenario, "id").into()),
                ("until", until.into()),
                ("package_hash", package.package_hash().into()),
                ("runtime", "ANIMUS kernel, in process".into()),
                ("host", "stand-in host: actions take their authored duration, then succeed unless the world or this run says otherwise".into()),
                ("world", if world.is_some() { "world commands run on a fresh EDICT world" } else { "no world: actions that name a world command simply succeed" }.into()),
                ("final_state_hash", kernel.state_hash().into()),
            ]),
        ),
        ("summary", Value::map([("actions_finished", committed.into()), ("actions_failed", failed.into()), ("actors", (actor_ids.len() as i64).into())])),
        ("ticks", Value::List(ticks)),
    ]))
}
