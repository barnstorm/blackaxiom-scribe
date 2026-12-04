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
        Value::Map(m) => Value::Map(m.iter().filter(|(k, _)| !keys.contains(&k.as_str())).map(|(k, x)| (k.clone(), x.clone())).collect()),
        other => other.clone(),
    }
}

/// The graph body the compiler and runtime see: authoring labels and notes are removed from the graph and
/// from each of its definitions. Nothing inside a definition (for example request parameters) is touched.
pub fn graph_body(graph: &Value) -> Value {
    let mut body = strip(graph, &["id", "label", "note"]);
    if let Value::Map(m) = &mut body {
        for section in ["nodes", "roles", "edges", "obligations", "constraints", "outcome_groups"] {
            if let Some(Value::List(items)) = m.get_mut(section) {
                for item in items.iter_mut() {
                    *item = strip(item, &["label", "note"]);
                }
            }
        }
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

/// Where a compiler diagnostic belongs: the graph, or the node inside a graph, that it names.
fn path_of(doc: &Value, definition_id: &str) -> String {
    for g in list(doc, "graphs") {
        let gid = text(g, "id");
        if gid == definition_id {
            return format!("graphs/{gid}");
        }
        for section in ["nodes", "roles", "obligations", "edges"] {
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
            diagnostics.push(Diagnostic { severity: Severity::Error, source: "editor", path, message: format!("{id} is defined more than once") });
            continue;
        }
        let source = SourceDocument { id: id.into(), kind: "graph".into(), source_path: "project.json".into(), schema_version: 1, revision: 1, body: graph_body(g) };
        if let Err(e) = authoring.add_document(source) {
            diagnostics.push(Diagnostic { severity: Severity::Error, source: "editor", path, message: format!("identifier must look like namespace:name ({})", e.message) });
        }
    }
    let result = Compiler::compile(&authoring, &SchemaRegistry::reference_default());
    for d in result.diagnostics {
        diagnostics.push(Diagnostic {
            severity: if d.severity == "error" { Severity::Error } else { Severity::Warning },
            source: "runtime",
            path: path_of(doc, &d.definition_id),
            message: d.message,
        });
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
                    diagnostics.push(Diagnostic {
                        severity: if d.severity == "error" { Severity::Error } else { Severity::Warning },
                        source: "runtime",
                        path: path_of(doc, &d.definition_id),
                        message: format!("{}: {}", d.code, d.message),
                    });
                }
                if !report.valid {
                    package = None;
                }
            }
            Err(e) => {
                diagnostics.push(Diagnostic { severity: Severity::Error, source: "runtime", path: "graphs".into(), message: format!("the pack does not lower to the runtime's content: {}", e.message) });
                package = None;
            }
        }
    }
    NarrativeCompiled { diagnostics, package }
}

/// References from graphs to shared symbols that do not resolve. OMEN accepts any name, so these are
/// warnings: the graph still compiles, and the reference is reported where it is used.
fn reference_checks(doc: &Value) -> Vec<Diagnostic> {
    let defined = |section: &str, id: &str| list(doc, section).iter().any(|d| text(d, "id") == id);
    let mut out = Vec::new();
    let mut warn = |u: &Use, message: String| out.push(Diagnostic { severity: Severity::Warning, source: "editor", path: u.path.clone(), message });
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
        events.entry(tick).or_default().push((text(e, "event_type").to_string(), e.get("payload").cloned().unwrap_or(Value::Map(BTreeMap::new())), "trial"));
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
                    let mut payload = BTreeMap::from([("request_id".to_string(), Value::from(req.request_id.as_str()))]);
                    if !status.is_empty() {
                        payload.insert("status".into(), status.into());
                    }
                    if dom.submit_input(&format!("trial:answer:{command}"), input, None, Value::Map(payload)).is_ok() {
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
                    ("bindings", Value::Map(o.bindings.iter().map(|(k, v)| (k.clone(), strs(v))).collect())),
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
                ("bindings", Value::Map(ex.bindings.iter().map(|(k, v)| (k.clone(), strs(v))).collect())),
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
            ]),
        ),
        ("ticks", Value::List(ticks)),
    ]))
}
