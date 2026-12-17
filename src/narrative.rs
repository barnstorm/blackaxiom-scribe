//! Narrative authoring for OMEN from the studio project: compile the project's graphs through the existing
//! SCRIBE compiler (which defers to the OMEN runtime validator), and run a trial on the OMEN runtime.
//!
//! A trial can take its world events from a world scenario of the same project: the scenario is executed on
//! the EDICT runtime and every committed event is delivered to OMEN at the same tick. Nothing is copied by
//! hand between the two views.

use crate::compiler::{Compiler, PortablePackage, SchemaRegistry};
use crate::project::{AuthoringProject, ProjectManifest, SourceDocument};
use crate::symbols::{self, Use};
use crate::workspace::{list, text, uses};
use crate::world::{Diagnostic, Severity};
use edict::WorldPackage;
use nexus::{json, Value};
use omen::domain::{DomainConfig, OmenDomain};
use omen::provider::{ReferenceNarrativeWorld, WorldView};
use std::collections::{BTreeMap, BTreeSet};



#[derive(Clone, Debug)]
pub struct NarrativeCompiled {
    pub diagnostics: Vec<Diagnostic>,
    pub package: Option<PortablePackage>,
}

impl NarrativeCompiled {
    pub fn errors(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.severity == Severity::Error).count()
    }
}

fn strip(v: &Value, keys: &[&str]) -> Value {
    match v {
        Value::Map(m) => Value::Map(
            m.iter()
                .filter(|(k, _)| !keys.contains(&k.as_str()) && !crate::schema::is_extension(k))
                .map(|(k, x)| (k.clone(), x.clone()))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn strip_list(m: &mut BTreeMap<nexus::Text, Value>, key: &str, nested: &[&str]) {
    if let Some(Value::List(items)) = m.get_mut(key) {
        for item in items.iter_mut() {
            *item = strip(item, nested);
        }
    }
}

fn strip_field(m: &mut BTreeMap<nexus::Text, Value>, key: &str) {
    if let Some(v) = m.get_mut(key) {
        *v = strip(v, &[]);
    }
}

/// The graph body the compiler and runtime see: authoring labels, notes, and `x_*` extension fields (SCRIBE 5:
/// kept in `project.json`, not passed to OMEN's strict loader) are removed from the graph and from each of its
/// definitions. Nothing inside request `parameters`, `payload_equals`, or `context_map` is touched.
pub fn graph_body(graph: &Value) -> Value {
    let mut body = strip(graph, &["id", "label", "note"]);
    if let Value::Map(m) = &mut body {
        for section in PARTS {
            if let Some(Value::List(items)) = m.get_mut(section) {
                for item in items.iter_mut() {
                    let mut cleaned = strip(item, &["label", "note"]);
                    if let Value::Map(im) = &mut cleaned {
                        match section {
                            "roles" => strip_field(im, "hold"),
                            "nodes" => {
                                for k in ["repeat", "failure_policy", "invalidation", "late_result_policy"] {
                                    strip_field(im, k);
                                }
                                strip_list(im, "outcomes", &["label", "note"]);
                            }
                            "obligations" => {
                                strip_field(im, "deadline_disposition");
                                strip_list(im, "escalation", &["label", "note"]);
                            }
                            "outcome_groups" => strip_list(im, "members", &[]),
                            _ => {}
                        }
                    }
                    *item = cleaned;
                }
            }
        }
        strip_field(m, "late_result_policy");
    }
    body
}

/// Capabilities the pack needs from its world provider: the declared list, or the ones its effects imply.
fn capabilities(doc: &Value) -> BTreeSet<String> {
    if let Some(Value::List(l)) = doc.get("narrative_capabilities") {
        return l.iter().filter_map(|c| c.as_str().map(str::to_string)).collect();
    }
    let mut caps = BTreeSet::from([nexus::cap::STATE_QUERY.to_string(), nexus::cap::HISTORY_READ.to_string()]);
    let text = json::encode(&Value::List(list(doc, "graphs").to_vec()));
    if text.contains("\"request_world_action\"") {
        caps.insert(nexus::cap::ACTION_SUBMIT.into());
    }
    if text.contains("\"request_disclosure\"") {
        caps.insert(nexus::cap::PRESENTATION_DISCLOSE.into());
    }
    caps
}

/// The content schema version a progression needs, as OMEN's loader judges it (`omen::load::content_pack`): 2 when
/// it uses a part version 2 adds (activation triggers; an obligation's deadline disposition or priority), else 1. The
/// source document, the exported content pack and the manifest all state it (`tests/authoring_omen_ext.rs` holds it to
/// the loader: a pack that declares 1 for such a progression is refused INCOMPATIBLE_VERSION).
pub fn content_schema_version(graph: &Value) -> i64 {
    let triggers = list(graph, "activation_triggers").iter().any(|_| true);
    let obligations = |key: &str| list(graph, "obligations").iter().any(|o| o.get(key).map_or(false, |x| *x != Value::Null));
    if triggers || obligations("deadline_disposition") || obligations("priority") {
        2
    } else {
        1
    }
}

/// The content schema version of a pack: the highest its progressions need.
pub fn pack_schema_version(graphs: impl Iterator<Item = Value>) -> i64 {
    graphs.map(|g| content_schema_version(&g)).max().unwrap_or(1)
}

/// Where a compiler diagnostic belongs: the graph, or the part inside a graph (a beat, a role, a constraint, a
/// trigger...), that it names.
fn path_of(doc: &Value, definition_id: &str) -> String {
    for g in list(doc, "graphs") {
        let gid = text(g, "id");
        if gid == definition_id {
            return format!("graphs/{gid}");
        }
        for section in PARTS {
            if list(g, section).iter().any(|n| text(n, "id") == definition_id) {
                return format!("graphs/{gid}/{section}/{definition_id}");
            }
        }
    }
    "graphs".into()
}

pub fn compile(doc: &Value) -> NarrativeCompiled {
    let mut diagnostics = Vec::new();
    let project = doc.get("project").cloned().unwrap_or(Value::Null);
    let mut manifest = ProjectManifest::new(text(&project, "id"), text(&project, "id"), text(&project, "version"));
    manifest.required_capabilities = capabilities(doc);
    let mut authoring = AuthoringProject::new(manifest);
    let mut seen = BTreeSet::new();
    for g in list(doc, "graphs") {
        let id = text(g, "id");
        let path = format!("graphs/{id}");
        if !seen.insert(id) {
            diagnostics.push(Diagnostic::new(Severity::Error, "editor", "DUPLICATE_ID", path, format!("{id} is defined more than once")));
            continue;
        }
        let body = graph_body(g);
        let source = SourceDocument { id: id.to_string(), kind: "graph".into(), source_path: crate::workspace::PROJECT_FILE.into(), schema_version: content_schema_version(&body), revision: 1, body };
        if let Err(e) = authoring.add_document(source) {
            diagnostics.push(Diagnostic::new(Severity::Error, "editor", "INVALID_IDENTIFIER", path, format!("identifier must look like namespace:name ({})", e.message)));
        }
    }
    let result = Compiler::compile(&authoring, &SchemaRegistry::reference_default());
    for d in result.diagnostics {
        // A refusal of OMEN's loader names the graph: it is reported at the part the loader refuses.
        let graph = list(doc, "graphs").iter().find(|g| text(g, "id") == d.definition_id);
        let path = graph.and_then(|g| loader_part(&d.definition_id, g, &d.message)).unwrap_or_else(|| path_of(doc, &d.definition_id));
        // Each finding carries OMEN's code, whether its loader or its content validation gave it (UX-009).
        let message = if d.code.is_empty() { d.message } else { format!("{}: {}", d.code, d.message) };
        // The code is OMEN's own, kept as a field and not only in the text (SCRIBE 18).
        let code = if d.code.is_empty() { "OMEN_REFUSED" } else { d.code.as_str() };
        diagnostics.push(Diagnostic { related: vec![d.definition_id.clone()], ..Diagnostic::new(if d.severity == "error" { Severity::Error } else { Severity::Warning }, "runtime", code, path, message) });
    }
    diagnostics.extend(reference_checks(doc));
    let mut package = if diagnostics.iter().any(|d| d.severity == Severity::Error) { None } else { result.package };
    // The runtime is the semantic authority (AUT-002): the pack OMEN would load is put through OMEN's own content
    // validation, and each finding is reported at its definition (a repeat scoped to a role the node does not have,
    // a definition the runtime refuses, a cycle with no entry). What the runtime refuses here does not export.
    if let Some(p) = package.as_ref() {
        match p.lower_to_omen() {
            Ok(pack) => {
                let report = OmenDomain::validate_content(&pack);
                for d in &report.diagnostics {
                    let (path, message) = (path_of(doc, &d.definition_id), format!("{}: {}", d.code, d.message));
                    let severity = if d.severity == "error" { Severity::Error } else { Severity::Warning };
                    // OMEN gives some findings from its compiler and from its content validation alike: the author
                    // sees each once, at its definition, with its code (UX-009; one finding, one report).
                    match diagnostics.iter_mut().find(|x| x.source == "runtime" && x.path == path && x.message == message) {
                        Some(same) => {
                            same.message = message;
                            if severity == Severity::Error {
                                same.severity = Severity::Error;
                            }
                        }
                        None => diagnostics.push(Diagnostic { related: vec![d.definition_id.clone()], ..Diagnostic::new(severity, "runtime", &d.code, path, message) }),
                    }
                }
                if !report.valid {
                    package = None;
                }
            }
            Err(e) => {
                diagnostics.push(Diagnostic::new(Severity::Error, "runtime", "CONTENT_REFUSED", "graphs", format!("the pack does not lower to the runtime's content: {}", e.message)));
                package = None;
            }
        }
    }
    // Checked after OMEN's own validation, which is not stopped by them: what OMEN would read silently otherwise.
    let checks = editor_checks(doc);
    if checks.iter().any(|d| d.severity == Severity::Error) {
        package = None;
    }
    diagnostics.extend(checks);
    NarrativeCompiled { diagnostics, package }
}

/// The parts of a graph kept in lists by id, as the paths of their diagnostics name them.
const PARTS: [&str; 7] = ["roles", "nodes", "edges", "obligations", "constraints", "outcome_groups", "activation_triggers"];

/// Where in a graph OMEN's loader refused it. The loader stops at the first part it cannot read and names only the
/// graph, so each part is read alone, in a graph of its own, and within a part that is refused each condition and
/// effect: the path of the smallest one the loader refuses with `message`. `None` when no part alone is refused so.
fn loader_part(gid: &str, g: &Value, message: &str) -> Option<String> {
    let refuses = |body: Value| omen::load::parse_graph_def(gid, &body).err().map_or(false, |e| message.contains(&e.message));
    let alone = |section: &str, item: &Value| Value::Map(BTreeMap::from([(section.into(), Value::List(vec![item.clone()]))]).into());
    let cond_refused = |c: Option<&Value>| c.map_or(false, |c| omen::load::parse_cond(c).err().map_or(false, |e| message.contains(&e.message)));
    let body = graph_body(g);
    for section in PARTS {
        for item in list(&body, section) {
            if !refuses(alone(section, item)) {
                continue;
            }
            let base = format!("graphs/{gid}/{section}/{}", text(item, "id"));
            let finer = match section {
                "nodes" => node_part(item, &cond_refused, &|n| refuses(alone("nodes", &n))),
                "constraints" if cond_refused(item.get("condition")) => Some("condition".to_string()),
                "activation_triggers" if cond_refused(item.get("condition")) => Some("condition".to_string()),
                "obligations" => list(item, "resolution_conditions").iter().position(|c| cond_refused(c.get("when"))).map(|i| format!("resolution_conditions/{i}/when")),
                _ => None,
            };
            return Some(finer.map_or(base.clone(), |f| format!("{base}/{f}")));
        }
    }
    None
}

/// The condition or effect of a beat the loader refuses: its eligibility, its invalidation's condition, an outcome's
/// condition, or one effect (each effect is read in a copy of the beat that has only it).
fn node_part(n: &Value, cond_refused: &dyn Fn(Option<&Value>) -> bool, refuses: &dyn Fn(Value) -> bool) -> Option<String> {
    let bare = {
        let mut m = n.as_map().cloned().unwrap_or_default();
        for k in ["eligibility", "invalidation", "start_effects", "outcomes"] {
            m.remove(k);
        }
        Value::Map(m.into())
    };
    if refuses(bare) {
        return None;
    }
    if cond_refused(n.get("eligibility")) {
        return Some("eligibility".into());
    }
    if cond_refused(n.get("invalidation").and_then(|i| i.get("when"))) {
        return Some("invalidation/when".into());
    }
    let with = |key: &str, v: Value| {
        let mut m = n.as_map().cloned().unwrap_or_default();
        m.remove("start_effects");
        m.remove("outcomes");
        m.insert(key.into(), v);
        Value::Map(m.into())
    };
    for (i, f) in list(n, "start_effects").iter().enumerate() {
        if refuses(with("start_effects", Value::List(vec![f.clone()]))) {
            return Some(format!("start_effects/{i}"));
        }
    }
    for o in list(n, "outcomes") {
        let oid = text(o, "id");
        if cond_refused(o.get("when")) {
            return Some(format!("outcomes/{oid}/when"));
        }
        for (i, f) in list(o, "effects").iter().enumerate() {
            if refuses(with("outcomes", Value::List(vec![Value::map([("id", oid.into()), ("effects", Value::List(vec![f.clone()]))])]))) {
                return Some(format!("outcomes/{oid}/effects/{i}"));
            }
        }
    }
    None
}

/// The control policies OMEN's loader knows (`omen::load`: any other name is read as hybrid).
const POLICIES: [&str; 5] = ["observational", "emergent", "directed", "scripted", "hybrid"];
/// The ones its runtime acts on, and so the ones the studio's form offers: observational (`validate_content` refuses a
/// world-changing request from such a beat), scripted (the beat ends with its alternate outcome when its conditions do
/// not hold) and hybrid, the default. `validate_content` refuses directed itself.
pub const ENFORCED_POLICIES: [&str; 3] = ["observational", "scripted", "hybrid"];
/// The states a closing sets (`omen::load` reads any other as fulfilled).
const TERMINAL: [&str; 4] = ["fulfilled", "broken", "waived", "invalidated"];
/// The states an obligation can be in, and an instance.
const OBLIGATION_STATES: [&str; 6] = ["open", "suspended", "fulfilled", "broken", "waived", "invalidated"];
const INSTANCE_STATES: [&str; 6] = ["created", "running", "suspended", "resolved", "failed", "cancelled"];

/// What OMEN would read differently from what the author wrote, without a word, or that names a part of the
/// progression that is not there (OMEN's validation does not look inside these): each at the field.
fn editor_checks(doc: &Value) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut put = |severity: Severity, code: &str, path: String, message: String| out.push(Diagnostic::new(severity, "editor", code, path, message));
    for g in list(doc, "graphs") {
        let gid = text(g, "id");
        let base = format!("graphs/{gid}");
        let arcs = g.get("arc_policies").and_then(Value::as_map).into_iter().flatten().map(|(arc, p)| (format!("{base}/arc_policies/{arc}"), p));
        for (at, p) in g.get("default_policy").map(|p| (format!("{base}/default_policy"), p)).into_iter().chain(arcs) {
            let Some(p) = p.as_str() else { continue };
            if !POLICIES.contains(&p) {
                put(Severity::Error, "INVALID_FIELD", at, format!("{p:?} is not a control policy OMEN knows ({})", POLICIES.join(", ")));
            } else if !ENFORCED_POLICIES.contains(&p) && p != "directed" {
                put(Severity::Warning, "UNENFORCED_POLICY", at, format!("{p:?} is read by OMEN's loader and nothing in its runtime acts on it, so beats inheriting it behave as hybrid; the studio offers {} (OMEN acts on those)", ENFORCED_POLICIES.join(", ")));
            }
        }
        for arc in g.get("arc_policies").and_then(Value::as_map).into_iter().flat_map(|m| m.keys()) {
            let listed = list(g, "arcs").iter().any(|a| a.as_str() == Some(arc)) || arc == "main";
            if !listed {
                put(Severity::Error, "UNKNOWN_REFERENCE", format!("{base}/arc_policies/{arc}"), format!("{arc:?} is not one of this progression's arcs"));
            }
        }
        if g.get("constraint_fallback").and_then(Value::as_str) == Some("fail") {
            put(Severity::Warning, "UNENFORCED_POLICY", format!("{base}/constraint_fallback"), "OMEN records the conflict and does not fail the run; a gate is the fallback it acts on".to_string());
        }
        let has = |section: &str, id: &str| list(g, section).iter().any(|x| text(x, "id") == id);
        let outcome_of = |node: &str, outcome: &str| list(g, "nodes").iter().any(|n| text(n, "id") == node && list(n, "outcomes").iter().any(|o| text(o, "id") == outcome));
        // A condition's references to the graph's own beats, obligations and roles.
        let mut conds: Vec<(String, &Value)> = Vec::new();
        conds.extend(g.get("completion_condition").map(|c| (format!("{base}/completion_condition"), c)));
        for t in list(g, "activation_triggers") {
            conds.extend(t.get("condition").map(|c| (format!("{base}/activation_triggers/{}/condition", text(t, "id")), c)));
        }
        for c in list(g, "constraints") {
            conds.extend(c.get("condition").map(|x| (format!("{base}/constraints/{}/condition", text(c, "id")), x)));
        }
        for o in list(g, "obligations") {
            for (i, c) in list(o, "resolution_conditions").iter().enumerate() {
                conds.extend(c.get("when").map(|x| (format!("{base}/obligations/{}/resolution_conditions/{i}/when", text(o, "id")), x)));
            }
        }
        for n in list(g, "nodes") {
            let nid = text(n, "id");
            let at = format!("{base}/nodes/{nid}");
            conds.extend(n.get("eligibility").map(|c| (format!("{at}/eligibility"), c)));
            conds.extend(n.get("invalidation").and_then(|i| i.get("when")).map(|c| (format!("{at}/invalidation/when"), c)));
            if let Some(p) = n.get("policy").and_then(Value::as_str) {
                if !POLICIES.contains(&p) {
                    put(Severity::Error, "INVALID_FIELD", format!("{at}/policy"), format!("{p:?} is not a control policy OMEN knows ({})", POLICIES.join(", ")));
                } else if !ENFORCED_POLICIES.contains(&p) && p != "directed" {
                    // Read by the loader, and nothing in OMEN's runtime acts on it: the studio does not offer it (SC-R01).
                    put(Severity::Warning, "UNENFORCED_POLICY", format!("{at}/policy"), format!("{p:?} is read by OMEN's loader and nothing in its runtime acts on it, so the beat behaves as hybrid; the studio offers {} (OMEN acts on those)", ENFORCED_POLICIES.join(", ")));
                }
            }
            match n.get("alternate_disposition") {
                Some(Value::Map(m)) if m.contains_key("outcome") => {
                    let out = m["outcome"].as_str().unwrap_or("");
                    if !outcome_of(&nid, out) {
                        put(Severity::Error, "UNKNOWN_REFERENCE", format!("{at}/alternate_disposition"), format!("{out:?} is not an outcome of this beat"));
                    }
                }
                None | Some(Value::Null) => {}
                Some(_) => put(Severity::Warning, "UNENFORCED_POLICY", format!("{at}/alternate_disposition"), "OMEN reads this and does nothing with it: the beat waits for its conditions; an outcome is what it acts on".to_string()),
            }
            if let Some(m) = n.get("repeat").and_then(|r| r.get("max_count")).and_then(Value::as_int) {
                if m < 1 {
                    put(Severity::Error, "INVALID_FIELD", format!("{at}/repeat/max_count"), format!("a beat that repeats happens at least 1 time; OMEN would read {m} as 1"));
                }
            }
            let mut effects: Vec<(String, &Value)> = list(n, "start_effects").iter().enumerate().map(|(i, f)| (format!("{at}/start_effects/{i}"), f)).collect();
            for o in list(n, "outcomes") {
                let oid = text(o, "id");
                conds.extend(o.get("when").map(|c| (format!("{at}/outcomes/{oid}/when"), c)));
                effects.extend(list(o, "effects").iter().enumerate().map(|(i, f)| (format!("{at}/outcomes/{oid}/effects/{i}"), f)));
            }
            for (path, f) in effects {
                match text(f, "type") {
                    "dispose_obligation" => {
                        if let Some(s) = f.get("status").and_then(Value::as_str) {
                            if !TERMINAL.contains(&s) {
                                put(Severity::Error, "INVALID_FIELD", format!("{path}/status"), format!("{s:?} is not a state a closing sets ({}); OMEN would read it as fulfilled", TERMINAL.join(", ")));
                            }
                        }
                    }
                    "adjust_urgency" if !text(f, "node").is_empty() && !has("nodes", text(f, "node")) => {
                        put(Severity::Error, "UNKNOWN_REFERENCE", path, format!("{} is not a beat of {gid}", text(f, "node")));
                    }
                    _ => {}
                }
            }
        }
        for (path, c) in conds {
            walk_cond(c, &mut |c| {
                let (op, node, ob, role) = (text(c, "op"), text(c, "node"), text(c, "obligation"), text(c, "role"));
                if op == "outcome_is" && !has("nodes", node) {
                    put(Severity::Error, "UNKNOWN_REFERENCE", path.clone(), format!("{node} is not a beat of {gid}"));
                } else if op == "outcome_is" && !outcome_of(node, text(c, "outcome")) {
                    put(Severity::Error, "UNKNOWN_REFERENCE", path.clone(), format!("{node} has no outcome {}", text(c, "outcome")));
                }
                if (op == "obligation_is" || op == "latest_obligation_is") && !has("obligations", ob) {
                    put(Severity::Error, "UNKNOWN_REFERENCE", path.clone(), format!("{ob} is not an obligation of {gid}"));
                }
                if op == "event_matched" && !role.is_empty() && !has("roles", role) {
                    put(Severity::Error, "UNKNOWN_REFERENCE", path.clone(), format!("{role} is not a role of {gid}"));
                }
            });
        }
        for o in list(g, "obligations") {
            for e in list(o, "escalation") {
                let t = text(e, "target_node");
                if !t.is_empty() && !has("nodes", t) {
                    put(Severity::Error, "UNKNOWN_REFERENCE", format!("{base}/obligations/{}/escalation/{}", text(o, "id"), text(e, "id")), format!("it raises the urgency of {t}, which is not a beat of {gid}"));
                }
            }
        }
        for c in list(g, "constraints") {
            let (t, arc) = (text(c, "target_node"), text(c, "target_arc"));
            if !arc.is_empty() && arc != "main" && !list(g, "arcs").iter().any(|a| a.as_str() == Some(arc)) {
                put(Severity::Error, "UNKNOWN_REFERENCE", format!("{base}/constraints/{}/target_arc", text(c, "id")), format!("{arc:?} is not one of this progression's arcs"));
            }
            // A constraint that names no beat is for an arc, the progression or them all (OMEN 14), when it says so.
            let names_a_beat = matches!(text(c, "scope"), "" | "node") && arc.is_empty() && text(c, "evaluation_phase") != "completion";
            if (names_a_beat || !t.is_empty()) && !has("nodes", t) {
                put(Severity::Error, "UNKNOWN_REFERENCE", format!("{base}/constraints/{}/target_node", text(c, "id")), format!("{t:?} is not a beat of {gid}"));
            }
        }
        for og in list(g, "outcome_groups") {
            let at = format!("{base}/outcome_groups/{}", text(og, "id"));
            let (min, max) = (og.get("min_count").and_then(Value::as_int).unwrap_or(1), og.get("max_count").and_then(Value::as_int).unwrap_or(1));
            if min > max {
                put(Severity::Error, "INVALID_FIELD", at.clone(), format!("at least {min} and at most {max}: no count satisfies both, so the progression could never be done"));
            }
            for m in list(og, "members") {
                if !outcome_of(text(m, "node"), text(m, "outcome")) {
                    put(Severity::Error, "UNKNOWN_REFERENCE", at.clone(), format!("{} {} is not an outcome of a beat of {gid}; OMEN never counts it", text(m, "node"), text(m, "outcome")));
                }
            }
        }
        for t in list(g, "activation_triggers") {
            let keys = t.get("context_map").and_then(Value::as_map);
            for k in list(t, "dedup_key").iter().filter_map(Value::as_str) {
                if !keys.map_or(false, |m| m.contains_key(k)) {
                    put(Severity::Warning, "UNKNOWN_REFERENCE", format!("{base}/activation_triggers/{}", text(t, "id")), format!("it counts starts by {k}, which is not a key of its start context, so every start counts the same"));
                }
            }
        }
    }
    // A trial's expectations name parts of its progression, and states OMEN has.
    for t in list(doc, "trials") {
        let g = list(doc, "graphs").iter().find(|g| text(g, "id") == text(t, "graph"));
        let has = |section: &str, id: &str| g.map_or(false, |g| list(g, section).iter().any(|x| text(x, "id") == id));
        for (i, x) in list(t, "expect").iter().enumerate() {
            let path = format!("trials/{}/expect/{i}", text(t, "id"));
            let (node, role, ob, status) = (text(x, "node"), text(x, "role"), text(x, "obligation"), text(x, "status"));
            let problem = match text(x, "op") {
                "occurred" | "not_occurred" if !has("nodes", node) => Some(format!("{node} is not a beat of {}", text(t, "graph"))),
                "binding" if !has("roles", role) => Some(format!("{role} is not a role of {}", text(t, "graph"))),
                "obligation" if !has("obligations", ob) => Some(format!("{ob} is not an obligation of {}", text(t, "graph"))),
                "obligation" if !OBLIGATION_STATES.contains(&status) => Some(format!("{status:?} is not a state an obligation can be in ({})", OBLIGATION_STATES.join(", "))),
                "status" if !INSTANCE_STATES.contains(&status) => Some(format!("{status:?} is not a state a progression can be in ({})", INSTANCE_STATES.join(", "))),
                op if !EXPECTATIONS.contains(&op) => Some(format!("{op:?} is not an expectation a trial knows ({})", EXPECTATIONS.join(", "))),
                _ => None,
            };
            if let Some(m) = problem {
                put(Severity::Error, "INVALID_EXPECTATION", path, m);
            }
        }
    }
    out
}

fn walk_cond<'a>(c: &'a Value, f: &mut dyn FnMut(&'a Value)) {
    f(c);
    for a in list(c, "args") {
        walk_cond(a, f);
    }
    if let Some(a) = c.get("arg") {
        walk_cond(a, f);
    }
}

/// References from graphs to shared symbols that do not resolve. OMEN accepts any name, so these are
/// warnings: the graph still compiles, and the reference is reported where it is used.
fn reference_checks(doc: &Value) -> Vec<Diagnostic> {
    let defined = |section: &str, id: &str| list(doc, section).iter().any(|d| text(d, "id") == id);
    let mut out = Vec::new();
    let mut warn = |u: &Use, message: String| out.push(Diagnostic { related: vec![u.id.clone()], ..Diagnostic::new(Severity::Warning, "editor", "UNKNOWN_REFERENCE", u.path.clone(), message) });
    for u in symbols::narrative_uses(doc) {
        // Shared symbol kinds (event, entity_type, predicate, attribute, relationship, action, observer_policy)
        // are checked by OMEN's `ContentPack::check_vocabulary`. Only single-entity instance ids are checked here.
        if u.kind == "entity"
            && uses(doc, "world")
            && !defined("entities", &u.id)
            && !list(doc, "society").iter().any(|e| e.get("params").map_or(false, |p| text(p, "id") == u.id))
        {
            warn(&u, format!("{:?} is not an instance in the world's initial state", u.id));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------- trials

fn strs<'a>(items: impl IntoIterator<Item = &'a String>) -> Value {
    Value::List(items.into_iter().map(|s| s.as_str().into()).collect())
}

/// Runs a trial: one graph instance on the OMEN runtime against the reference narrative world.
pub fn run(package: &PortablePackage, doc: &Value, trial: &Value, world_package: Option<&WorldPackage>) -> Result<Value, String> {
    let graph_id = text(trial, "graph");
    let until = trial.get("until").and_then(Value::as_int).unwrap_or(1).max(0);
    let seed = doc.get("project").and_then(|p| p.get("seed")).and_then(Value::as_int).unwrap_or(1).max(0) as u64;
    let pack = package.lower_to_omen().map_err(|e| e.message)?;
    let mut world = ReferenceNarrativeWorld::new("trial_world");
    let mut events: BTreeMap<i64, Vec<(String, Value, &'static str)>> = BTreeMap::new();
    let from_world = text(trial, "source") == "world";
    let mut fixture = String::from("reference narrative world (a local stand-in for a world provider)");
    if from_world {
        let scenario_id = text(trial, "world_scenario");
        let scenario = list(doc, "scenarios").iter().find(|s| text(s, "id") == scenario_id).ok_or_else(|| format!("world scenario {scenario_id:?} does not exist"))?;
        let wp = world_package.ok_or("the world has errors, so its scenario cannot supply events to this trial")?;
        let report = crate::world::run::run(wp, doc, scenario)?;
        for e in list(doc, "entities") {
            world.add_entity(text(e, "id"), text(e, "type"), true);
            for (k, v) in e.get("attrs").and_then(Value::as_map).into_iter().flatten() {
                world.set_attr(text(e, "id"), k, v.clone());
            }
        }
        for t in list(&report, "ticks") {
            let tick = t.get("tick").and_then(Value::as_int).unwrap_or(0);
            for e in list(t, "events") {
                events.entry(tick).or_default().push((text(e, "type").to_string(), e.get("payload").cloned().unwrap_or(Value::Null), "world"));
            }
        }
        fixture = format!("events from world scenario {scenario_id} executed on the EDICT runtime; participants from the world's initial state; {fixture}");
    } else {
        for p in list(trial, "participants") {
            world.add_entity(text(p, "id"), text(p, "type"), p.get("available").and_then(Value::as_bool).unwrap_or(true));
        }
    }
    for f in list(trial, "facts") {
        world.set_fact(text(f, "key"), f.get("value").cloned().unwrap_or(Value::Null));
    }
    for k in list(trial, "knows") {
        world.set_belief(text(k, "observer"), text(k, "fact"), true);
    }
    for r in list(trial, "relationships") {
        world.set_relationship(text(r, "from"), text(r, "to"), text(r, "dimension"), r.get("value").and_then(Value::as_int).unwrap_or(0));
    }
    for e in list(trial, "events") {
        let tick = e.get("tick").and_then(Value::as_int).unwrap_or(0);
        events.entry(tick).or_default().push((text(e, "event_type").to_string(), e.get("payload").cloned().unwrap_or(Value::Map(BTreeMap::new().into())), "trial"));
    }

    let mut dom = OmenDomain::create_domain(DomainConfig::new("scribe_trial", "trial_world", seed), pack, &world.capabilities()).map_err(|e| e.message)?;
    let inst_id = dom.instantiate_graph(graph_id, BTreeMap::new(), "trial:instantiate").map_err(|e| e.message)?;
    let node_ids: Vec<String> = dom.content.graphs[graph_id].nodes.keys().cloned().collect();
    let complete = trial.get("complete_requests").and_then(Value::as_bool).unwrap_or(true);
    let mut seen_occurrences: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
    let mut command = 0u64;
    let mut ticks = Vec::new();
    for tick in 0..=until {
        world.tick = tick;
        let delivered: Vec<Value> = events
            .get(&tick)
            .into_iter()
            .flatten()
            .map(|(ty, payload, origin)| {
                world.emit_event(ty, payload.clone());
                Value::map([("type", ty.as_str().into()), ("payload", payload.clone()), ("origin", (*origin).into())])
            })
            .collect();
        // Requests the graph made earlier are answered here, by the studio standing in for the host.
        let mut answered = Vec::new();
        if complete {
            for (adapter, input, status) in [("world", "core:record_task_result", "completed"), ("host", "core:record_task_result", "completed"), ("disclosure", "core:acknowledge_disclosure", "")] {
                for req in dom.read_pending_requests(Some(adapter)) {
                    command += 1;
                    let mut payload = BTreeMap::from([("request_id".into(), Value::from(req.request_id.as_str()))]);
                    if !status.is_empty() {
                        payload.insert("status".into(), status.into());
                    }
                    if dom.submit_input(&format!("trial:answer:{command}"), input, None, Value::Map(payload.into())).is_ok() {
                        answered.push(Value::map([("adapter", adapter.into()), ("action", req.action_type.as_str().into()), ("answer", if status.is_empty() { "acknowledged" } else { status }.into())]));
                    }
                }
            }
        }
        let epoch = dom.process_epoch(&world, 10_000).map_err(|e| format!("tick {tick}: {}", e.message))?;
        let inst = &dom.instances[&inst_id];
        let mut occurred = Vec::new();
        for o in inst.occurrences.values() {
            let now = (o.status.as_str().to_string(), o.outcome_id.clone());
            if seen_occurrences.get(&o.occurrence_id) != Some(&now) {
                occurred.push(Value::map([
                    ("node", o.node_id.as_str().into()),
                    ("status", o.status.as_str().into()),
                    ("outcome", o.outcome_id.as_deref().map_or(Value::Null, Value::from)),
                    ("bindings", Value::Map(o.bindings.iter().map(|(k, v)| (k.into(), strs(v))).collect())),
                ]));
                seen_occurrences.insert(o.occurrence_id.clone(), now);
            }
        }
        let mut nodes = Vec::new();
        for nid in &node_ids {
            let ex = dom.explain_candidate(&inst_id, nid, &world).map_err(|e| e.message)?;
            nodes.push(Value::map([
                ("node", nid.as_str().into()),
                ("status", format!("{:?}", ex.status).to_lowercase().as_str().into()),
                ("reason", ex.reason.as_str().into()),
                ("occurrences", (inst.node_terminal_counts.get(nid).copied().unwrap_or(0) as i64).into()),
                ("bindings", Value::Map(ex.bindings.iter().map(|(k, v)| (k.into(), strs(v))).collect())),
                (
                    "leaves",
                    Value::List(
                        ex.eval
                            .leaves
                            .iter()
                            .map(|l| Value::map([("predicate", l.predicate.as_str().into()), ("value", l.value.as_str().into()), ("reason", l.reason.as_str().into())]))
                            .collect(),
                    ),
                ),
            ]));
        }
        ticks.push(Value::map([
            ("tick", tick.into()),
            ("events", Value::List(delivered)),
            ("answered", Value::List(answered)),
            ("occurred", Value::List(occurred)),
            ("nodes", Value::List(nodes)),
            (
                "obligations",
                Value::List(
                    inst.obligations
                        .values()
                        .map(|o| {
                            Value::map([
                                ("id", o.definition_id.as_str().into()),
                                ("status", o.status.as_str().into()),
                                ("disposition", o.disposition.as_deref().map_or(Value::Null, Value::from)),
                                ("deadline", o.deadline_tick.into()),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("assertions", Value::List(inst.assertions.values().filter(|a| a.active).map(|a| Value::from(a.proposition.as_str())).collect())),
            ("pending_requests", (dom.read_pending_requests(None).len() as i64).into()),
            ("instance_status", inst.status.as_str().into()),
            ("work_limit_reached", epoch.work_limit_reached.into()),
            ("history_gap", epoch.history_gap.into()),
        ]));
    }
    let inst = &dom.instances[&inst_id];
    let expectations: Vec<Value> = list(trial, "expect").iter().map(|x| judge(x, &ticks, inst)).collect();
    let verdict = if expectations.is_empty() {
        "no expectations"
    } else if expectations.iter().all(|x| x.get("passed") == Some(&Value::Bool(true))) {
        "passed"
    } else {
        "failed"
    };
    Ok(Value::map([
        (
            "manifest",
            Value::map([
                ("trial_id", text(trial, "id").into()),
                ("graph", graph_id.into()),
                ("until", until.into()),
                ("package_hash", package.package_hash.as_str().into()),
                ("seed", (seed as i64).into()),
                ("runtime", "OMEN runtime, in process".into()),
                ("fixture", fixture.as_str().into()),
                ("requests", if complete { "answered automatically by the studio, standing in for the host" } else { "left pending" }.into()),
                ("final_state_hash", dom.state_hash().into()),
            ]),
        ),
        (
            "summary",
            Value::map([
                ("instance_status", inst.status.as_str().into()),
                ("occurrences", (inst.occurrences.len() as i64).into()),
                ("obligations_open", (inst.obligations.values().filter(|o| !o.status.is_terminal()).count() as i64).into()),
                ("outcome", inst.terminal_outcome.as_deref().map_or(Value::Null, Value::from)),
                ("verdict", verdict.into()),
            ]),
        ),
        ("expectations", Value::List(expectations)),
        ("ticks", Value::List(ticks)),
    ]))
}

/// The kinds of a trial's expectations (SCRIBE section 20: a scenario defines its assertions; the studio owns test
/// definitions, section 3), each with the fields it reads:
/// - `occurred`: `node` happened (an occurrence of it ended with an outcome), with `outcome` if given, by tick
///   `by_tick` if given;
/// - `not_occurred`: no occurrence of `node` was made at all;
/// - `binding`: an occurrence that happened bound `role` to `entity`;
/// - `assertion`: at the end the assertion `proposition` is active, or not when `holds` is false;
/// - `obligation`: at the end the obligation `obligation` is in `status`;
/// - `status`: at the end the progression's instance is in `status`.
pub const EXPECTATIONS: [&str; 6] = ["occurred", "not_occurred", "binding", "assertion", "obligation", "status"];

/// Holds one expectation to what the trial did: the expectation as written, `passed`, and `found`, what the run did
/// in words. Read from the run's own record (the ticks' occurrences) and the instance at its end, never from the
/// graph's definition (section 20: "Distinguish assertion failure, runtime failure, and incomplete execution").
fn judge(x: &Value, ticks: &[Value], inst: &omen::GraphInstance) -> Value {
    let node = text(x, "node");
    let happened: Vec<(i64, String, BTreeMap<nexus::Text, Value>)> = ticks
        .iter()
        .flat_map(|t| {
            let tick = t.get("tick").and_then(Value::as_int).unwrap_or(0);
            list(t, "occurred").iter().filter(|o| o.get("outcome").and_then(Value::as_str).is_some()).map(move |o| {
                (tick, text(o, "node").to_string(), o.get("bindings").and_then(Value::as_map).cloned().unwrap_or_default())
            })
        })
        .collect();
    let outcome_at = |tick: i64, node: &str| -> String {
        ticks.iter().filter(|t| t.get("tick").and_then(Value::as_int) == Some(tick)).flat_map(|t| list(t, "occurred")).filter(|o| text(o, "node") == node).filter_map(|o| o.get("outcome").and_then(Value::as_str)).next().unwrap_or("").to_string()
    };
    let (passed, found) = match text(x, "op") {
        "occurred" => {
            let wanted = text(x, "outcome");
            let by = x.get("by_tick").and_then(Value::as_int);
            let matching: Vec<&(i64, String, BTreeMap<nexus::Text, Value>)> = happened.iter().filter(|(_, n, _)| n == node).collect();
            match matching.iter().find(|(t, n, _)| (wanted.is_empty() || outcome_at(*t, n) == wanted) && by.map_or(true, |b| *t <= b)) {
                Some((t, n, _)) => (true, format!("{node} happened at tick {t} with outcome {}", outcome_at(*t, n))),
                None => match matching.first() {
                    Some((t, n, _)) => (false, format!("{node} happened at tick {t} with outcome {}", outcome_at(*t, n))),
                    None => (false, format!("{node} did not happen")),
                },
            }
        }
        "not_occurred" => match inst.occurrences.values().find(|o| o.node_id == node) {
            Some(o) => (false, format!("{node} was {} (occurrence {})", o.status.as_str(), o.occurrence_id)),
            None => (true, format!("{node} did not happen")),
        },
        "binding" => {
            let (role, entity) = (text(x, "role"), text(x, "entity"));
            let bound: Vec<String> = happened.iter().filter_map(|(_, _, b)| b.get(role)).flat_map(|l| l.as_list().map(<[Value]>::to_vec).unwrap_or_default()).filter_map(|e| e.as_str().map(str::to_string)).collect();
            (bound.iter().any(|e| e == entity), if bound.is_empty() { format!("nothing that happened bound {role}") } else { format!("{role} was bound to {}", bound.join(", ")) })
        }
        "assertion" => {
            let proposition = text(x, "proposition");
            let holds = x.get("holds").and_then(Value::as_bool).unwrap_or(true);
            let active = inst.assertions.values().any(|a| a.active && a.proposition == proposition);
            (active == holds, format!("{proposition} is {}", if active { "established" } else { "not established" }))
        }
        "obligation" => {
            let id = text(x, "obligation");
            match inst.obligations.values().filter(|o| o.definition_id == id).last() {
                Some(o) => (o.status.as_str() == text(x, "status"), format!("{id} is {}", o.status.as_str())),
                None => (false, format!("{id} was never opened")),
            }
        }
        "status" => (inst.status.as_str() == text(x, "status"), format!("the progression is {}", inst.status.as_str())),
        other => (false, format!("{other:?} is not an expectation a trial knows")),
    };
    let mut out = x.as_map().cloned().unwrap_or_default();
    out.insert("passed".into(), passed.into());
    out.insert("found".into(), found.as_str().into());
    Value::Map(out.into())
}
