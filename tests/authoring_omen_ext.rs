//! OMEN authoring in the studio and EDICT Addendum 01 authoring (BA-CAR-001 SC-01, batch 3): every part of an OMEN
//! graph the narrative view had no control for gets one, and each is taken through create, edit, validate, save and
//! export, then loaded by `omen::load::content_pack` and run by OMEN alone; Addendum 01's declarative sections
//! (collections, procedures, stabilization, invariants and the general initial records) are authored in the world
//! view, exported in the world package and run by EDICT alone (SCRIBE AUT-003: "Authors shall be able to edit every
//! supported declarative definition without writing executable code"; section 8: "Expose all fields defined by the
//! runtime schema"; guidance 4.1 and 4.3).
//!
//! The forms are the studio page's own: `tests/page/harness.js` runs `src/studio_ui.html`'s script under Node with a
//! small stand-in for the browser's document, adds each definition with the page's own buttons and fills it through
//! the controls the page renders (found by their `data-fk`), and gives back the document the page posted. The
//! document then goes through the studio's real path (`POST /api/doc`, `GET /api/state`, `POST /api/export`), and the
//! exported content pack is loaded with `omen::load::content_pack` and run with `omen::OmenDomain` against OMEN's
//! reference narrative world, a stand-in for whatever fills the world slot. The world package is loaded with
//! `edict::WorldPackage::from_value` and run by `edict::World`.

use nexus::{json, Value};
use omen::{ContentPack, DomainConfig, OmenDomain, ReferenceNarrativeWorld};
use scribe::studio::StudioState;
use scribe::workspace::{list, text, Project};
use std::collections::BTreeMap;

fn v(t: &str) -> Value {
    json::parse(t).unwrap()
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-omen-ext-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

// ------------------------------------------------------------------------------------------------ the page harness

fn step(pairs: &[(&str, &str)]) -> Value {
    Value::Map(pairs.iter().map(|(k, v)| (k.into(), Value::from(*v))).collect())
}
fn add(group: &str) -> Value {
    step(&[("do", "add"), ("group", group)])
}
fn set(fk: &str, value: &str) -> Value {
    step(&[("do", "set"), ("fk", fk), ("value", value)])
}
fn click(fk: &str) -> Value {
    step(&[("do", "click"), ("fk", fk)])
}
fn view(label: &str) -> Value {
    step(&[("do", "view"), ("label", label)])
}
fn pick(kind: &str, id: &str) -> Value {
    Value::map([("do", "pick".into()), ("sel", Value::map([("kind", kind.into()), ("id", id.into())]))])
}
fn package() -> Value {
    step(&[("do", "package")])
}
fn see(text: &str) -> Value {
    step(&[("do", "see"), ("text", text)])
}
/// The block (a role's, a trigger's, a constraint's) that holds the control `fk` shows `text`.
fn see_within(fk: &str, text: &str) -> Value {
    step(&[("do", "see"), ("text", text), ("within", fk)])
}
const NARRATIVE: &str = "Progressions";
const BEHAVIOUR: &str = "Behaviour";
const STRUCTURE: &str = "Structure";

/// Runs the studio page's script under Node on the studio's current state, does `steps` on its controls, and posts
/// the document the page ended with to the studio (`POST /api/doc`, as the page does). Returns the studio's state.
fn drive(studio: &mut StudioState, steps: Vec<Value>) -> Value {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (_, state) = studio.handle("GET", "/api/state", "");
    let dir = temp_dir(&format!("page-{}", RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    let (state_path, steps_path, out_path) = (dir.join("state.json"), dir.join("steps.json"), dir.join("out.json"));
    std::fs::write(&state_path, json::encode(&state)).unwrap();
    std::fs::write(&steps_path, json::encode(&Value::List(steps))).unwrap();
    let root = env!("CARGO_MANIFEST_DIR");
    let out = std::process::Command::new("node")
        .arg(format!("{root}/tests/page/harness.js"))
        .arg(format!("{root}/src/studio_ui.html"))
        .args([&state_path, &steps_path, &out_path])
        .output()
        .expect("the page tests run the studio page under Node.js, which must be on the PATH");
    let result = std::fs::read_to_string(&out_path).ok().and_then(|t| json::parse(&t).ok()).unwrap_or(Value::Null);
    assert!(out.status.success(), "the page could not do a step: {}\n{}", String::from_utf8_lossy(&out.stderr), json::encode(&result));
    assert!(list(&result, "toasts").is_empty(), "the page refused something: {:?}", list(&result, "toasts"));
    let doc = result.get("doc").cloned().expect("the page's document");
    let (status, state) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    assert_eq!(status, 200, "{state:?}");
    let _ = std::fs::remove_dir_all(&dir);
    state
}

fn diagnostics(state: &Value) -> Vec<(String, String, String)> {
    list(state, "diagnostics").iter().map(|d| (text(d, "severity").to_string(), text(d, "path").to_string(), text(d, "message").to_string())).collect()
}

/// A project made with the blank template, with `sections` (the shared names a fixture needs, which the world view
/// declares) put in the document through the studio.
fn studio_with(name: &str, sections: &str) -> (std::path::PathBuf, StudioState) {
    let dir = temp_dir(name);
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let mut doc = studio.project.doc.clone();
    if let (Value::Map(m), Value::Map(add)) = (&mut doc, json::parse(sections).unwrap()) {
        m.extend(add);
    }
    let (status, reply) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    assert_eq!(status, 200, "{reply:?}");
    (dir, studio)
}

/// `GET /api/state` shows no error and no unresolved name, then `POST /api/export`; returns the exported files by
/// name, read back from disk.
fn validate_and_export(studio: &mut StudioState) -> BTreeMap<nexus::Text, Value> {
    let (_, state) = studio.handle("GET", "/api/state", "");
    let errors: Vec<_> = diagnostics(&state).into_iter().filter(|(s, _, _)| s == "error").collect();
    assert!(errors.is_empty(), "{errors:?}");
    let (status, reply) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 200, "{reply:?} {:?}", diagnostics(&state));
    list(&reply, "files")
        .iter()
        .filter_map(Value::as_str)
        .filter(|f| f.ends_with(".json"))
        .map(|f| (f.rsplit(['/', '\\']).next().unwrap().into(), json::parse(&std::fs::read_to_string(f).unwrap()).unwrap()))
        .collect()
}

/// The exported narrative, as OMEN alone loads it.
fn exported_pack(studio: &mut StudioState) -> (ContentPack, Value) {
    let files = validate_and_export(studio);
    let raw = files.iter().find(|(f, _)| f.ends_with(".cngpack.json")).map(|(_, v)| v.clone()).expect("the readable content pack is exported");
    // From here on only OMEN reads the pack.
    (omen::load::content_pack(&raw).expect("OMEN loads the exported content pack"), raw)
}

fn domain(pack: ContentPack, world: &ReferenceNarrativeWorld) -> OmenDomain {
    OmenDomain::create_domain(DomainConfig::new("dom:test", &world.world_id, 7), pack, &world.capabilities).expect("OMEN takes the pack")
}

fn without(v: &Value, key: &str) -> Value {
    let mut m = v.as_map().cloned().unwrap();
    m.remove(key);
    Value::Map(m.into())
}

fn graph_of<'a>(doc: &'a Value, id: &str) -> &'a Value {
    list(doc, "graphs").iter().find(|g| text(g, "id") == id).unwrap_or_else(|| panic!("graph {id}"))
}

fn part<'a>(g: &'a Value, section: &str, id: &str) -> &'a Value {
    list(g, section).iter().find(|x| text(x, "id") == id).unwrap_or_else(|| panic!("{section}/{id} in {}", json::encode(g)))
}

/// The shared names the OMEN fixtures use, declared as the world view declares them: event types, predicates (a
/// fact a role must know, a world fact), a relationship kind, an attribute, an observer policy and host actions.
const NAMES: &str = r#""modules": {"world": true, "narrative": true, "actors": false},
  "event_types": [{"id": "story:theft_seen", "fields": []}, {"id": "story:begin", "fields": []}, {"id": "story:clue", "fields": [{"name": "colour", "type": "string"}]},
    {"id": "story:adjourned", "fields": []}, {"id": "story:slight", "fields": []}, {"id": "story:brood_time", "fields": []}, {"id": "story:calm", "fields": []}, {"id": "story:sorry", "fields": []}],
  "predicates": [{"id": "story:unrest", "type": "bool"}, {"id": "story:saw_it", "type": "bool"}, {"id": "story:secret", "type": "bool"}, {"id": "story:weather", "type": "string"}],
  "relationship_kinds": [{"id": "story:trust", "label": "Trust", "from": "individual", "to": "individual"}],
  "attributes": [{"id": "rank", "type": "int", "of": ["individual"]}],
  "observer_policies": [{"id": "story:sealed"}],
  "host_actions": [{"id": "story:hearing"}, {"id": "story:paint"}]"#;

fn names_studio(name: &str) -> (std::path::PathBuf, StudioState) {
    studio_with(name, &format!("{{{NAMES}}}"))
}

/// A progression made in the page: the library's "+", renamed.
fn new_graph(id: &str) -> Vec<Value> {
    vec![view(NARRATIVE), add("Progressions"), set("id", id)]
}
/// A beat of the progression on the canvas, made from the library and renamed.
fn new_beat(id: &str, kind: &str) -> Vec<Value> {
    vec![add("Beats"), set("id", id), set("b.kind", kind)]
}
/// The condition at `fk` (a condition editor) set to `op` with its fields.
fn cond(fk: &str, op: &str, fields: &[(&str, &str)]) -> Vec<Value> {
    let mut s = vec![set(&format!("{fk}.op"), op)];
    s.extend(fields.iter().map(|(k, x)| set(&format!("{fk}.{k}"), x)));
    s
}
/// One more effect at the end of the effect list `fk`, of `ty`, with its fields.
fn effect(fk: &str, i: usize, ty: &str, fields: &[(&str, &str)]) -> Vec<Value> {
    let mut s = vec![click(&format!("{fk}.add")), set(&format!("{fk}.{i}.type"), ty)];
    s.extend(fields.iter().map(|(k, x)| set(&format!("{fk}.{i}.{k}"), x)));
    s
}

fn reasons(dom: &OmenDomain, graph: &str) -> Vec<(i64, String)> {
    dom.explain_activation(graph).iter().map(|d| (d.tick, d.reason.clone())).collect()
}

// ------------------------------------------------------------------------------------------------ the graph

/// The thefts of the trigger fixture, tick by tick: who is seen stealing, and whether there is unrest.
fn run_thefts(pack: ContentPack) -> (OmenDomain, Vec<(i64, String)>) {
    let mut world = ReferenceNarrativeWorld::new("world:town");
    for p in ["person:a", "person:b"] {
        world.add_entity(p, "individual", true);
    }
    world.set_fact("story:unrest", Value::Bool(true));
    let mut dom = domain(pack, &world);
    for tick in 1..=9 {
        world.advance_tick(1);
        let thieves: &[&str] = match tick {
            1 => &["person:a"],
            2 => &["person:a", "person:b"],
            4 | 8 => &["person:a"],
            9 => &["person:b"],
            _ => &[],
        };
        if tick == 9 {
            world.set_fact("story:unrest", Value::Bool(false));
        }
        for t in thieves {
            world.emit_event_with("story:theft_seen", None, vec![t.to_string()], Value::map([("where", "loc:market".into())]));
        }
        dom.process_epoch(&world, 64).unwrap();
    }
    let r = reasons(&dom, "story:theft");
    (dom, r)
}

/// SC-01.T1, T2 for a graph's own fields (SCRIBE section 8: "Create graph definitions with ID, version, arcs, roles,
/// nodes, semantic edges, constraints, outcome groups, default policy, and completion condition"; OMEN 7.2, 12.1):
/// the version, the arcs (a beat in the second arc), the completion condition and an activation trigger with its
/// event, condition, context map, instance limit, cooldown, deduplication key and priority are made and edited in the
/// page, saved, exported and run by OMEN alone: a theft seen starts an instance with the thief from the event's
/// subject and the place from its payload; the same thief within the cooldown, a third time, or with no unrest
/// starts none; the instance resolves when its completion condition holds. Raising the limit in the page lets the
/// third start.
#[test]
fn a_graph_its_trigger_arcs_and_completion_are_made_in_the_page_and_run_on_omen_alone() {
    let (dir, mut studio) = names_studio("graph");
    let mut steps = new_graph("story:theft");
    steps.extend([set("g.version", "3"), set("g.arcs", "main, aftermath"), click("g.addRole"), set("role.0.id", "story:thief"), set("role.0.mode", "context"), set("role.0.ctx", "thief")]);
    steps.extend(new_beat("story:noticed", "narrative"));
    steps.extend([set("b.arc", "aftermath"), set("b.role.story:thief", "1"), pick("graph", "story:theft"), click("g.done.add")]);
    steps.extend(cond("g.done", "outcome_is", &[("node", "story:noticed"), ("outcome", "done")]));
    steps.extend([
        click("g.addTrigger"),
        set("trg.0.id", "story:on_theft"),
        set("trg.0.event", "story:theft_seen"),
        set("trg.0.ctx", "thief=$subject, place=where"),
        set("trg.0.max", "2"),
        set("trg.0.cool", "3"),
        set("trg.0.dedup", "thief"),
        set("trg.0.pri", "5"),
        click("trg.0.when.add"),
    ]);
    steps.extend(cond("trg.0.when", "fact_equals", &[("key", "story:unrest"), ("value", "true")]));
    drive(&mut studio, steps);

    // Saved: the project on disk holds what the page made.
    let saved = Project::load(&dir).unwrap().doc;
    let g = graph_of(&saved, "story:theft");
    assert_eq!(g.get("version"), Some(&3.into()));
    assert_eq!(g.get("arcs"), Some(&v(r#"["main", "aftermath"]"#)));
    assert_eq!(g.get("completion_condition"), Some(&v(r#"{"op": "outcome_is", "node": "story:noticed", "outcome": "done"}"#)));
    assert_eq!(
        g.get("activation_triggers"),
        Some(&v(r#"[{"id": "story:on_theft", "event_type": "story:theft_seen", "condition": {"op": "fact_equals", "key": "story:unrest", "value": true},
            "context_map": {"thief": "$subject", "place": "where"}, "max_instances": 2, "cooldown_ticks": 3, "dedup_key": ["thief"], "priority": 5}]"#))
    );
    assert_eq!(text(part(g, "nodes", "story:noticed"), "arc_id"), "aftermath");
    assert_eq!(part(g, "roles", "story:thief"), &v(r#"{"id": "story:thief", "entity_type": "individual", "mode": "context", "context_key": "thief"}"#));

    // Exported and loaded by OMEN alone.
    let (pack, _) = exported_pack(&mut studio);
    let gd = &pack.graphs["story:theft"];
    assert_eq!((gd.version, gd.arcs.clone()), (3, vec!["main".to_string(), "aftermath".to_string()]));
    assert_eq!(gd.nodes["story:noticed"].arc_id, "aftermath");
    let t = &gd.activation_triggers[0];
    assert_eq!((t.id.as_str(), t.event_type.as_deref(), t.max_instances, t.cooldown_ticks, t.dedup_key.clone(), t.priority), ("story:on_theft", Some("story:theft_seen"), Some(2), 3, vec!["thief".to_string()], 5));

    let (dom, r) = run_thefts(pack);
    assert_eq!(
        r,
        vec![
            (1, "ACTIVATED".into()),
            (2, "TRIGGER_COOLDOWN".into()),
            (2, "ACTIVATED".into()),
            (4, "ACTIVATED".into()),
            (8, "TRIGGER_REPEAT_EXHAUSTED".into()),
            (9, "ELIGIBILITY_FALSE".into())
        ],
        "a's second theft is within the cooldown, a's third is over the limit, and b's last comes with no unrest"
    );
    let first = dom.instances.values().find(|i| i.context.get("thief") == Some(&"person:a".into())).unwrap();
    assert_eq!(first.context.get("place"), Some(&"loc:market".into()), "the place comes from the event's payload");
    assert_eq!(first.bindings["story:thief"].entities, vec!["person:a"]);
    assert_eq!(first.status.as_str(), "resolved", "the completion condition holds once the beat is done");
    assert!(dom.instances.values().all(|i| i.status.as_str() == "resolved"));

    // Edited in the page: a limit of three lets a's third theft start an instance.
    drive(&mut studio, vec![view(NARRATIVE), pick("graph", "story:theft"), set("trg.0.max", "3")]);
    let (pack, _) = exported_pack(&mut studio);
    let (_, r) = run_thefts(pack);
    assert_eq!(r[4], (8, "ACTIVATED".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ roles

fn witnesses(pack: ContentPack) -> (Vec<String>, Vec<String>) {
    let mut world = ReferenceNarrativeWorld::new("world:town");
    for (p, available) in [("person:a", true), ("person:b", false), ("person:c", true), ("person:d", true)] {
        world.add_entity(p, "individual", available);
    }
    for p in ["person:a", "person:b", "person:c"] {
        world.set_belief(p, "story:saw_it", true);
    }
    let mut dom = domain(pack, &world);
    let iid = dom.instantiate_graph("story:witnessing", BTreeMap::from([("thief".into(), Value::from("person:a"))]), "cmd:start").unwrap();
    for _ in 0..3 {
        world.advance_tick(1);
        dom.process_epoch(&world, 64).unwrap();
    }
    let inst = &dom.instances[&iid];
    let bound = |node: &str, role: &str| inst.occurrences.values().find(|o| o.node_id == node).map(|o| o.bindings[role].clone()).unwrap_or_default();
    (bound("story:noticed", "story:witness"), bound("story:inherit", "story:heir"))
}

/// SC-01.T1, T2 for roles (SCRIBE section 12: "Support fixed, context, dynamic, inherited, and collective binding
/// modes. Expose entity type, cardinality, selection predicate, ranking expression, scope, distinctness constraints,
/// availability requirements, and replacement policy"; OMEN 11): a role's required fact, its cardinality, the roles
/// it must be distinct from, whether it needs an available entity and whether it may be given to another, and an
/// inherited role with the node and role it inherits from, are made in the page and run on OMEN alone: the witness
/// is whoever knows the fact, never the thief, up to two, the unavailable one too; the heir is whom the latest
/// occurrence of the first beat bound. Ticking "must be available" in the page leaves the unavailable one out.
#[test]
fn roles_their_fact_cardinality_distinctness_availability_and_inheritance_are_made_in_the_page_and_run_on_omen_alone() {
    let (dir, mut studio) = names_studio("roles");
    let mut steps = new_graph("story:witnessing");
    steps.extend([click("g.addRole"), set("role.0.id", "story:thief"), set("role.0.mode", "context"), set("role.0.ctx", "thief")]);
    steps.extend([
        click("g.addRole"),
        set("role.1.id", "story:witness"),
        set("role.1.type", "individual"),
        set("role.1.min", "1"),
        set("role.1.max", "2"),
        set("role.1.distinct", "story:thief"),
        set("role.1.avail", ""),
        set("role.1.replace", ""),
        set("role.1.fact", "story:saw_it"),
    ]);
    steps.extend(new_beat("story:noticed", "narrative"));
    steps.extend([set("b.role.story:thief", "1"), set("b.role.story:witness", "1")]);
    steps.extend(new_beat("story:inherit", "narrative"));
    steps.extend(cond("b.when", "outcome_is", &[("node", "story:noticed"), ("outcome", "done")]));
    steps.extend([pick("graph", "story:witnessing"), click("g.addRole"), set("role.2.id", "story:heir"), set("role.2.mode", "inherited"), set("role.2.from_node", "story:noticed"), set("role.2.from_role", "story:witness"), set("role.2.avail", ""), set("role.2.max", "2")]);
    steps.extend([pick("beat", "story:inherit"), set("b.role.story:heir", "1")]);
    // Done when the heir's beat is: OMEN's default (every obligation closed) would end the run with the first beat.
    steps.extend([pick("graph", "story:witnessing"), click("g.done.add")]);
    steps.extend(cond("g.done", "outcome_is", &[("node", "story:inherit"), ("outcome", "done")]));
    drive(&mut studio, steps);

    let saved = Project::load(&dir).unwrap().doc;
    let g = graph_of(&saved, "story:witnessing");
    assert_eq!(
        part(g, "roles", "story:witness"),
        &v(r#"{"id": "story:witness", "entity_type": "individual", "mode": "dynamic", "min_cardinality": 1, "max_cardinality": 2, "distinct_from": ["story:thief"],
            "require_available": false, "replacement_allowed": false, "required_fact": "story:saw_it"}"#)
    );
    assert_eq!(
        part(g, "roles", "story:heir"),
        &v(r#"{"id": "story:heir", "entity_type": "individual", "mode": "inherited", "from_node": "story:noticed", "from_role": "story:witness", "max_cardinality": 2, "require_available": false}"#)
    );

    let (pack, _) = exported_pack(&mut studio);
    let w = &pack.graphs["story:witnessing"].roles["story:witness"];
    assert_eq!((w.min_cardinality, w.max_cardinality, w.distinct_from.clone(), w.require_available, w.replacement_allowed, w.required_fact.as_deref()), (1, 2, vec!["story:thief".to_string()], false, false, Some("story:saw_it")));
    let (witness, heir) = witnesses(pack);
    assert_eq!(witness, vec!["person:b", "person:c"], "who knows, not the thief, at most two, the unavailable one too");
    assert_eq!(heir, witness, "the heir is whom the first beat's latest occurrence bound");

    drive(&mut studio, vec![view(NARRATIVE), pick("graph", "story:witnessing"), set("role.1.avail", "1")]);
    let (pack, _) = exported_pack(&mut studio);
    let (witness, heir) = witnesses(pack);
    assert_eq!((witness, heir), (vec!["person:c".to_string()], vec!["person:c".to_string()]), "an entity must now be available");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ nodes

/// SC-01.T1, T2 for a node's fields (SCRIBE section 9's inspector: "Selection | Control policy, priority, cost,
/// exclusion keys"; "Repetition | Scope, maximum count, cooldown"; "Timing | Deadline, timeout, allowed
/// disposition"; "Recovery | Retry, suspension, substitution, failure, invalidation"; "Access | Observer and audience
/// visibility policies"; OMEN 8, 12, 15, 16): made in the page and run on OMEN alone.
#[test]
fn node_policy_cost_exclusion_visibility_order_repeat_timeout_failure_and_invalidation_are_made_in_the_page_and_run_on_omen_alone() {
    let (dir, mut studio) = names_studio("nodes");
    let mut steps = new_graph("story:court");
    steps.extend([click("g.addRole"), set("role.0.id", "story:petitioner"), set("role.0.type", "individual")]);
    // Repeated per instance: at most twice, two ticks apart; a hybrid beat.
    steps.extend(new_beat("story:rumour", "narrative"));
    steps.extend([set("b.policy", "hybrid"), set("b.rep", "1"), set("b.rep.max", "2"), set("b.rep.cool", "2")]);
    // Repeated per binding: once per petitioner, counted when it ends.
    steps.extend(new_beat("story:petition", "narrative"));
    steps.extend([set("b.role.story:petitioner", "1"), set("b.rep", "1"), set("b.rep.scope", "binding"), set("b.rep.roles", "story:petitioner"), set("b.rep.max", "1"), set("b.rep.onselect", "")]);
    // Two hearings that want one exclusion key: the cheaper is taken.
    for (id, cost) in [("story:accuse", "5"), ("story:pardon", "1")] {
        steps.extend(new_beat(id, "host_task"));
        steps.extend([set("b.cost", cost), set("b.excl", "story:verdict")]);
        steps.extend(effect("b.start", 0, "request_host_task", &[("task", "story:hearing")]));
        steps.extend([click("o.0.when.add")]);
        steps.extend(cond("o.0.when", "request_result_is", &[("value", "completed")]));
    }
    // A verdict read under seal, with two outcomes in a declared order.
    steps.extend(new_beat("story:verdict_read", "narrative"));
    steps.extend([set("b.vis", "story:sealed"), set("o.0.id", "mild"), click("o.addOutcome"), set("o.1.id", "harsh"), set("o.0.order", "1"), set("o.1.order", "2")]);
    // A deliberation that lapses three ticks after the court adjourns.
    steps.extend(new_beat("story:deliberation", "host_task"));
    steps.extend(effect("b.start", 0, "request_host_task", &[("task", "story:hearing")]));
    steps.extend([click("o.addOutcome"), set("o.1.id", "lapsed"), set("b.timeout", "3"), set("b.timeout.after", "story:adjourned"), set("b.timeout.outcome", "lapsed")]);
    steps.extend([click("o.0.when.add")]);
    steps.extend(cond("o.0.when", "request_result_is", &[("value", "completed")]));
    // A summons the world may refuse: retried once.
    steps.extend(new_beat("story:summons", "world_action"));
    steps.extend(effect("b.start", 0, "request_world_action", &[("action", "core:emit"), ("parameters", r#"{"event_type":"story:begin"}"#)]));
    steps.extend([set("b.fail", "retry"), set("b.fail.attempts", "2"), click("o.0.when.add")]);
    steps.extend(cond("o.0.when", "request_result_is", &[("value", "completed")]));
    // An appeal, invalidated while it is under way once the court closes.
    steps.extend(new_beat("story:appeal", "host_task"));
    steps.extend(effect("b.start", 0, "request_host_task", &[("task", "story:hearing")]));
    steps.extend([click("o.0.when.add")]);
    steps.extend(cond("o.0.when", "request_result_is", &[("value", "completed")]));
    steps.extend([click("b.inval.add")]);
    steps.extend(cond("b.inval", "gate_active", &[("gate_id", "story:closed")]));
    steps.extend([set("b.inval.states.active", "1"), set("b.inval.states.selected", ""), set("b.inval.states.suspended", "")]);
    steps.extend(new_beat("story:close", "narrative"));
    steps.extend(cond("b.when", "tick_at_least", &[("tick", "4")]));
    steps.extend(effect("o.0.fx", 0, "set_gate", &[("gate", "story:closed")]));
    // The court sits past the run: OMEN's default would end it once the first beats were done.
    steps.extend([pick("graph", "story:court"), click("g.done.add")]);
    steps.extend(cond("g.done", "tick_at_least", &[("tick", "50")]));
    drive(&mut studio, steps);

    let saved = Project::load(&dir).unwrap().doc;
    let g = graph_of(&saved, "story:court");
    let node = |id: &str| part(g, "nodes", id).clone();
    assert_eq!(node("story:rumour").get("policy"), Some(&"hybrid".into()));
    assert_eq!(node("story:rumour").get("repeat"), Some(&v(r#"{"scope": "instance", "max_count": 2, "cooldown_ticks": 2, "count_on_select": true}"#)));
    assert_eq!(node("story:petition").get("repeat"), Some(&v(r#"{"scope": "binding", "key_roles": ["story:petitioner"], "max_count": 1, "cooldown_ticks": 0, "count_on_select": false}"#)));
    assert_eq!((node("story:accuse").get("cost"), node("story:accuse").get("exclusion_keys")), (Some(&5.into()), Some(&v(r#"["story:verdict"]"#))));
    assert_eq!(node("story:verdict_read").get("visibility_policy"), Some(&"story:sealed".into()));
    assert_eq!(list(&node("story:verdict_read"), "outcomes").iter().map(|o| (text(o, "id").to_string(), o.get("order").cloned())).collect::<Vec<_>>(), vec![("mild".into(), Some(1.into())), ("harsh".into(), Some(2.into()))]);
    let d = node("story:deliberation");
    assert_eq!((d.get("timeout_ticks"), text(&d, "timeout_after_event"), text(&d, "timeout_outcome")), (Some(&3.into()), "story:adjourned", "lapsed"));
    assert_eq!(node("story:summons").get("failure_policy"), Some(&v(r#"{"kind": "retry", "max_attempts": 2}"#)));
    assert_eq!(node("story:appeal").get("invalidation"), Some(&v(r#"{"when": {"op": "gate_active", "gate_id": "story:closed"}, "states": ["active"]}"#)));

    let (pack, _) = exported_pack(&mut studio);
    let gd = &pack.graphs["story:court"];
    assert_eq!(format!("{:?}", gd.nodes["story:rumour"].policy), "Hybrid");
    assert_eq!((gd.nodes["story:accuse"].cost, gd.nodes["story:pardon"].cost), (5, 1));
    assert_eq!(gd.nodes["story:verdict_read"].visibility_policy, "story:sealed");

    let run = |pack: ContentPack| {
        let mut world = ReferenceNarrativeWorld::new("world:court");
        for p in ["person:a", "person:b"] {
            world.add_entity(p, "individual", true);
        }
        let mut dom = domain(pack, &world);
        let iid = dom.instantiate_graph("story:court", BTreeMap::new(), "cmd:start").unwrap();
        let mut ticks: Vec<Vec<String>> = Vec::new();
        let mut answers = 0;
        for tick in 0..=8 {
            if tick > 0 {
                world.advance_tick(1);
            }
            if tick == 2 {
                world.emit_event("story:adjourned", Value::map([]));
                // The first petitioner, heard, leaves: OMEN binds a dynamic role in canonical order and does not pass
                // over an entity whose repeat for its binding is spent, so the second is heard once the first is gone.
                world.set_available("person:a", false);
            }
            // The world refuses the first summons and carries out the second.
            for r in dom.read_pending_requests(Some("world")) {
                answers += 1;
                let status = if r.attempt == 1 { "failed" } else { "completed" };
                dom.submit_input(&format!("cmd:answer:{answers}"), "core:record_task_result", None, Value::map([("request_id", r.request_id.as_str().into()), ("status", status.into())])).unwrap();
            }
            let before: Vec<(String, u32)> = dom.instances[&iid].node_selected_counts.iter().map(|(k, n)| (k.clone(), *n)).collect();
            dom.process_epoch(&world, 64).unwrap();
            let after = &dom.instances[&iid].node_selected_counts;
            ticks.push(after.iter().filter(|(k, n)| before.iter().find(|(b, _)| b == *k).map_or(0, |(_, m)| *m) < **n).map(|(k, _)| k.clone()).collect());
        }
        (dom, iid, ticks)
    };
    let (dom, iid, ticks) = run(pack);
    let inst = &dom.instances[&iid];
    let selected_at = |node: &str| ticks.iter().enumerate().filter(|(_, t)| t.iter().any(|n| n == node)).map(|(i, _)| i as i64).collect::<Vec<_>>();
    assert_eq!(selected_at("story:rumour"), vec![0, 2], "twice, two ticks apart");
    let mut petitioners: Vec<Vec<String>> = inst.occurrences.values().filter(|o| o.node_id == "story:petition").map(|o| o.bindings["story:petitioner"].clone()).collect();
    petitioners.sort();
    assert_eq!(petitioners, vec![vec!["person:a".to_string()], vec!["person:b".to_string()]], "once for each petitioner");
    assert_eq!((selected_at("story:pardon"), selected_at("story:accuse")), (vec![0], vec![]), "the cheaper hearing holds the key; the other waits for it");
    let verdict = inst.occurrences.values().find(|o| o.node_id == "story:verdict_read").unwrap();
    assert_eq!(verdict.outcome_id.as_deref(), Some("mild"), "the first outcome in the declared order");
    assert!(dom.journal.iter().filter(|e| e.node_id.as_deref() == Some("story:verdict_read")).all(|e| e.visibility == "story:sealed"));
    assert!(dom.journal.iter().any(|e| e.node_id.as_deref() == Some("story:verdict_read")));
    let lapsed = inst.occurrences.values().find(|o| o.node_id == "story:deliberation").unwrap();
    assert_eq!((lapsed.status.as_str(), lapsed.outcome_id.as_deref()), ("expired", Some("lapsed")), "three ticks after the court adjourned");
    let summons: Vec<(u32, String)> = dom.outbox.values().filter(|r| r.action_type == "core:emit").map(|r| (r.attempt, r.status.as_str().to_string())).collect();
    assert_eq!(summons, vec![(1, "failed".to_string()), (2, "completed".to_string())], "a refused summons is asked again once");
    let appeal = inst.occurrences.values().find(|o| o.node_id == "story:appeal").unwrap();
    assert_eq!(appeal.status.as_str(), "invalidated", "the court closed while it was under way");

    // Edited in the page: the order of the outcomes and the costs of the hearings.
    drive(&mut studio, vec![view(NARRATIVE), pick("graph", "story:court"), pick("beat", "story:verdict_read"), set("o.0.order", "3"), pick("beat", "story:pardon"), set("b.cost", "9")]);
    let (pack, _) = exported_pack(&mut studio);
    let (dom, iid, ticks) = run(pack);
    let inst = &dom.instances[&iid];
    assert_eq!(inst.occurrences.values().find(|o| o.node_id == "story:verdict_read").unwrap().outcome_id.as_deref(), Some("harsh"));
    let selected_at = |node: &str| ticks.iter().enumerate().filter(|(_, t)| t.iter().any(|n| n == node)).map(|(i, _)| i as i64).collect::<Vec<_>>();
    assert_eq!((selected_at("story:accuse"), selected_at("story:pardon")), (vec![0], vec![]));
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ conditions

/// Every condition operator OMEN's loader reads (`omen::load::parse_cond`), each made in the condition builder of
/// the page, as the eligibility of a beat of its own (and `request_result_is` as an outcome's condition, where it
/// belongs). A beat is named after its operator.
const OPERATORS: [&str; 21] = [
    "lit", "all", "any", "not", "available", "knows", "relationship_at_least", "fact_equals", "event_occurred", "event_matched", "event_within", "attr_equals", "outcome_is", "obligation_is",
    "latest_obligation_is", "gate_active", "has_assertion", "disclosed", "tick_at_least", "all_obligations_disposed", "request_result_is",
];

/// SC-01.T1, T2 for conditions (SCRIBE section 11: "Use a typed expression tree... Support all, any, not, equality,
/// ordered comparisons, membership, existence, bounded count, and registered predicates"; OMEN 9): every operator,
/// the contextual event condition in its global and role scopes with a payload match and a consumption scope, is
/// built in the page's condition builder and run by OMEN alone. At the first tick only what is true without the
/// world's help holds; once the world gives each its reason, each beat happens.
#[test]
fn every_condition_operator_is_built_in_the_page_and_evaluated_by_omen_alone() {
    let (dir, mut studio) = names_studio("conditions");
    let mut steps = new_graph("story:signs");
    steps.extend([click("g.addRole"), set("role.0.id", "story:hero"), set("role.0.mode", "context"), set("role.0.ctx", "hero")]);
    steps.extend([click("g.addRole"), set("role.1.id", "story:friend"), set("role.1.mode", "context"), set("role.1.ctx", "friend"), set("role.1.avail", "")]);
    // The sources: an assertion, a gate and an obligation once the story begins; a tale told to a crowd; a request
    // to the world; the debt repaid at tick 4.
    steps.extend(new_beat("story:src", "narrative"));
    steps.extend(cond("b.when", "event_occurred", &[("event_type", "story:begin")]));
    steps.extend(effect("o.0.fx", 0, "establish_assertion", &[("proposition", "story:known"), ("perspective", "narrator")]));
    steps.extend(effect("o.0.fx", 1, "set_gate", &[("gate", "story:open")]));
    // The debt opens when its beat happens (open_on); the run is not done before the world has spoken.
    steps.extend([pick("graph", "story:signs"), click("g.addObligation"), set("id", "story:debt"), set("ob.open", "story:src"), set("ob.disp", "paid")]);
    steps.extend([pick("graph", "story:signs"), click("g.done.add")]);
    steps.extend(cond("g.done", "tick_at_least", &[("tick", "50")]));
    steps.extend(new_beat("story:tell", "disclose"));
    steps.extend(cond("b.when", "event_occurred", &[("event_type", "story:begin")]));
    steps.extend(effect("b.start", 0, "request_disclosure", &[("audience", "story:crowd"), ("content", "story:tale")]));
    steps.extend(new_beat("story:ask", "world_action"));
    steps.extend(cond("b.when", "event_occurred", &[("event_type", "story:begin")]));
    steps.extend(effect("b.start", 0, "request_world_action", &[("action", "core:emit"), ("parameters", r#"{"event_type":"story:begin"}"#)]));
    steps.extend([click("o.0.when.add")]);
    steps.extend(cond("o.0.when", "request_result_is", &[("value", "completed")]));
    steps.extend(new_beat("story:repay", "narrative"));
    steps.extend(cond("b.when", "tick_at_least", &[("tick", "4")]));
    steps.extend(effect("o.0.fx", 0, "dispose_obligation", &[("obligation", "story:debt"), ("disposition", "paid"), ("status", "fulfilled")]));
    // One beat per operator.
    let mut beat = |op: &str, when: Vec<Value>| {
        steps.extend(new_beat(&format!("story:c_{op}"), "narrative"));
        steps.extend(when);
    };
    beat("lit", cond("b.when", "lit", &[("value", "true")]));
    let mut all = cond("b.when", "all", &[]);
    all.extend([click("b.when.add")]);
    all.extend(cond("b.when.0", "tick_at_least", &[("tick", "1")]));
    all.extend([click("b.when.add")]);
    all.extend(cond("b.when.1", "not", &[]));
    all.extend(cond("b.when.1.arg", "lit", &[("value", "false")]));
    beat("all", all);
    let mut any = cond("b.when", "any", &[]);
    any.extend([click("b.when.add")]);
    any.extend(cond("b.when.0", "lit", &[("value", "false")]));
    any.extend([click("b.when.add")]);
    any.extend(cond("b.when.1", "event_occurred", &[("event_type", "story:begin")]));
    beat("any", any);
    let mut not = cond("b.when", "not", &[]);
    not.extend(cond("b.when.arg", "gate_active", &[("gate_id", "story:never")]));
    beat("not", not);
    // A condition on a role is read for the beat's binding of it: each such beat has its roles.
    let hero = set("b.role.story:hero", "1");
    let friend = set("b.role.story:friend", "1");
    beat("available", [vec![friend.clone()], cond("b.when", "available", &[("role", "story:friend")])].concat());
    beat("knows", [vec![hero.clone()], cond("b.when", "knows", &[("observer", "story:hero"), ("fact", "story:secret")])].concat());
    beat("relationship_at_least", [vec![hero.clone(), friend.clone()], cond("b.when", "relationship_at_least", &[("source", "story:hero"), ("target", "story:friend"), ("dimension", "story:trust"), ("value", "3")])].concat());
    beat("fact_equals", cond("b.when", "fact_equals", &[("key", "story:weather"), ("value", "\"rain\"")]));
    beat("event_occurred", cond("b.when", "event_occurred", &[("event_type", "story:begin")]));
    beat("event_matched", cond("b.when", "event_matched", &[("event_type", "story:clue"), ("scope", "global"), ("payload_equals", r#"{"colour": "red"}"#), ("consume", "story:clues")]));
    steps.extend(new_beat("story:c_event_matched_role", "narrative"));
    steps.push(hero.clone());
    steps.extend(cond("b.when", "event_matched", &[("event_type", "story:clue"), ("scope", "role"), ("role", "story:hero")]));
    let mut beat = |op: &str, when: Vec<Value>| {
        steps.extend(new_beat(&format!("story:c_{op}"), "narrative"));
        steps.extend(when);
    };
    beat("event_within", cond("b.when", "event_within", &[("event_type", "story:begin"), ("ticks", "5")]));
    beat("attr_equals", [vec![hero.clone()], cond("b.when", "attr_equals", &[("role", "story:hero"), ("key", "rank"), ("value", "2")])].concat());
    beat("outcome_is", cond("b.when", "outcome_is", &[("node", "story:src"), ("outcome", "done")]));
    beat("obligation_is", cond("b.when", "obligation_is", &[("obligation", "story:debt"), ("status", "open")]));
    beat("latest_obligation_is", cond("b.when", "latest_obligation_is", &[("obligation", "story:debt"), ("status", "fulfilled")]));
    beat("gate_active", cond("b.when", "gate_active", &[("gate_id", "story:open")]));
    beat("has_assertion", cond("b.when", "has_assertion", &[("proposition", "story:known")]));
    beat("disclosed", cond("b.when", "disclosed", &[("audience", "story:crowd"), ("content", "story:tale")]));
    beat("tick_at_least", cond("b.when", "tick_at_least", &[("tick", "3")]));
    let mut closed = cond("b.when", "all", &[]);
    closed.extend([click("b.when.add")]);
    closed.extend(cond("b.when.0", "all_obligations_disposed", &[]));
    closed.extend([click("b.when.add")]);
    closed.extend(cond("b.when.1", "has_assertion", &[("proposition", "story:known")]));
    beat("all_obligations_disposed", closed);
    drive(&mut studio, steps);

    // Every operator is in the saved graph, as the builder wrote it.
    let saved = Project::load(&dir).unwrap().doc;
    let g = graph_of(&saved, "story:signs");
    let when = |id: &str| part(g, "nodes", id).get("eligibility").cloned().unwrap();
    assert_eq!(when("story:c_event_matched"), v(r#"{"op": "event_matched", "event_type": "story:clue", "scope": "global", "payload_equals": {"colour": "red"}, "consume": "story:clues"}"#));
    assert_eq!(when("story:c_event_matched_role"), v(r#"{"op": "event_matched", "event_type": "story:clue", "scope": "role", "role": "story:hero", "payload_equals": {}}"#));
    assert_eq!(when("story:c_not"), v(r#"{"op": "not", "arg": {"op": "gate_active", "gate_id": "story:never"}}"#));
    assert_eq!(when("story:c_attr_equals"), v(r#"{"op": "attr_equals", "role": "story:hero", "key": "rank", "value": 2}"#));
    assert_eq!(when("story:c_latest_obligation_is"), v(r#"{"op": "latest_obligation_is", "obligation": "story:debt", "status": "fulfilled"}"#));
    let ops_used = json::encode(g);
    for op in OPERATORS {
        assert!(ops_used.contains(&format!("\"op\":\"{op}\"")) || ops_used.contains(&format!("\"op\": \"{op}\"")), "{op} is built in the page");
    }

    let (pack, _) = exported_pack(&mut studio);
    let mut world = ReferenceNarrativeWorld::new("world:signs");
    world.add_entity("person:hero", "individual", true);
    world.add_entity("person:friend", "individual", false);
    let mut dom = domain(pack, &world);
    let iid = dom.instantiate_graph("story:signs", BTreeMap::from([("hero".into(), Value::from("person:hero")), ("friend".into(), Value::from("person:friend"))]), "cmd:start").unwrap();
    dom.process_epoch(&world, 256).unwrap();
    let happened = |dom: &OmenDomain| -> Vec<String> {
        let mut l: Vec<String> = dom.instances[&iid].occurrences.values().filter(|o| o.node_id.starts_with("story:c_")).map(|o| o.node_id.clone()).collect();
        l.sort();
        l.dedup();
        l
    };
    assert_eq!(happened(&dom), vec!["story:c_lit", "story:c_not"], "at the first tick only what needs nothing from the world holds");

    // The world gives each its reason.
    world.advance_tick(1);
    world.set_fact("story:weather", "rain".into());
    world.set_available("person:friend", true);
    world.set_belief("person:hero", "story:secret", true);
    world.set_relationship("person:hero", "person:friend", "story:trust", 5);
    world.set_attr("person:hero", "rank", 2.into());
    world.emit_event("story:begin", Value::map([]));
    world.emit_event_with("story:clue", None, vec!["person:hero".into()], Value::map([("colour", "red".into())]));
    let mut answered = 0;
    for _ in 2..=6 {
        dom.process_epoch(&world, 256).unwrap();
        world.advance_tick(1);
        for (adapter, input, status) in [("world", "core:record_task_result", Some("completed")), ("disclosure", "core:acknowledge_disclosure", None)] {
            for r in dom.read_pending_requests(Some(adapter)) {
                answered += 1;
                let mut p = vec![("request_id", Value::from(r.request_id.as_str()))];
                if let Some(s) = status {
                    p.push(("status", s.into()));
                }
                dom.submit_input(&format!("cmd:a{answered}"), input, None, Value::map(p)).unwrap();
            }
        }
    }
    dom.process_epoch(&world, 256).unwrap();
    let mut expected: Vec<String> = OPERATORS.iter().filter(|op| **op != "request_result_is").map(|op| format!("story:c_{op}")).collect();
    expected.push("story:c_event_matched_role".into());
    expected.sort();
    assert_eq!(happened(&dom), expected, "each beat happens once its condition holds");
    let ask = dom.instances[&iid].occurrences.values().find(|o| o.node_id == "story:ask").unwrap();
    assert_eq!(ask.outcome_id.as_deref(), Some("done"), "the outcome waits for the request's result");
    assert_eq!(dom.instances[&iid].consumed_events.get("story:clues").map(|s| s.len()), Some(1), "the clue is consumed under its scope");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ effects

/// Every effect type OMEN's loader reads (`omen::load` `parse_effect`).
const EFFECTS: [&str; 10] = [
    "establish_assertion", "open_obligation", "dispose_obligation", "request_world_action", "request_disclosure", "set_gate", "clear_gate", "supersede_assertion", "request_host_task", "adjust_urgency",
];

/// SC-01.T1, T2 for effects (SCRIBE section 15: "Edit world-action and host-task requests through registered action
/// signatures"; OMEN 8, 13, 14, 16): every effect type is made in the page's effect editor and run by OMEN alone:
/// what one beat establishes, opens and sets, the next supersedes, closes and clears; it raises a later beat's
/// urgency, and asks the world, the audience and the host, with the parameters set in the page.
#[test]
fn every_effect_type_is_made_in_the_page_and_applied_by_omen_alone() {
    let (dir, mut studio) = names_studio("effects");
    let mut steps = new_graph("story:deeds");
    steps.extend([click("g.addRole"), set("role.0.id", "story:doer"), set("role.0.mode", "context"), set("role.0.ctx", "doer")]);
    // A beat that waits for a gate nobody sets: its urgency is raised, and it never happens.
    steps.extend(new_beat("story:later", "narrative"));
    steps.extend(cond("b.when", "gate_active", &[("gate_id", "story:never")]));
    steps.extend(new_beat("story:act", "narrative"));
    // The debt names as its opener a beat that never happens, so the effect alone opens it.
    steps.extend([pick("graph", "story:deeds"), click("g.addObligation"), set("id", "story:debt"), set("ob.open", "story:later"), set("ob.disp", "paid, forgiven"), pick("beat", "story:act")]);
    steps.extend(effect("o.0.fx", 0, "establish_assertion", &[("proposition", "story:old"), ("perspective", "story:town")]));
    steps.extend(effect("o.0.fx", 1, "open_obligation", &[("obligation", "story:debt")]));
    steps.extend(effect("o.0.fx", 2, "set_gate", &[("gate", "story:g")]));
    // The second beat waits a tick, so what the first did is seen before it is undone (a world_action node so its outcome may request external effects, OMEN 8.1).
    steps.extend(new_beat("story:undo", "world_action"));
    steps.extend(cond("b.when", "all", &[]));
    steps.extend([click("b.when.add")]);
    steps.extend(cond("b.when.0", "outcome_is", &[("node", "story:act"), ("outcome", "done")]));
    steps.extend([click("b.when.add")]);
    steps.extend(cond("b.when.1", "tick_at_least", &[("tick", "1")]));
    let fx = "o.0.fx";
    steps.extend(effect(fx, 0, "dispose_obligation", &[("obligation", "story:debt"), ("disposition", "paid"), ("status", "fulfilled")]));
    steps.extend(effect(fx, 1, "supersede_assertion", &[("old", "story:old"), ("new", "story:new"), ("perspective", "story:town")]));
    steps.extend(effect(fx, 2, "clear_gate", &[("gate", "story:g")]));
    steps.extend(effect(fx, 3, "adjust_urgency", &[("node", "story:later"), ("delta", "7")]));
    steps.extend(effect(fx, 4, "request_world_action", &[("action", "core:emit"), ("actor", "story:doer"), ("parameters", r#"{"event_type": "story:begin"}"#)]));
    steps.extend(effect(fx, 5, "request_disclosure", &[("audience", "story:crowd"), ("content", "story:deed"), ("parameters", r#"{"loud": true}"#)]));
    steps.extend(effect(fx, 6, "request_host_task", &[("task", "story:paint"), ("parameters", r#"{"colour": "blue"}"#)]));
    drive(&mut studio, steps);

    let saved = Project::load(&dir).unwrap().doc;
    let undo = part(graph_of(&saved, "story:deeds"), "nodes", "story:undo");
    let written: Vec<Value> = list(&list(undo, "outcomes")[0], "effects").to_vec();
    assert_eq!(
        Value::List(written),
        v(r#"[{"type": "dispose_obligation", "obligation": "story:debt", "disposition": "paid", "status": "fulfilled"},
             {"type": "supersede_assertion", "old": "story:old", "new": "story:new", "perspective": "story:town"},
             {"type": "clear_gate", "gate": "story:g"},
             {"type": "adjust_urgency", "node": "story:later", "delta": 7},
             {"type": "request_world_action", "action": "core:emit", "actor": "story:doer", "parameters": {"event_type": "story:begin"}},
             {"type": "request_disclosure", "audience": "story:crowd", "content": "story:deed", "parameters": {"loud": true}},
             {"type": "request_host_task", "task": "story:paint", "parameters": {"colour": "blue"}}]"#)
    );
    let all = json::encode(graph_of(&saved, "story:deeds"));
    for ty in EFFECTS {
        assert!(all.contains(&format!("\"type\":\"{ty}\"")), "{ty} is made in the page");
    }

    let (pack, _) = exported_pack(&mut studio);
    let mut world = ReferenceNarrativeWorld::new("world:deeds");
    world.add_entity("person:d", "individual", true);
    let mut dom = domain(pack, &world);
    let iid = dom.instantiate_graph("story:deeds", BTreeMap::from([("doer".into(), Value::from("person:d"))]), "cmd:start").unwrap();
    dom.process_epoch(&world, 64).unwrap();
    // After the first beat alone: established, open and set.
    let inst = &dom.instances[&iid];
    assert!(!inst.occurrences.values().any(|o| o.node_id == "story:undo"));
    assert!(inst.active_gates.contains("story:g"), "set");
    assert!(inst.assertions.values().any(|a| a.proposition == "story:old" && a.perspective == "story:town" && a.active), "established");
    assert_eq!(inst.obligations.values().map(|o| o.status.as_str().to_string()).collect::<Vec<_>>(), vec!["open"], "opened by the effect");
    world.advance_tick(1);
    dom.process_epoch(&world, 64).unwrap();
    let inst = &dom.instances[&iid];
    let active: Vec<(String, String, bool)> = inst.assertions.values().map(|a| (a.proposition.clone(), a.perspective.clone(), a.active)).collect();
    assert!(active.contains(&("story:old".into(), "story:town".into(), false)) && active.contains(&("story:new".into(), "story:town".into(), true)), "superseded: {active:?}");
    let debt: Vec<(String, Option<String>)> = inst.obligations.values().map(|o| (o.status.as_str().to_string(), o.disposition.clone())).collect();
    assert_eq!(debt, vec![("fulfilled".to_string(), Some("paid".to_string()))], "opened by the first beat, closed by the second");
    assert!(!inst.active_gates.contains("story:g"), "set, then cleared");
    assert_eq!(inst.urgency_adjustments.get("story:later"), Some(&7));
    let asked = |adapter: &str| dom.read_pending_requests(Some(adapter)).into_iter().map(|r| (r.action_type, r.parameters)).collect::<Vec<_>>();
    let world_asks = asked("world");
    assert_eq!(world_asks.len(), 1);
    assert_eq!(world_asks[0].0, "core:emit");
    assert_eq!(world_asks[0].1.get("event_type"), Some(&"story:begin".into()));
    let shown = asked("disclosure");
    assert_eq!(shown.len(), 1);
    assert_eq!(json::encode(&shown[0].1).contains("story:crowd") && json::encode(&shown[0].1).contains("story:deed"), true, "{:?}", shown[0].1);
    assert_eq!(asked("host"), vec![("story:paint".to_string(), v(r#"{"colour": "blue"}"#))]);
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ edges, obligations, constraints, groups

/// SC-01.T1, T2 for a graph's semantic edges, obligations, constraints, outcome groups and the capabilities the pack
/// needs (SCRIBE section 10: "For suspension and resumption, show the named token"; 13: "Expose hard constraints,
/// soft ranking terms ... deadlines, and escalation policies"; 14: "an obligation table with creation condition,
/// responsible scope, deadline, escalation, authorized dispositions, and terminal policy" and "an outcome-group
/// editor with minimum and maximum accepted outcome counts, eligible member outcomes"; OMEN 10, 13, 14, 17): an
/// insult suspends the brooding under a token that the calm resumes; an apology resolves the grudge with its
/// outcome as the disposition and the status set on the edge; the honour obligation escalates (a gate, urgency on
/// the duel) and lapses at its deadline as declared; the duel is blocked by a hard constraint until the rage gate is
/// up and penalised by a soft one; the progression resolves only when its outcome group is met; the declared
/// capabilities are what the pack requires, and a world without one is refused.
#[test]
fn edges_obligations_constraints_outcome_groups_and_capabilities_are_made_in_the_page_and_run_on_omen_alone() {
    let (dir, mut studio) = names_studio("feud");
    let mut steps = new_graph("story:feud");
    steps.extend(new_beat("story:insult", "narrative"));
    steps.extend(cond("b.when", "event_occurred", &[("event_type", "story:slight")]));
    steps.extend(new_beat("story:brood", "narrative"));
    steps.extend(cond("b.when", "event_occurred", &[("event_type", "story:brood_time")]));
    steps.extend(new_beat("story:calm", "narrative"));
    steps.extend(cond("b.when", "event_occurred", &[("event_type", "story:calm")]));
    steps.extend(new_beat("story:apology", "narrative"));
    steps.extend(cond("b.when", "event_occurred", &[("event_type", "story:sorry")]));
    steps.extend([set("o.0.id", "accepted")]);
    steps.extend(new_beat("story:duel", "narrative"));
    steps.extend(cond("b.when", "tick_at_least", &[("tick", "1")]));
    steps.extend([set("o.0.id", "won")]);
    // Edges, each made from its source beat.
    steps.extend([pick("beat", "story:insult"), click("b.addEdge"), set("e.target", "story:brood"), set("e.kind", "suspends"), set("e.token", "story:anger")]);
    steps.extend([pick("beat", "story:calm"), click("b.addEdge"), set("e.target", "story:brood"), set("e.kind", "resumes"), set("e.token", "story:anger")]);
    steps.extend([pick("beat", "story:apology"), click("b.addEdge"), set("e.target", "story:insult"), set("e.kind", "resolves"), set("e.token", "story:grudge"), set("e.status", "waived")]);
    // Obligations: the grudge, closed by the apology; honour, escalated and lapsing.
    steps.extend([pick("graph", "story:feud"), click("g.addObligation"), set("id", "story:grudge"), set("ob.open", "story:insult"), set("ob.disp", "accepted, lapsed"), set("ob.due", "50")]);
    steps.extend([
        pick("graph", "story:feud"),
        click("g.addObligation"),
        set("id", "story:honour"),
        set("ob.open", "story:insult"),
        set("ob.disp", "satisfied, lapsed"),
        set("ob.due", "4"),
        set("ob.req", "no"),
        click("ob.addEsc"),
        set("esc.0.id", "story:fume"),
        set("esc.0.after", "2"),
        set("esc.0.urg", "10"),
        set("esc.0.target", "story:duel"),
        set("esc.0.gate", "story:rage"),
        set("ob.dd", "lapsed"),
        set("ob.dd.status", "broken"),
    ]);
    // Constraints on the duel, and the outcome group the progression needs.
    steps.extend([pick("graph", "story:feud"), click("g.addConstraint"), set("con.0.id", "story:no_rage"), set("con.0.target", "story:duel"), set("con.0.code", "story:CALM")]);
    steps.extend(cond("con.0.when", "not", &[]));
    steps.extend(cond("con.0.when.arg", "gate_active", &[("gate_id", "story:rage")]));
    steps.extend([click("g.addConstraint"), set("con.1.id", "story:tired"), set("con.1.target", "story:duel"), set("con.1.severity", "soft"), set("con.1.penalty", "15")]);
    steps.extend(cond("con.1.when", "lit", &[("value", "true")]));
    steps.extend([click("g.addGroup"), set("og.0.id", "story:ending"), set("og.0.min", "1"), set("og.0.max", "1"), click("og.0.addMember"), set("og.0.m.0.node", "story:apology"), set("og.0.m.0.outcome", "accepted")]);
    steps.extend([click("g.done.add")]);
    steps.extend(cond("g.done", "lit", &[("value", "true")]));
    // The capabilities the pack needs from its world, declared in the project's settings.
    steps.extend([package(), set("pk.ncaps", "1"), set("pk.ncaps.history.read", "1"), set("pk.ncaps.state.query", "1")]);
    drive(&mut studio, steps);

    let saved = Project::load(&dir).unwrap().doc;
    let g = graph_of(&saved, "story:feud");
    let edges: Vec<Value> = list(g, "edges").iter().map(|e| without(e, "id")).collect();
    assert_eq!(
        Value::List(edges),
        v(r#"[{"source": "story:insult", "target": "story:brood", "kind": "suspends", "token": "story:anger"},
             {"source": "story:calm", "target": "story:brood", "kind": "resumes", "token": "story:anger"},
             {"source": "story:apology", "target": "story:insult", "kind": "resolves", "token": "story:grudge", "status": "waived", "source_outcome": "accepted"}]"#)
    );
    let honour = part(g, "obligations", "story:honour");
    assert_eq!(honour.get("escalation"), Some(&v(r#"[{"id": "story:fume", "after_ticks": 2, "urgency_delta": 10, "target_node": "story:duel", "activate_gate": "story:rage"}]"#)));
    assert_eq!(honour.get("deadline_disposition"), Some(&v(r#"{"disposition": "lapsed", "status": "broken"}"#)));
    assert_eq!(
        g.get("constraints"),
        Some(&v(r#"[{"id": "story:no_rage", "target_node": "story:duel", "condition": {"op": "not", "arg": {"op": "gate_active", "gate_id": "story:rage"}}, "severity": "hard", "soft_penalty": 0, "reason_code": "story:CALM"},
             {"id": "story:tired", "target_node": "story:duel", "condition": {"op": "lit", "value": "true"}, "severity": "soft", "soft_penalty": 15, "reason_code": "CONSTRAINT_BLOCKED"}]"#))
    );
    assert_eq!(g.get("outcome_groups"), Some(&v(r#"[{"id": "story:ending", "min_count": 1, "max_count": 1, "members": [{"node": "story:apology", "outcome": "accepted"}]}]"#)));
    assert_eq!(saved.get("narrative_capabilities"), Some(&v(r#"["history.read", "state.query"]"#)));

    let (pack, raw) = exported_pack(&mut studio);
    assert_eq!(raw.get("required_capabilities"), Some(&v(r#"["history.read", "state.query"]"#)));
    let mut world = ReferenceNarrativeWorld::new("world:feud");
    let mut narrow = world.clone();
    narrow.capabilities.remove("history.read");
    assert!(OmenDomain::create_domain(DomainConfig::new("dom:narrow", "world:feud", 1), pack.clone(), &narrow.capabilities).is_err(), "a world without a declared capability is refused");
    let mut dom = domain(pack, &world);
    let iid = dom.instantiate_graph("story:feud", BTreeMap::new(), "cmd:start").unwrap();
    let mut log: Vec<(i64, Vec<(String, String)>, Vec<String>, Vec<(String, String, Option<String>)>, Option<i64>, String)> = Vec::new();
    for tick in 0..=7 {
        if tick > 0 {
            world.advance_tick(1);
        }
        let ev = match tick {
            1 => Some("story:slight"),
            2 => Some("story:brood_time"),
            3 => Some("story:calm"),
            6 => Some("story:sorry"),
            _ => None,
        };
        if let Some(e) = ev {
            world.emit_event(e, Value::map([]));
        }
        let epoch = dom.process_epoch(&world, 64).unwrap();
        let inst = &dom.instances[&iid];
        let deferred: Vec<(String, String)> = epoch.deferred.iter().filter(|(_, n, _)| n == "story:brood" || n == "story:duel").map(|(_, n, r)| (n.clone(), r.clone())).collect();
        let nodes: Vec<String> = inst.occurrences.values().map(|o| o.node_id.clone()).collect();
        let obligations: Vec<(String, String, Option<String>)> = inst.obligations.values().map(|o| (o.definition_id.clone(), o.status.as_str().to_string(), o.disposition.clone())).collect();
        log.push((tick, deferred, nodes, obligations, inst.urgency_adjustments.get("story:duel").copied(), inst.status.as_str().to_string()));
    }
    let at = |t: usize| &log[t];
    assert!(at(0).1.contains(&("story:duel".into(), "story:CALM".into())) || at(1).1.contains(&("story:duel".into(), "story:CALM".into())), "the hard constraint blocks the duel: {:?}", &log[..2]);
    assert!(at(2).1.iter().any(|(n, r)| n == "story:brood" && r.contains("story:anger")), "the insult suspended the brooding under its token: {:?}", at(2).1);
    assert!(!at(2).2.contains(&"story:brood".to_string()) && at(3).2.contains(&"story:brood".to_string()), "the calm resumes it");
    assert!(at(3).4 == Some(10) && dom.instances[&iid].active_gates.contains("story:rage"), "honour escalated two ticks after it opened: {:?}", at(3));
    assert!(at(4).2.contains(&"story:duel".to_string()) || at(3).2.contains(&"story:duel".to_string()), "the duel once the rage gate is up");
    assert!(at(5).3.contains(&("story:honour".into(), "broken".into(), Some("lapsed".into()))), "honour lapses at its deadline as declared: {:?}", at(5).3);
    assert_ne!(at(5).5, "resolved", "the outcome group is not met before the apology");
    assert!(at(6).3.contains(&("story:grudge".into(), "waived".into(), Some("accepted".into()))), "the apology resolves the grudge: {:?}", at(6).3);
    assert_eq!(at(7).5, "resolved", "the outcome group is met");
    let duel = dom.instances[&iid].occurrences.values().find(|o| o.node_id == "story:duel").unwrap().occurrence_id.clone();
    let terms = dom.explain_selection(&duel).and_then(|s| s.ranking.iter().find(|r| r.node_id == "story:duel").map(|r| r.terms.context_adjustment));
    assert_eq!(terms, Some(-15), "the soft constraint is a ranking penalty, not a block");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ trials

fn run_trial(studio: &mut StudioState, id: &str) -> Value {
    let (status, report) = studio.handle("POST", "/api/trial", &json::encode(&Value::map([("trial_id", id.into())])));
    assert_eq!(status, 200, "{report:?}");
    report
}

fn verdicts(report: &Value) -> (String, Vec<(String, bool)>) {
    (
        text(report.get("summary").unwrap(), "verdict").to_string(),
        list(report, "expectations").iter().map(|x| (format!("{} {}", text(x, "op"), text(x, "node").to_string() + text(x, "role") + text(x, "proposition") + text(x, "obligation")), x.get("passed") == Some(&Value::Bool(true)))).collect(),
    )
}

/// SC-01.T1, T2 for trials (SCRIBE section 20: "Each scenario shall define ... initial fixture ... and assertions";
/// "Distinguish assertion failure, runtime failure, and incomplete execution"; the gap document's "narrative trial
/// assertions"): a trial's participants, what each knows, the relationships between them and its pass or fail
/// expectations are made in the page's trial drawer and run on OMEN through the studio and the command line. What a
/// participant knows and how much it trusts another decide which beats happen, and each expectation is held to what
/// the run did: a beat that happened by a tick with an outcome, one that did not, who a role bound, an assertion
/// established, an obligation's state and the progression's. A failed expectation fails the trial and `scribe run`
/// exits non-zero.
#[test]
fn trial_knowledge_relationships_and_expectations_are_made_in_the_page_and_judge_the_run() {
    let (dir, mut studio) = names_studio("trials");
    let mut steps = new_graph("story:rumours");
    steps.extend([click("g.addRole"), set("role.0.id", "story:teller"), set("role.0.type", "individual")]);
    steps.extend([click("g.addRole"), set("role.1.id", "story:listener"), set("role.1.type", "individual"), set("role.1.distinct", "story:teller")]);
    steps.extend(new_beat("story:whisper", "narrative"));
    steps.extend([set("b.role.story:teller", "1")]);
    steps.extend(cond("b.when", "knows", &[("observer", "story:teller"), ("fact", "story:secret")]));
    steps.extend(effect("o.0.fx", 0, "establish_assertion", &[("proposition", "story:spread")]));
    steps.extend(new_beat("story:bond", "narrative"));
    steps.extend([set("b.role.story:teller", "1"), set("b.role.story:listener", "1")]);
    steps.extend(cond("b.when", "relationship_at_least", &[("source", "story:teller"), ("target", "story:listener"), ("dimension", "story:trust"), ("value", "3")]));
    steps.extend(new_beat("story:never", "narrative"));
    steps.extend(cond("b.when", "gate_active", &[("gate_id", "story:no_gate")]));
    steps.extend([pick("graph", "story:rumours"), click("g.done.add")]);
    steps.extend(cond("g.done", "outcome_is", &[("node", "story:never"), ("outcome", "done")]));
    steps.extend([add("Trials"), set("tr.label", "Gossip"), set("tr.until", "3")]);
    for (i, p) in ["person:a", "person:b"].iter().enumerate() {
        steps.extend([click("tr.participants.add"), set(&format!("tr.p.{i}.id"), p), set(&format!("tr.p.{i}.ty"), "individual")]);
    }
    steps.extend([click("tr.knows.add"), set("tr.k.0.obs", "person:a"), set("tr.k.0.fact", "story:secret")]);
    steps.extend([click("tr.relationships.add"), set("tr.r.0.from", "person:a"), set("tr.r.0.to", "person:b"), set("tr.r.0.dim", "story:trust"), set("tr.r.0.val", "4")]);
    let expect = |i: usize, op: &str, fields: &[(&str, &str)]| {
        let mut s = vec![click("tr.expect.add"), set(&format!("tr.x.{i}.op"), op)];
        s.extend(fields.iter().map(|(k, x)| set(&format!("tr.x.{i}.{k}"), x)));
        s
    };
    steps.extend(expect(0, "occurred", &[("node", "story:whisper"), ("outcome", "done"), ("by_tick", "1")]));
    steps.extend(expect(1, "occurred", &[("node", "story:bond")]));
    steps.extend(expect(2, "not_occurred", &[("node", "story:never")]));
    steps.extend(expect(3, "binding", &[("role", "story:teller"), ("entity", "person:a")]));
    steps.extend(expect(4, "assertion", &[("proposition", "story:spread"), ("holds", "1")]));
    steps.extend(expect(5, "status", &[("status", "running")]));
    steps.extend(expect(6, "occurred", &[("node", "story:never")]));
    drive(&mut studio, steps);

    let saved = Project::load(&dir).unwrap().doc;
    let trial = list(&saved, "trials")[0].clone();
    let tid = text(&trial, "id").to_string();
    assert_eq!(trial.get("knows"), Some(&v(r#"[{"observer": "person:a", "fact": "story:secret"}]"#)));
    assert_eq!(trial.get("relationships"), Some(&v(r#"[{"from": "person:a", "to": "person:b", "dimension": "story:trust", "value": 4}]"#)));
    assert_eq!(list(&trial, "expect")[0], v(r#"{"op": "occurred", "node": "story:whisper", "outcome": "done", "by_tick": 1}"#));
    assert_eq!(list(&trial, "expect")[4], v(r#"{"op": "assertion", "proposition": "story:spread", "holds": true}"#));

    let report = run_trial(&mut studio, &tid);
    let (verdict, each) = verdicts(&report);
    assert_eq!(verdict, "failed");
    assert_eq!(each.iter().map(|(_, p)| *p).collect::<Vec<_>>(), vec![true, true, true, true, true, true, false], "{each:?}");
    let failed = &list(&report, "expectations")[6];
    assert!(text(failed, "found").contains("did not happen"), "the failure says what the run did: {failed:?}");
    // Headless, the command line holds the trial to the same expectations and fails it.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["run", dir.to_str().unwrap(), &tid]).output().unwrap();
    let printed = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(!out.status.success() && printed.contains("FAIL") && printed.contains("story:never"), "{printed}");

    // Edited in the page: the failing expectation is removed, and the trial passes, in the studio and headless.
    drive(&mut studio, vec![view(NARRATIVE), pick("trial", &tid), click("tr.x.6.remove")]);
    let (verdict, _) = verdicts(&run_trial(&mut studio, &tid));
    assert_eq!(verdict, "passed");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["run", dir.to_str().unwrap(), &tid]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));

    // Without what the teller knows and the trust, neither beat happens, and the expectations say so.
    drive(&mut studio, vec![view(NARRATIVE), pick("trial", &tid), click("tr.k.0.remove"), set("tr.r.0.val", "1")]);
    let (verdict, each) = verdicts(&run_trial(&mut studio, &tid));
    assert_eq!(verdict, "failed");
    assert_eq!(each.iter().map(|(_, p)| *p).collect::<Vec<_>>(), vec![false, false, true, false, false, true], "{each:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ diagnostics

/// Asserts each `(path, severity, source, words)` is among the studio's diagnostics, and, when one is an error, that
/// export is refused.
fn reported(studio: &mut StudioState, expected: &[(&str, &str, &str, &str)]) {
    let (_, state) = studio.handle("GET", "/api/state", "");
    let all: Vec<(String, String, String, String)> = list(&state, "diagnostics").iter().map(|d| (text(d, "path").into(), text(d, "severity").into(), text(d, "source").into(), text(d, "message").into())).collect();
    for (path, severity, source, words) in expected {
        assert!(
            all.iter().any(|(p, s, src, m)| p == path && s == severity && src == source && m.contains(words)),
            "expected {severity} from {source} at {path} saying {words:?}; got {all:#?}"
        );
    }
    if expected.iter().any(|(_, s, _, _)| *s == "error") {
        let (status, _) = studio.handle("POST", "/api/export", "");
        assert_eq!(status, 400, "an export with these problems is refused");
    }
}

fn graph_project(name: &str, graph: &str) -> (std::path::PathBuf, StudioState) {
    studio_with(name, &format!(r#"{{{NAMES}, "graphs": [{graph}]}}"#))
}

/// SC-01.T3, first sentence: an invalid OMEN definition of each kind this batch authors produces an actionable
/// diagnostic, at the definition and the field where one field is wrong, in words, and saying who objected: OMEN's
/// own loader (which stops at the first part it cannot read, so each of those is a project of its own) and
/// `validate_content`, or the editor's check of what OMEN would read differently without a word (a policy it reads
/// as hybrid, a closing status it reads as fulfilled, an outcome group member it never counts). Export is refused
/// while an error stands, and the page shows each in the definition's own form.
#[test]
fn invalid_omen_definitions_are_reported_at_the_definition_and_shown_in_its_form() {
    // What the loader refuses, one project each, reported at the part and, for a condition, at the field.
    let cases: [(&str, &str, &str, &str); 9] = [
        (r#"{"id": "g:a", "roles": [{"id": "g:r", "mode": "sideways"}], "nodes": []}"#, "graphs/g:a/roles/g:r", "unknown role mode", "role"),
        (r#"{"id": "g:a", "nodes": [{"id": "g:n", "policy": "sneaky", "outcomes": [{"id": "done"}]}]}"#, "graphs/g:a/nodes/g:n", "unknown control policy", "beat"),
        (r#"{"id": "g:a", "nodes": [{"id": "g:n", "repeat": {"max_count": 0}, "outcomes": [{"id": "done"}]}]}"#, "graphs/g:a/nodes/g:n", "max_count must be >= 1", "beat"),
        (r#"{"id": "g:a", "nodes": [{"id": "g:n", "failure_policy": "magic", "outcomes": [{"id": "done"}]}]}"#, "graphs/g:a/nodes/g:n", "is not fail, retry, resolve, suspend, substitute or invalidate", "beat"),
        (r#"{"id": "g:a", "nodes": [{"id": "g:n", "timeout_outcome": "done", "outcomes": [{"id": "done"}]}]}"#, "graphs/g:a/nodes/g:n", "needs timeout_ticks", "beat"),
        (r#"{"id": "g:a", "nodes": [{"id": "g:n", "eligibility": {"op": "event_matched", "event_type": "story:clue", "scope": "global", "role": "g:r"}, "outcomes": [{"id": "done"}]}]}"#, "graphs/g:a/nodes/g:n/eligibility", "the role scope names its role", "beat"),
        (r#"{"id": "g:a", "nodes": [{"id": "g:n", "outcomes": [{"id": "done", "effects": [{"type": "dispose_obligation", "obligation": "g:o", "disposition": "paid", "status": "lost"}]}]}]}"#, "graphs/g:a/nodes/g:n/outcomes/done/effects/0", "invalid terminal obligation status", "beat"),
        (r#"{"id": "g:a", "nodes": [{"id": "g:n", "outcomes": [{"id": "done"}]}], "obligations": [{"id": "g:o", "open_on": "g:n", "permitted_dispositions": ["x"], "deadline_disposition": {"disposition": "x", "status": "open"}}]}"#, "graphs/g:a/obligations/g:o", "not a terminal obligation status", "oblig"),
        (r#"{"id": "g:a", "nodes": [{"id": "g:n", "outcomes": [{"id": "done", "effects": [{"type": "adjust_urgency", "node": "g:n"}]}]}]}"#, "graphs/g:a/nodes/g:n/outcomes/done/effects/0", "delta", "beat"),
    ];
    for (i, (graph, path, words, kind)) in cases.iter().enumerate() {
        let (dir, mut studio) = graph_project(&format!("loader{i}"), graph);
        reported(&mut studio, &[(path, "error", "runtime", words)]);
        let id = path.split('/').nth(3).unwrap();
        let mut steps = vec![view(NARRATIVE), pick("graph", "g:a")];
        if *kind != "role" {
            steps.push(if *kind == "oblig" { pick("oblig", id) } else { pick("beat", id) });
        }
        steps.push(see(words));
        drive(&mut studio, steps);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // What OMEN's validation and the editor find, all at once.
    let (dir, mut studio) = graph_project(
        "invalid",
        r#"{"id": "g:a", "roles": [{"id": "g:r", "mode": "inherited", "from_node": "g:nowhere", "from_role": "g:r"}, {"id": "g:s", "distinct_from": ["g:ghost"]},
                                   {"id": "g:crowd", "max_cardinality": 3}, {"id": "g:heir", "mode": "inherited", "from_node": "g:n", "from_role": "g:crowd"}],
            "nodes": [
              {"id": "g:n", "roles": ["g:nobody"], "policy": "directed", "repeat": {"scope": "binding", "key_roles": ["g:s"], "max_count": 1}, "timeout_ticks": 2, "timeout_outcome": "g:lost",
               "outcomes": [{"id": "done", "effects": [{"type": "dispose_obligation", "obligation": "g:o", "disposition": "paid", "status": "fulfilled"}]}]},
              {"id": "g:watch", "policy": "observational", "start_effects": [{"type": "request_world_action", "action": "core:emit"}], "outcomes": [{"id": "done"}],
               "eligibility": {"op": "all", "args": [{"op": "outcome_is", "node": "g:gone", "outcome": "done"}, {"op": "event_matched", "event_type": "story:clue", "scope": "role", "role": "g:stranger"}]}}
            ],
            "edges": [{"id": "g:e", "source": "g:n", "target": "g:missing", "kind": "requires"}, {"id": "g:f", "source": "g:n", "target": "g:watch", "kind": "resolves", "source_outcome": "done"}],
            "obligations": [{"id": "g:o", "open_on": "g:n", "permitted_dispositions": ["paid"], "escalation": [{"id": "g:esc", "after_ticks": 1, "target_node": "g:vanished"}]}],
            "constraints": [{"id": "g:c", "target_node": "g:absent", "condition": {"op": "lit", "value": "true"}}],
            "outcome_groups": [{"id": "g:og", "min_count": 2, "max_count": 1, "members": [{"node": "g:n", "outcome": "g:none"}]}],
            "activation_triggers": [{"id": "g:t", "context_map": {"who": "$subject"}, "dedup_key": ["where"]}]}"#,
    );
    reported(
        &mut studio,
        &[
            ("graphs/g:a/roles/g:r", "error", "runtime", "inherits from unknown node g:nowhere"),
            ("graphs/g:a/roles/g:s", "error", "runtime", "unknown role g:ghost"),
            // OMEN's validation (omen 0b21dcd): the inherited role takes every entity its source bound, and g:crowd
            // may bind three where g:heir takes one.
            ("graphs/g:a/roles/g:heir", "error", "runtime", "INVALID_SCHEMA: role g:heir takes 1..1 entities and inherits role g:crowd, which binds 1..3"),
            ("graphs/g:a/nodes/g:n", "error", "runtime", "unknown role g:nobody"),
            ("graphs/g:a/nodes/g:n", "error", "runtime", "outcome g:lost"),
            ("graphs/g:a/nodes/g:watch", "error", "runtime", "cannot request world-changing actions"),
            ("graphs/g:a/edges/g:e", "error", "runtime", "unknown node"),
            ("graphs/g:a/edges/g:f", "error", "runtime", "names no obligation in its token"),
            ("graphs/g:a/activation_triggers/g:t", "error", "runtime", "must declare event_type or condition"),
            ("graphs/g:a/nodes/g:n", "error", "runtime", "UNSUPPORTED: node g:n: control policy Directed is not supported"),
            ("graphs/g:a/nodes/g:watch/eligibility", "error", "editor", "g:gone"),
            ("graphs/g:a/nodes/g:watch/eligibility", "error", "editor", "g:stranger"),
            ("graphs/g:a/obligations/g:o/escalation/g:esc", "error", "editor", "g:vanished"),
            ("graphs/g:a/constraints/g:c/target_node", "error", "editor", "g:absent"),
            ("graphs/g:a/outcome_groups/g:og", "error", "editor", "at least 2 and at most 1"),
            ("graphs/g:a/outcome_groups/g:og", "error", "editor", "g:none"),
            ("graphs/g:a/activation_triggers/g:t", "warning", "editor", "where"),
        ],
    );
    drive(
        &mut studio,
        vec![
            view(NARRATIVE),
            pick("graph", "g:a"),
            see("inherits from unknown node g:nowhere"),
            see_within("role.0.id", "inherits from unknown node g:nowhere"),
            see_within("role.3.id", "role g:heir takes 1..1 entities and inherits role g:crowd, which binds 1..3"),
            see("at least 2 and at most 1"),
            see("must declare event_type or condition"),
            pick("beat", "g:n"),
            see("Directed is not supported"),
            pick("oblig", "g:o"),
            see("g:vanished"),
            pick("edge", "g:e"),
            see("unknown node"),
        ],
    );
    // A trial's expectation that names nothing in its progression.
    let (_, state) = studio.handle("GET", "/api/state", "");
    let mut doc = state.get("doc").unwrap().clone();
    if let Value::Map(m) = &mut doc {
        m.insert("trials".into(), v(r#"[{"id": "trial:t", "graph": "g:a", "until": 1, "source": "manual", "expect": [{"op": "occurred", "node": "g:ghost"}, {"op": "obligation", "obligation": "g:o", "status": "gone"}]}]"#));
    }
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    reported(&mut studio, &[("trials/trial:t/expect/0", "error", "editor", "g:ghost"), ("trials/trial:t/expect/1", "error", "editor", "gone")]);
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ save and reload

/// SC-01.T3, second sentence: save and reload preserve unedited fields and references. Every part of a graph this
/// batch authors carries fields its form does not show (a note, keys of the author's own); one field is edited in
/// the page in each form, a beat and an obligation are renamed. The saved project.json holds every field nobody
/// edited as it was and the edited ones as the page set them; every reference to the renamed beat (an edge's ends,
/// an outcome group's member, a constraint's target, a condition, an effect, an escalation's target, an inherited
/// role's node, the completion condition) and obligation (an effect, a condition, a resolving edge's token) follows
/// the new name; reloading the project from disk gives the same document and the same content pack, which OMEN loads
/// with the edits and the new names.
#[test]
fn save_and_reload_keep_unedited_fields_and_references() {
    let graph = r#"{"id": "story:keep", "label": "Kept", "note": "author's", "x_colour": "teal", "version": 2, "arcs": ["main", "b"],
        "completion_condition": {"op": "outcome_is", "node": "story:first", "outcome": "done"},
        "activation_triggers": [{"id": "story:t", "event_type": "story:begin", "context_map": {"who": "$subject"}, "priority": 1, "x_t": 1}],
        "roles": [{"id": "story:who", "mode": "context", "context_key": "who", "entity_type": "individual", "x_r": "r"},
                  {"id": "story:heir", "mode": "inherited", "from_node": "story:first", "from_role": "story:who", "required_fact": "story:saw_it", "x_h": true}],
        "nodes": [
          {"id": "story:first", "label": "First", "kind": "narrative", "priority": 3, "cost": 2, "x_n": "keep me",
           "outcomes": [{"id": "done", "order": 1, "x_o": 1, "effects": [{"type": "open_obligation", "obligation": "story:debt"}, {"type": "adjust_urgency", "node": "story:first", "delta": 1}]}]},
          {"id": "story:second", "kind": "narrative", "eligibility": {"op": "all", "args": [{"op": "outcome_is", "node": "story:first", "outcome": "done"}, {"op": "obligation_is", "obligation": "story:debt", "status": "open"}]},
           "outcomes": [{"id": "done", "effects": [{"type": "dispose_obligation", "obligation": "story:debt", "disposition": "paid"}]}]}
        ],
        "edges": [{"id": "story:e", "source": "story:first", "target": "story:second", "kind": "resolves", "token": "story:debt", "source_outcome": "done", "x_e": 2}],
        "obligations": [{"id": "story:debt", "open_on": "story:first", "permitted_dispositions": ["paid", "done"], "deadline_ticks": 9, "x_ob": "y",
                         "escalation": [{"id": "story:esc", "after_ticks": 3, "target_node": "story:first", "x_s": 0}]}],
        "constraints": [{"id": "story:c", "target_node": "story:first", "condition": {"op": "lit", "value": "false"}, "x_c": "c"}],
        "outcome_groups": [{"id": "story:og", "min_count": 1, "max_count": 2, "members": [{"node": "story:first", "outcome": "done", "x_m": 1}], "x_g": "g"}]}"#;
    let (dir, mut studio) = graph_project("reload", graph);
    let before = studio.project.doc.clone();
    drive(
        &mut studio,
        vec![
            view(NARRATIVE),
            pick("graph", "story:keep"),
            set("g.version", "4"),
            set("trg.0.pri", "6"),
            set("role.1.fact", "story:secret"),
            set("con.0.penalty", "3"),
            set("og.0.max", "3"),
            pick("beat", "story:second"),
            set("b.cost", "8"),
            pick("oblig", "story:debt"),
            set("esc.0.after", "4"),
            pick("edge", "story:e"),
            set("e.status", "fulfilled"),
            // The renames, last.
            pick("beat", "story:first"),
            set("id", "story:opening"),
            pick("oblig", "story:debt"),
            set("id", "story:loan"),
        ],
    );
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(saved, studio.project.doc, "what the studio holds is what is on disk");
    let rename = |v: &Value| json::parse(&json::encode(v).replace("story:first", "story:opening").replace("story:debt", "story:loan")).unwrap();
    let mut expected = rename(graph_of(&before, "story:keep"));
    if let Value::Map(g) = &mut expected {
        g.insert("version".into(), 4.into());
        let edit = |g: &mut BTreeMap<nexus::Text, Value>, section: &str, i: usize, key: &str, value: Value| {
            if let Some(Value::List(l)) = g.get_mut(section) {
                if let Value::Map(m) = &mut l[i] {
                    m.insert(key.into(), value);
                }
            }
        };
        edit(g, "activation_triggers", 0, "priority", 6.into());
        edit(g, "roles", 1, "required_fact", "story:secret".into());
        edit(g, "constraints", 0, "soft_penalty", 3.into());
        edit(g, "outcome_groups", 0, "max_count", 3.into());
        edit(g, "nodes", 1, "cost", 8.into());
        edit(g, "edges", 0, "status", "fulfilled".into());
        if let Some(Value::List(obs)) = g.get_mut("obligations") {
            if let Value::Map(o) = &mut obs[0] {
                if let Some(Value::List(esc)) = o.get_mut("escalation") {
                    if let Value::Map(e) = &mut esc[0] {
                        e.insert("after_ticks".into(), 4.into());
                    }
                }
            }
        }
    }
    assert_eq!(graph_of(&saved, "story:keep"), &expected, "every unedited field kept, every reference renamed");
    for section in ["event_types", "predicates", "relationship_kinds", "attributes", "observer_policies", "host_actions", "entity_types", "rules"] {
        assert_eq!(saved.get(section), before.get(section), "{section}");
    }

    let (pack, raw) = exported_pack(&mut studio);
    let mut reloaded = StudioState::new(Project::load(&dir).unwrap());
    assert_eq!(reloaded.project.doc, saved);
    let (_, raw_again) = exported_pack(&mut reloaded);
    assert_eq!(raw_again, raw, "the same content pack");
    let gd = &pack.graphs["story:keep"];
    assert_eq!((gd.version, gd.nodes["story:second"].cost, gd.edges[0].source_node.as_str()), (4, 8, "story:opening"));
    assert_eq!(gd.obligations["story:loan"].escalation[0].after_ticks, 4);
    assert_eq!(gd.roles["story:heir"].required_fact.as_deref(), Some("story:secret"));
    assert_eq!(gd.outcome_groups[0].member_outcomes, vec![("story:opening".to_string(), "done".to_string())]);
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ EDICT Addendum 01

/// The world the Addendum 01 fixtures author their general-purpose state in: cards, creatures with an endurance,
/// players who hold sparks, and a world action that strikes a creature.
const DUEL: &str = r#""project": {"id": "duel:project", "version": "1.0.0", "label": "Duel", "world_id": "duel", "seed": 41, "profile": "abstract_rules"},
  "modules": {"world": true, "narrative": false, "actors": false},
  "entity_types": [{"id": "duel:card", "label": "Card", "holds_resources": false, "attributes": []},
    {"id": "duel:creature", "label": "Creature", "holds_resources": false, "attributes": [{"key": "endurance", "type": "int"}]},
    {"id": "duel:player", "label": "Player", "holds_resources": true, "attributes": []}],
  "units": ["spark"],
  "resources": [{"id": "duel:spark", "label": "Spark", "unit": "spark", "precision": 1, "allow_debt": false, "max_per_account": null}],
  "observer_policies": [{"id": "duel:seat_a"}],
  "entities": [{"id": "card:1", "type": "duel:card", "attrs": {}}, {"id": "card:2", "type": "duel:card", "attrs": {}},
    {"id": "creature:x", "type": "duel:creature", "attrs": {"endurance": 3}}, {"id": "creature:y", "type": "duel:creature", "attrs": {"endurance": 5}},
    {"id": "player:a", "type": "duel:player", "attrs": {}, "balances": {"duel:spark": 5}}, {"id": "player:b", "type": "duel:player", "attrs": {}, "balances": {"duel:spark": 5}}],
  "world_actions": [{"id": "duel:strike", "command": "core:set_attr", "inputs": ["target", "amount"],
    "parameters": {"entity": {"event_field": "target"}, "key": "endurance", "value": {"op": "sub", "args": [{"attr": {"entity": {"event_field": "target"}, "key": "endurance"}}, {"event_field": "amount"}]}}}]"#;

fn intent(id: &str, ty: &str, p: Value) -> nexus::Intent {
    nexus::Intent { operation_id: id.into(), issuer_id: "host:test".into(), actor_ref: None, action_type: ty.into(), schema_version: 1, effective_tick: None, expected_revisions: Default::default(), execution_epoch: None, parameters: p }
}

fn items(w: &edict::World, coll: &str) -> Vec<String> {
    w.state().rec("collections", coll).and_then(|c| c.get("items")).and_then(Value::as_list).map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn exported_world(studio: &mut StudioState) -> (edict::WorldPackage, Value) {
    let files = validate_and_export(studio);
    let raw = files.iter().find(|(f, _)| f.ends_with(".edictpack.json")).map(|(_, v)| v.clone()).expect("the world package is exported");
    // From here on only EDICT reads the package.
    (edict::WorldPackage::from_value(&raw).expect("EDICT loads the exported world package"), raw)
}

/// What the duel does on EDICT alone: the shuffle the active restriction refuses, a strike through the priority
/// window that the stabilization rule settles by moving the fallen creature to the discard, and the write the
/// content invariant refuses. Returns (shuffle refused, field, discard, sparks left, strike status, cap refused).
fn duel(wp: &edict::WorldPackage) -> (bool, Vec<String>, Vec<String>, i64, String, bool, Vec<String>) {
    let mut w = wp.instantiate(false).unwrap();
    let hand = items(&w, "hand:a");
    w.submit_command(&intent("sh", "core:collection_shuffle", Value::map([("collection", "hand:a".into())]))).unwrap();
    w.step().unwrap();
    let shuffle_refused = w.command_status("sh").unwrap().code == Some(nexus::ErrorCode::PreconditionFailed);
    let strike = intent(
        "op:1",
        "core:submit_operation",
        Value::map([
            ("id", "op:1".into()),
            ("window", "win:1".into()),
            ("actor", "player:a".into()),
            ("operation", "duel:strike".into()),
            ("account", "account:player:a".into()),
            ("parameters", Value::map([("target", "creature:x".into()), ("amount", 3.into())])),
        ]),
    );
    let pass = |n: &str, actor: &str| intent(n, "core:pass_window", Value::map([("window", "win:1".into()), ("actor", actor.into())]));
    let r = w.resolve_boundary(&[strike, pass("p1", "player:a"), pass("p2", "player:b")], None).unwrap();
    for rc in &r.receipts {
        assert_eq!(rc.status, nexus::Status::Completed, "{} {:?}: {}", rc.operation_id, rc.code, rc.message);
    }
    let status = w.state().rec("pending_ops", "op:1").and_then(|o| o.get("status")).and_then(Value::as_str).unwrap_or("").to_string();
    let sparks = w.state().balance("account:player:a", "duel:spark");
    w.submit_command(&intent("cap", "core:set_attr", Value::map([("entity", "creature:y".into()), ("key", "endurance".into()), ("value", 11.into())]))).unwrap();
    w.step().unwrap();
    let cap_refused = w.command_status("cap").unwrap().status != nexus::Status::Completed && w.state().attr_of("creature:y", "endurance") == Value::Int(5);
    (shuffle_refused, items(&w, "field:1"), items(&w, "discard:1"), sparks, status, cap_refused, hand)
}

/// The page steps that author the duel's general-purpose state: three collection definitions, a procedure with an
/// operation and its cost, a stabilization rule and an invariant, and the initial records that use them (three
/// collection instances, an active restriction and an open window).
fn duel_steps() -> Vec<Value> {
    let mut s = vec![view(STRUCTURE)];
    s.extend([add("Collections"), set("id", "duel:hand"), set("fm.kind", "sequence"), set("fm.members.duel:card", "1"), set("fm.capacity", "2"), set("fm.exclusive", "1"), set("fm.visibility", "duel:seat_a"), set("fm.others", "size"), set("fm.stream", "duel:shuffle")]);
    s.extend([add("Collections"), set("id", "duel:field"), set("fm.kind", "set"), set("fm.members.duel:creature", "1"), set("fm.exclusive", "1")]);
    s.extend([add("Collections"), set("id", "duel:discard"), set("fm.kind", "set"), set("fm.exclusive", "1"), set("fm.renew_incarnation", "1"), set("fm.mutations.insert", "1"), set("fm.mutations.move", "1")]);
    s.extend([add("Collection instances"), set("fm.params.id", "field:1"), set("fm.params.definition", "duel:field"), set("fm.params.items", "creature:y, creature:x")]);
    s.extend([add("Collection instances"), set("fm.params.id", "discard:1"), set("fm.params.definition", "duel:discard")]);
    s.extend([add("Collection instances"), set("fm.params.id", "hand:a"), set("fm.params.definition", "duel:hand"), set("fm.params.owner", "player:a"), set("fm.params.items", "card:2, card:1")]);
    s.extend([add("Active rule instances"), set("fm.params.id", "rule:no_shuffle"), set("fm.params.kind", "restriction"), set("fm.params.event_type", "core:collection_shuffle")]);
    s.extend([add("Procedure windows"), set("fm.params.id", "win:1"), set("fm.params.procedure", "duel:priority"), set("fm.params.actors", "player:a, player:b")]);
    s.extend([view(BEHAVIOUR), add("Procedures"), set("id", "duel:priority"), set("fm.selection", "sequential"), set("fm.order", "lifo"), click("fm.steps.add"), set("fm.steps.0.id", "main")]);
    s.extend([click("fm.steps.0.operations.add"), set("fm.steps.0.operations.0.action", "duel:strike"), set("fm.steps.0.operations.0.on_cancel", "refund"), click("fm.steps.0.operations.0.cost.add"), set("fm.steps.0.operations.0.cost.0.resource", "duel:spark"), set("fm.steps.0.operations.0.cost.0.quantity", "2")]);
    s.extend([add("Stabilization rules"), set("id", "duel:fall"), set("fm.boundary", "both"), set("fm.group", "0"), set("fm.entity_type", "duel:creature"), set("fm.max_iterations", "4")]);
    let c = "fm.condition";
    s.extend([set(&format!("{c}.k"), "op"), set(&format!("{c}.op"), "and")]);
    s.extend([set(&format!("{c}.a0.k"), "op"), set(&format!("{c}.a0.op"), "le"), set(&format!("{c}.a0.a0.k"), "attr"), set(&format!("{c}.a0.a0.key"), "endurance"), set(&format!("{c}.a0.a0.e.k"), "event_field"), set(&format!("{c}.a0.a0.e.f"), "entity"), set(&format!("{c}.a0.a1.v"), "0")]);
    s.extend([set(&format!("{c}.a1.k"), "op"), set(&format!("{c}.a1.op"), "contains"), set(&format!("{c}.a1.a0.k"), "record"), set(&format!("{c}.a1.a0.c"), "collections"), set(&format!("{c}.a1.a0.i.v"), "field:1"), set(&format!("{c}.a1.a0.fld"), "items"), set(&format!("{c}.a1.a1.k"), "event_field"), set(&format!("{c}.a1.a1.f"), "entity")]);
    s.extend([click("fm.effects.add"), set("fm.effects.0.type", "core:collection_move"), set("fm.effects.0.from.v", "field:1"), set("fm.effects.0.to.v", "discard:1"), set("fm.effects.0.item.k", "event_field"), set("fm.effects.0.item.f", "entity")]);
    s.extend([add("Invariants"), set("id", "duel:endurance_cap"), set("fm.entity_type", "duel:creature")]);
    let c = "fm.condition";
    s.extend([set(&format!("{c}.k"), "op"), set(&format!("{c}.op"), "le"), set(&format!("{c}.a0.k"), "attr"), set(&format!("{c}.a0.key"), "endurance"), set(&format!("{c}.a0.e.k"), "event_field"), set(&format!("{c}.a0.e.f"), "entity"), set(&format!("{c}.a1.v"), "10")]);
    s
}

/// SC-01.T1, T2 for EDICT Addendum 01 (E3.2: "A collection definition shall specify membership types, capacity,
/// uniqueness, order semantics, visibility, and permitted mutations"; E7.2: "procedure ID ... eligible actors,
/// permitted operation classes, selection policy, deadline or work limit"; ED-A015: "A stabilization rule shall
/// specify its evaluation boundary, condition, effects, priority or simultaneous group, and termination policy"; E6
/// invariants; guidance 4.1: "For rule-composition extensions, distinguish proposed operations, restrictions,
/// replacements, derived state, stabilization, and committed effects"): the general-purpose state is made and
/// edited in the world view, saved, exported in the world package and run by EDICT alone: the initial collections
/// hold what the page put in them, the active restriction refuses a shuffle, a strike submitted to the open window
/// is paid for, resolves when both players pass and leaves the creature at no endurance, and the stabilization rule
/// moves it from the field to the discard before the boundary ends; the invariant refuses a write over its cap.
/// Lowering the cost in the page is what the world then charges.
#[test]
fn addendum_01_general_state_is_made_in_the_page_and_run_on_edict_alone() {
    let (dir, mut studio) = studio_with("duel", &format!("{{{DUEL}}}"));
    drive(&mut studio, duel_steps());

    let saved = Project::load(&dir).unwrap().doc;
    let find = |section: &str, id: &str| list(&saved, section).iter().find(|d| text(d, "id") == id).cloned().unwrap_or_else(|| panic!("{section}/{id}"));
    assert_eq!(
        without(&find("collections", "duel:hand"), "label"),
        v(r#"{"id": "duel:hand", "kind": "sequence", "members": ["duel:card"], "capacity": 2, "exclusive": true, "visibility": "duel:seat_a", "others": "size", "stream": "duel:shuffle"}"#)
    );
    assert_eq!(without(&find("collections", "duel:discard"), "label"), v(r#"{"id": "duel:discard", "kind": "set", "exclusive": true, "renew_incarnation": true, "mutations": ["insert", "move"]}"#));
    assert_eq!(
        without(&find("procedures", "duel:priority"), "label"),
        v(r#"{"id": "duel:priority", "selection": "sequential", "order": "lifo", "steps": [{"id": "main", "operations": [{"action": "duel:strike", "on_cancel": "refund", "cost": [{"resource": "duel:spark", "quantity": 2}]}]}]}"#)
    );
    assert_eq!(
        without(&find("stabilization", "duel:fall"), "label"),
        v(r#"{"id": "duel:fall", "boundary": "both", "group": 0, "entity_type": "duel:creature", "max_iterations": 4,
            "condition": {"op": "and", "args": [{"op": "le", "args": [{"attr": {"entity": {"event_field": "entity"}, "key": "endurance"}}, 0]},
                                                 {"op": "contains", "args": [{"record": {"collection": "collections", "id": "field:1", "field": "items"}}, {"event_field": "entity"}]}]},
            "effects": [{"type": "core:collection_move", "args": {"from": "field:1", "to": "discard:1", "item": {"event_field": "entity"}}}]}"#)
    );
    assert_eq!(
        without(&find("invariants", "duel:endurance_cap"), "label"),
        v(r#"{"id": "duel:endurance_cap", "entity_type": "duel:creature", "condition": {"op": "le", "args": [{"attr": {"entity": {"event_field": "entity"}, "key": "endurance"}}, 10]}}"#)
    );
    let society: Vec<(String, Value)> = list(&saved, "society").iter().map(|e| (text(e, "command").to_string(), e.get("params").cloned().unwrap())).collect();
    assert!(society.contains(&("core:activate_rule".into(), v(r#"{"id": "rule:no_shuffle", "kind": "restriction", "event_type": "core:collection_shuffle"}"#))), "{society:?}");
    assert!(society.contains(&("core:open_window".into(), v(r#"{"id": "win:1", "procedure": "duel:priority", "actors": ["player:a", "player:b"]}"#))), "{society:?}");

    // Exported in the world package and loaded by EDICT alone, without SCRIBE.
    let (wp, raw) = exported_world(&mut studio);
    let content = raw.get("content").unwrap();
    assert_eq!(list(content, "collections").len(), 3);
    assert_eq!(list(content, "procedures").len(), 1);
    assert_eq!(list(content, "stabilization").len(), 1);
    assert_eq!(list(content, "invariants").len(), 1);
    let records = raw.get("initial_records").unwrap();
    assert_eq!((list(records, "collections").len(), list(records, "active_rules").len(), list(records, "windows").len()), (3, 1, 1), "written as initial records");
    assert_eq!(wp.content.collection_defs.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), vec!["duel:discard", "duel:field", "duel:hand"]);
    let (shuffle_refused, field, discard, sparks, status, cap_refused, hand) = duel(&wp);
    assert_eq!(hand, vec!["card:2", "card:1"], "a sequence keeps the order the page gave");
    assert!(shuffle_refused, "the active restriction refuses the shuffle");
    assert_eq!(status, "completed");
    assert_eq!((field, discard), (vec!["creature:y".to_string()], vec!["creature:x".to_string()]), "the stabilization rule moved the fallen creature");
    assert_eq!(sparks, 3, "the strike's cost of two was paid");
    assert!(cap_refused, "the invariant refuses an endurance over ten");

    // Edited in the page: the cost of the strike.
    drive(&mut studio, vec![view(BEHAVIOUR), pick("procedure", "duel:priority"), set("fm.steps.0.operations.0.cost.0.quantity", "1")]);
    let (wp, _) = exported_world(&mut studio);
    assert_eq!(duel(&wp).3, 4, "the world charges what the page now says");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T3 for Addendum 01: an invalid definition of each kind is reported where the author edits it, saying who
/// objected (EDICT's own parser of each section, EDICT's check of what a procedure permits, the world refusing an
/// initial record, or the editor), and export is refused; save and reload keep what the forms do not show and carry
/// a renamed collection definition and procedure to the records that name them, and the reloaded project exports
/// the same world package.
#[test]
fn addendum_01_invalid_definitions_are_reported_and_save_and_reload_keep_them() {
    let (dir, mut studio) = studio_with(
        "duel-invalid",
        &format!(
            r#"{{{DUEL},
          "collections": [{{"id": "duel:bag", "kind": "bag"}}, {{"id": "duel:pile", "kind": "set", "mutations": ["shuffle"]}}, {{"id": "duel:sack", "kind": "multiset"}},
                          {{"id": "duel:odd", "kind": "set", "members": ["duel:ghost"], "visibility": "duel:nobody"}}],
          "procedures": [{{"id": "duel:bad", "steps": [{{"id": "main", "operations": [{{"action": "duel:fly", "cost": [{{"resource": "duel:gold", "quantity": 1}}]}}]}}]}}],
          "stabilization": [{{"id": "duel:idle", "entity_type": "duel:creature", "condition": {{"op": "eq", "args": [1, 1]}}, "effects": []}},
                            {{"id": "duel:retry", "entity_type": "duel:creature", "on_limit": "retry", "condition": {{"op": "eq", "args": [1, 1]}}, "effects": [{{"type": "core:emit", "args": {{"event_type": "duel:x"}}}}]}},
                            {{"id": "duel:nobody", "entity_type": "duel:wraith", "condition": {{"op": "eq", "args": [1, 1]}}, "effects": [{{"type": "core:emit", "args": {{"event_type": "duel:x"}}}}]}}],
          "invariants": [{{"id": "duel:loose", "entity_type": "duel:creature", "condition": {{"op": "le", "args": [{{"event_field": "amount"}}, 1]}}}}],
          "society": [{{"id": "setup:collections", "command": "core:create_collection", "params": {{"id": "pile:1", "definition": "duel:unknown"}}}}]
        }}"#
        ),
    );
    reported(
        &mut studio,
        &[
            ("collections/duel:bag", "error", "runtime", "set, sequence, multiset or keyed"),
            ("collections/duel:pile", "error", "runtime", "cannot permit shuffle"),
            ("collections/duel:sack", "error", "runtime", "declares a capacity"),
            ("collections/duel:odd/members", "error", "editor", "duel:ghost"),
            ("collections/duel:odd/visibility", "warning", "editor", "duel:nobody"),
            ("procedures/duel:bad", "error", "runtime", "duel:fly"),
            ("stabilization/duel:idle", "error", "runtime", "effects must be a non-empty list"),
            ("stabilization/duel:retry", "error", "runtime", "on_limit"),
            ("stabilization/duel:nobody/entity_type", "error", "editor", "duel:wraith"),
            ("invariants/duel:loose/condition", "error", "editor", "amount"),
        ],
    );
    drive(&mut studio, vec![view(STRUCTURE), pick("collection", "duel:pile"), see("cannot permit shuffle"), view(BEHAVIOUR), pick("procedure", "duel:bad"), see("duel:fly"), pick("stabilization_rule", "duel:retry"), see("on_limit")]);
    let _ = std::fs::remove_dir_all(&dir);

    // What the world refuses only when the content is checked whole or put to use: a procedure's cost in a resource
    // nobody declared (EDICT's check of every procedure), and an instance of a definition nobody wrote (refused when
    // the world reaches its initial state, which it is asked to only when nothing else is wrong).
    for (i, (section, entry, path, words)) in [
        ("procedures", r#"{"id": "duel:dear", "steps": [{"id": "main", "operations": [{"action": "duel:strike", "cost": [{"resource": "duel:gold", "quantity": 1}]}]}]}"#, "procedures/duel:dear", "duel:gold"),
        ("society", r#"{"id": "setup:collections", "command": "core:create_collection", "params": {"id": "pile:1", "definition": "duel:unknown"}}"#, "society/setup:collections", "duel:unknown"),
    ]
    .into_iter()
    .enumerate()
    {
        let (dir, mut studio) = studio_with(&format!("duel-refused{i}"), &format!(r#"{{{DUEL}, "{section}": [{entry}]}}"#));
        reported(&mut studio, &[(path, "error", "runtime", words)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Save and reload: what the forms do not show is kept, and a rename is carried to what names it.
    let (dir, mut studio) = studio_with("duel-reload", &format!("{{{DUEL}}}"));
    drive(&mut studio, duel_steps());
    let mut doc = studio.project.doc.clone();
    if let Value::Map(m) = &mut doc {
        for section in ["collections", "procedures", "stabilization", "invariants"] {
            if let Some(Value::List(l)) = m.get_mut(section) {
                for d in l.iter_mut() {
                    if let Value::Map(x) = d {
                        x.insert("note".into(), format!("kept in {section}").as_str().into());
                    }
                }
            }
        }
    }
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    let before = studio.project.doc.clone();
    drive(
        &mut studio,
        vec![
            view(STRUCTURE),
            pick("collection", "duel:hand"),
            set("fm.capacity", "3"),
            view(BEHAVIOUR),
            pick("stabilization_rule", "duel:fall"),
            set("fm.max_iterations", "6"),
            pick("invariant", "duel:endurance_cap"),
            set("fm.condition.a1.v", "12"),
            pick("procedure", "duel:priority"),
            set("fm.work_limit", "5"),
            set("id", "duel:turn"),
            view(STRUCTURE),
            pick("collection", "duel:field"),
            set("id", "duel:board"),
        ],
    );
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(saved, studio.project.doc);
    let renamed = json::parse(&json::encode(&before).replace("duel:priority", "duel:turn").replace("duel:field", "duel:board")).unwrap();
    let find = |doc: &Value, section: &str, id: &str| list(doc, section).iter().find(|d| text(d, "id") == id).cloned().unwrap();
    let with = |d: Value, k: &str, x: Value| {
        let mut m = d.as_map().cloned().unwrap();
        m.insert(k.into(), x);
        Value::Map(m.into())
    };
    assert_eq!(find(&saved, "collections", "duel:hand"), with(find(&renamed, "collections", "duel:hand"), "capacity", 3.into()));
    assert_eq!(find(&saved, "collections", "duel:board"), find(&renamed, "collections", "duel:board"), "renamed, all else kept");
    assert_eq!(find(&saved, "stabilization", "duel:fall"), with(find(&renamed, "stabilization", "duel:fall"), "max_iterations", 6.into()), "the rule names the instance field:1, which no rename touches");
    assert_eq!(find(&saved, "procedures", "duel:turn"), with(find(&renamed, "procedures", "duel:turn"), "work_limit", 5.into()));
    let cap = find(&saved, "invariants", "duel:endurance_cap");
    assert_eq!(text(&cap, "note"), "kept in invariants");
    assert_eq!(cap.get("condition").and_then(|c| c.get("args")).map(|a| list(&Value::Map(BTreeMap::from([("l".into(), a.clone())]).into()), "l")[1].clone()), Some(12.into()));
    assert_eq!(saved.get("society"), renamed.get("society"), "the window names the renamed procedure, the instance the renamed definition");

    let (wp, raw) = exported_world(&mut studio);
    let mut reloaded = StudioState::new(Project::load(&dir).unwrap());
    let (again, raw_again) = exported_world(&mut reloaded);
    assert_eq!((again.package_hash(), raw_again), (wp.package_hash(), raw));
    let (_, field, discard, _, status, _, _) = duel(&wp);
    assert_eq!((status.as_str(), field, discard), ("completed", vec!["creature:y".to_string()], vec!["creature:x".to_string()]), "the renamed definitions run as before");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A strike submitted to the duel's open window, as the host submits it.
fn strike(id: &str, target: &str, amount: i64) -> nexus::Intent {
    intent(
        id,
        "core:submit_operation",
        Value::map([
            ("id", id.into()),
            ("window", "win:1".into()),
            ("actor", "player:a".into()),
            ("operation", "duel:strike".into()),
            ("account", "account:player:a".into()),
            ("parameters", Value::map([("target", target.into()), ("amount", amount.into())])),
        ]),
    )
}

/// (balance, reserved, available) of player a's sparks.
fn sparks(w: &edict::World) -> (i64, i64, i64) {
    let (st, a, spark) = (w.state(), "account:player:a", "duel:spark");
    (st.balance(a, spark), st.reserved(a, spark).unwrap_or(0), st.available(a, spark))
}

fn completed(w: &mut edict::World, intents: &[nexus::Intent]) {
    for rc in w.resolve_boundary(intents, None).unwrap().receipts {
        assert_eq!(rc.status, nexus::Status::Completed, "{} {:?}: {}", rc.operation_id, rc.code, rc.message);
    }
}

fn op_status(w: &edict::World, id: &str) -> String {
    w.state().rec("pending_ops", id).and_then(|o| o.get("status")).and_then(Value::as_str).unwrap_or("").to_string()
}

/// SC-01.T1, T2 for an operation class's cost policy (Addendum 01 E5.2 stage 4: "Compute modified costs and reserve
/// or pay them according to domain policy"; E7.1: "cost and reservation disposition"; EDICT 12.2: "A settlement shall
/// consume the associated reservation. Release unused reservations on cancellation or expiry."). The duel's strike,
/// paid when it is accepted, is switched in the page to reserve its cost. EDICT refuses the class while it still
/// says what becomes of a paid cost on cancellation, reported at that field and shown in the procedure's form, and
/// the export is refused; cleared in the page, it saves and exports with `cost_policy: reserve`. On EDICT alone the
/// strike then reserves its two sparks at acceptance (balance unchanged, two reserved, three available), a second
/// strike cancelled releases its two, and the first settles from its reservation when it completes.
#[test]
fn an_operation_class_that_reserves_its_cost_is_made_in_the_page_and_run_on_edict_alone() {
    let (dir, mut studio) = studio_with("duel-reserve", &format!("{{{DUEL}}}"));
    drive(&mut studio, duel_steps());
    // As authored by duel_steps: paid at acceptance.
    let (wp, _) = exported_world(&mut studio);
    let mut w = wp.instantiate(false).unwrap();
    completed(&mut w, &[strike("op:1", "creature:x", 3)]);
    assert_eq!(sparks(&w), (3, 0, 3), "a paid cost leaves the balance at acceptance");

    // Switched to reserve in the page; the class still refunds a paid cost on cancellation, which EDICT refuses.
    let op = "fm.steps.0.operations.0";
    drive(&mut studio, vec![view(BEHAVIOUR), pick("procedure", "duel:priority"), set(&format!("{op}.cost_policy"), "reserve")]);
    reported(&mut studio, &[("procedures/duel:priority/steps/0/operations/0/on_cancel", "error", "runtime", "duel:strike reserves its cost, which is released when it is cancelled or expires (spec 12.2): on_cancel applies to a paid cost")]);
    drive(&mut studio, vec![view(BEHAVIOUR), pick("procedure", "duel:priority"), see("on_cancel applies to a paid cost")]);
    // An unknown policy is refused at its own field.
    let mut doc = studio.project.doc.clone();
    let bad = json::parse(&json::encode(&doc).replace(r#""cost_policy":"reserve""#, r#""cost_policy":"borrow""#)).unwrap();
    assert_ne!(bad, doc, "the saved procedure names its policy");
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", bad)])));
    reported(&mut studio, &[("procedures/duel:priority/steps/0/operations/0/cost_policy", "error", "runtime", "cost_policy is pay or reserve, not \"borrow\"")]);
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc.clone())])));

    // Cleared in the page: saved, exported, and read by EDICT as a reserved cost.
    drive(&mut studio, vec![view(BEHAVIOUR), pick("procedure", "duel:priority"), set(&format!("{op}.on_cancel"), "")]);
    let saved = Project::load(&dir).unwrap().doc;
    doc = saved.clone();
    let procedure = list(&doc, "procedures").iter().find(|p| text(p, "id") == "duel:priority").unwrap().clone();
    assert_eq!(procedure.get("steps"), Some(&v(r#"[{"id": "main", "operations": [{"action": "duel:strike", "cost_policy": "reserve", "cost": [{"resource": "duel:spark", "quantity": 2}]}]}]"#)));
    let (wp, raw) = exported_world(&mut studio);
    let exported = list(raw.get("content").unwrap(), "procedures")[0].clone();
    assert_eq!(exported.get("steps"), procedure.get("steps"), "the package holds the class as the page made it");
    let class = &wp.content.procedures.iter().find(|p| p.id == "duel:priority").unwrap().steps[0].operations[0];
    assert_eq!((class.cost_policy, class.on_cancel), (edict::general::CostPolicy::Reserve, edict::general::Disposition::Keep));

    // On EDICT alone: reserved at acceptance, released on cancellation, settled on completion.
    let mut w = wp.instantiate(false).unwrap();
    assert_eq!(sparks(&w), (5, 0, 5));
    completed(&mut w, &[strike("op:1", "creature:x", 3)]);
    assert_eq!(sparks(&w), (5, 2, 3), "balance unchanged, two reserved, three available");
    assert_eq!((op_status(&w, "op:1").as_str(), w.state().rec("pending_ops", "op:1").and_then(|o| o.get("cost_policy")).cloned()), ("waiting", Some("reserve".into())));
    completed(&mut w, &[strike("op:2", "creature:y", 1)]);
    assert_eq!(sparks(&w), (5, 4, 1), "a second strike reserves two more");
    let refused = w.resolve_boundary(&[strike("op:3", "creature:y", 1)], None).unwrap();
    assert_eq!(refused.receipts[0].code, Some(nexus::ErrorCode::InsufficientResource), "a third would exceed what is available: {}", refused.receipts[0].message);
    assert_eq!(sparks(&w), (5, 4, 1), "the refused strike reserved nothing");
    completed(&mut w, &[intent("c:2", "core:cancel_operation", Value::map([("operation", "op:2".into())]))]);
    assert_eq!((op_status(&w, "op:2").as_str(), sparks(&w)), ("cancelled", (5, 2, 3)), "the cancelled strike's reservation is released");
    let pass = |n: &str, actor: &str| intent(n, "core:pass_window", Value::map([("window", "win:1".into()), ("actor", actor.into())]));
    completed(&mut w, &[pass("p1", "player:a"), pass("p2", "player:b")]);
    assert_eq!(op_status(&w, "op:1"), "completed");
    assert_eq!(sparks(&w), (3, 0, 3), "the completed strike is settled from its reservation");
    assert_eq!((items(&w, "field:1"), items(&w, "discard:1")), (vec!["creature:y".to_string()], vec!["creature:x".to_string()]), "the strike resolved and the fallen creature was moved");
    assert_eq!(w.state().attr_of("creature:y", "endurance"), Value::Int(5), "the cancelled strike did nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ the forms against OMEN's loader

/// The keys OMEN's loader reads in `block` of its own source, each with the variable it reads it from: `x.get("k")`,
/// `req_str(x, "k")`, `req_int(x, "k")`, and `"*"` for the loader's own helpers (`count`, `flag`, `text`), which read
/// the part being parsed.
fn reads(block: &str) -> Vec<(String, String)> {
    let parts: Vec<String> = block.replace("\\\"", "\u{1}").split('"').map(str::to_string).collect();
    let mut out = Vec::new();
    for i in (1..parts.len()).step_by(2) {
        let (code, key) = (&parts[i - 1], &parts[i]);
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            continue;
        }
        let ident = |s: &str| s.chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>().chars().rev().collect::<String>();
        if let Some(before) = code.strip_suffix(".get(") {
            // A chain may put `.get(` on the line after its receiver.
            out.push((ident(before.trim_end()), key.clone()));
        } else if let Some((_, args)) = code.rsplit_once("req_str(").or_else(|| code.rsplit_once("req_int(")).or_else(|| code.rsplit_once("str_list(")).or_else(|| code.strip_prefix("), ").map(|rest| ("", rest))) {
            if let Some(x) = args.strip_suffix(", ").and_then(|s| s.rsplit(", ").next()).filter(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
                out.push((x.to_string(), key.clone()));
            }
        } else if ["count(", "flag(", "text("].iter().any(|f| code.ends_with(f)) {
            out.push(("*".into(), key.clone()));
        }
    }
    out
}

/// What OMEN's loader (`omen::load`, read from OMEN's own source) reads for each part of a graph document, by form:
/// the part's block of `parse_graph_def` (or its own parser) and the variables the part is read from there. Every
/// key read in those parsers is attributed to exactly one form, or the test says which is not. Conditions and effects
/// have their own tests (every condition operator, every effect type).
fn omen_forms() -> BTreeMap<&'static str, std::collections::BTreeSet<String>> {
    let src = std::fs::read_to_string(format!("{}/../blackaxiom-omen/src/load.rs", env!("CARGO_MANIFEST_DIR"))).expect("OMEN's loader source beside SCRIBE").replace("\r\n", "\n");
    let between = |text: &str, from: &str, to: &str| -> String {
        let a = text.find(from).unwrap_or_else(|| panic!("omen::load no longer has {from}"));
        let b = text[a..].find(to).map(|b| a + b).unwrap_or_else(|| panic!("omen::load no longer has {to} after {from}"));
        text[a..b].to_string()
    };
    let graph = between(&src, "pub fn parse_graph_def", "\nfn parse_timeout");
    let blocks: [(&str, String, &[&str]); 20] = [
        ("graph", graph.clone(), &["v"]),
        ("trigger", between(&graph, "v.get(\"activation_triggers\")", "v.get(\"roles\")"), &["t"]),
        ("role", between(&src, "fn parse_role", "\npub fn parse_cond"), &["r", "*"]),
        ("role hold", between(&src, "fn parse_role", "\npub fn parse_cond"), &["h"]),
        ("node", between(&graph, "v.get(\"nodes\")", "v.get(\"edges\")") + &between(&src, "fn parse_timeout", "\nfn parse_invalidation"), &["n", "*"]),
        ("node repeat", between(&graph, "v.get(\"nodes\")", "v.get(\"edges\")"), &["rep"]),
        ("node outcome", between(&graph, "v.get(\"nodes\")", "v.get(\"edges\")"), &["o"]),
        ("node failure policy", between(&src, "fn parse_failure_policy", "\n}\n"), &["v"]),
        ("node invalidation", between(&src, "fn parse_invalidation", "\n}\n"), &["v"]),
        ("edge", between(&graph, "v.get(\"edges\")", "v.get(\"constraints\")"), &["e"]),
        ("connection correlation", between(&src, "fn parse_correlation", "\n}\n"), &["m"]),
        ("fallback", between(&src, "fn parse_milestone_fallback", "\n}\n"), &["f"]),
        ("beat's other way", between(&src, "fn parse_scripted_alternate", "\n}\n"), &["m"]),
        ("constraint", between(&graph, "v.get(\"constraints\")", "v.get(\"obligations\")"), &["c"]),
        ("obligation", between(&graph, "v.get(\"obligations\")", "v.get(\"outcome_groups\")"), &["o"]),
        ("obligation escalation", between(&graph, "v.get(\"obligations\")", "v.get(\"outcome_groups\")"), &["step"]),
        ("obligation deadline disposition", between(&graph, "v.get(\"obligations\")", "v.get(\"outcome_groups\")"), &["d"]),
        ("obligation resolution condition", between(&graph, "v.get(\"obligations\")", "v.get(\"outcome_groups\")"), &["rc"]),
        ("outcome group", between(&graph, "v.get(\"outcome_groups\")", "Ok(g)"), &["og"]),
        ("outcome group member", between(&graph, "v.get(\"outcome_groups\")", "Ok(g)"), &["m"]),
    ];
    let mut forms = BTreeMap::new();
    for (form, block, vars) in &blocks {
        let keys: std::collections::BTreeSet<String> = reads(block).into_iter().filter(|(x, _)| vars.contains(&x.as_str())).map(|(_, k)| k).collect();
        assert!(!keys.is_empty(), "no key of OMEN's loader found for the {form}");
        forms.insert(*form, keys);
    }
    // A second name the loader still takes for a key the form writes: the form writes the first and shows either.
    for (form, second, first) in [("constraint", "expiry", "expires_at_tick"), ("constraint", "hard", "severity"), ("outcome group", "evaluation_boundary", "deadline_ticks")] {
        let keys = forms.get_mut(form).unwrap();
        assert!(keys.contains(first) && keys.remove(second), "OMEN's loader no longer reads {second} for {first} in the {form}");
    }
    // A key the loader reads and nothing in the runtime acts on has no control (SC-R01): when OMEN acts on it, this fails.
    let runtime = std::fs::read_to_string(format!("{}/../blackaxiom-omen/src/domain.rs", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert!(!runtime.contains("ScriptedAlternate::SetGate"), "OMEN acts on a gate as a scripted beat's other way: the beat form owes it a control");
    assert!(forms.get_mut("beat's other way").unwrap().remove("set_gate"));
    // Nothing the parsers read is left out of a form: every (variable, key) read is one of the forms above.
    let attributed: std::collections::BTreeSet<(String, String)> =
        blocks.iter().flat_map(|(_, block, vars)| reads(block).into_iter().filter(|(x, _)| vars.contains(&x.as_str())).collect::<Vec<_>>()).collect();
    let whole = graph + &between(&src, "fn parse_timeout", "\npub fn parse_cond") + &between(&src, "fn parse_failure_policy", "\n}\n");
    for read in reads(&whole) {
        // The check that no two parts of a section share an id reads every part's id (`x`), as each part's own
        // block reads it.
        if read == ("x".to_string(), "id".to_string()) {
            continue;
        }
        assert!(attributed.contains(&read), "OMEN's loader reads {read:?}, which no form of this test is held to");
    }
    forms
}

/// The keys the exported pack's graph holds for each form, over every part of that form.
fn pack_forms(graph: &Value) -> BTreeMap<&'static str, std::collections::BTreeSet<String>> {
    let mut forms: BTreeMap<&'static str, std::collections::BTreeSet<String>> = BTreeMap::new();
    let mut add = |form: &'static str, x: &Value| {
        if let Some(m) = x.as_map() {
            forms.entry(form).or_default().extend(m.keys().map(|k| k.to_string()));
        }
    };
    add("graph", graph);
    let items = |v: &Value, k: &str| list(v, k).to_vec();
    for t in items(graph, "activation_triggers") {
        add("trigger", &t);
    }
    for r in items(graph, "roles") {
        add("role", &r);
        r.get("hold").map(|h| add("role hold", h));
    }
    for n in items(graph, "nodes") {
        add("node", &n);
        n.get("repeat").map(|x| add("node repeat", x));
        n.get("failure_policy").map(|x| add("node failure policy", x));
        n.get("invalidation").map(|x| add("node invalidation", x));
        n.get("alternate_disposition").map(|x| add("beat's other way", x));
        for o in items(&n, "outcomes") {
            add("node outcome", &o);
        }
    }
    graph.get("constraint_fallback").map(|x| add("fallback", x));
    for e in items(graph, "edges") {
        add("edge", &e);
        e.get("binding_correlation").map(|x| add("connection correlation", x));
    }
    for c in items(graph, "constraints") {
        add("constraint", &c);
    }
    for o in items(graph, "obligations") {
        add("obligation", &o);
        o.get("deadline_disposition").map(|x| add("obligation deadline disposition", x));
        for c in items(&o, "resolution_conditions") {
            add("obligation resolution condition", &c);
        }
        for s in items(&o, "escalation") {
            add("obligation escalation", &s);
        }
    }
    for og in items(graph, "outcome_groups") {
        add("outcome group", &og);
        og.get("fallback").map(|x| add("fallback", x));
        for m in items(&og, "members") {
            add("outcome group member", &m);
        }
    }
    forms
}

/// SC-01.T1 (the correction: "Inventory each supported runtime schema"; SCRIBE section 8: "Expose all fields defined
/// by the runtime schema"): the narrative forms write every key OMEN's loader reads, and nothing else. One
/// progression is made in the page with every control of the graph, trigger, role, beat, connection, constraint,
/// obligation and outcome-group forms set (a role in each mode, a beat of each failure policy, a connection that
/// resolves and one that escalates); the exported pack's keys, form by form, are exactly the keys OMEN's own loader
/// source reads for that form. A key OMEN adds to one form fails here even when another form already has a key of
/// that name.
#[test]
fn the_narrative_forms_write_every_key_omens_loader_reads() {
    let omen = omen_forms();
    let (dir, mut studio) = studio_with(
        "omen-keys",
        &format!(r#"{{{NAMES}, "entity_types": [{{"id": "story:person", "label": "Person", "holds_resources": false, "attributes": []}}], "entities": [{{"id": "person:x", "type": "story:person", "attrs": {{}}}}]}}"#),
    );
    let mut s = new_graph("story:all");
    s.extend([set("g.version", "2"), set("g.arcs", "main, side"), set("g.policy", "hybrid"), set("g.partial", "1"), set("g.late", "set_gate"), set("g.late.gate", "story:late_gate"), click("g.done.add")]);
    s.extend([set("g.arcpol.side", "hybrid"), set("g.susp", "hold"), set("g.fallback", "set_gate"), set("g.fallback.gate", "story:torn")]);
    s.extend([click("g.addTrigger"), set("trg.0.event", "story:begin"), click("trg.0.when.add"), set("trg.0.ctx", "who=$subject"), set("trg.0.max", "2"), set("trg.0.cool", "1"), set("trg.0.dedup", "who"), set("trg.0.pri", "3")]);
    s.extend([click("g.addRole"), set("role.0.id", "story:who"), set("role.0.mode", "context"), set("role.0.ctx", "who"), set("role.0.scope", "arc")]);
    s.extend([click("g.addRole"), set("role.1.id", "story:fixed"), set("role.1.type", "story:person"), set("role.1.mode", "fixed"), set("role.1.entity", "person:x")]);
    s.extend([
        click("g.addRole"),
        set("role.2.id", "story:many"),
        set("role.2.min", "1"),
        set("role.2.max", "2"),
        set("role.2.distinct", "story:who"),
        set("role.2.fact", "story:saw_it"),
        set("role.2.avail", ""),
        set("role.2.replace", ""),
        set("role.2.hold", "story:paint"),
        set("role.2.why", "busy"),
    ]);
    // Beat a: every selection, repetition, timing and invalidation control.
    s.extend(new_beat("story:a", "narrative"));
    s.extend([
        set("b.arc", "side"),
        set("b.role.story:many", "1"),
        set("b.policy", "hybrid"),
        set("b.late", "establish_assertion"),
        set("b.late.prop", "story:late_prop"),
        set("b.late.persp", "story:narr"),
        set("b.pri", "5"),
        set("b.cost", "1"),
        set("b.excl", "story:k"),
        set("b.vis", "story:sealed"),
        set("b.rep", "1"),
        set("b.rep.scope", "binding"),
        set("b.rep.roles", "story:many"),
        set("b.rep.max", "2"),
        set("b.rep.cool", "1"),
        set("b.rep.onselect", ""),
        set("b.timeout", "3"),
        set("b.timeout.after", "story:adjourned"),
        set("b.timeout.outcome", "done"),
        click("b.inval.add"),
        set("b.inval.states.suspended", ""),
        set("o.0.order", "2"),
        click("o.0.when.add"),
    ]);
    s.extend(cond("o.0.when", "lit", &[("value", "true")]));
    s.extend(effect("o.0.fx", 0, "set_gate", &[("gate", "story:g")]));
    // Beats b and c: a request each, retried and resolved on failure.
    s.extend(new_beat("story:b", "world_action"));
    s.extend(effect("b.start", 0, "request_world_action", &[("action", "core:emit"), ("parameters", r#"{"event_type":"story:begin"}"#)]));
    s.extend([set("b.fail", "retry"), set("b.fail.attempts", "2"), set("b.role.story:who", "1"), set("b.susp", "cancel"), set("b.policy", "scripted"), set("b.alt", "done"), click("o.0.when.add")]);
    s.extend(cond("o.0.when", "request_result_is", &[("value", "completed")]));
    s.extend(new_beat("story:c", "host_task"));
    s.extend(effect("b.start", 0, "request_host_task", &[("task", "story:hearing")]));
    s.extend([set("b.fail", "resolve"), set("b.fail.outcome", "done"), click("o.0.when.add")]);
    s.extend(cond("o.0.when", "request_result_is", &[("value", "completed")]));
    s.extend(new_beat("story:d", "host_task"));
    s.extend(effect("b.start", 0, "request_host_task", &[("task", "story:hearing")]));
    s.extend([set("b.role.story:who", "1"), set("b.fail", "substitute"), set("b.fail.role", "story:who"), set("b.fail.subs", "2")]);
    // The inherited role, now that its beat is there.
    s.extend([pick("graph", "story:all"), click("g.addRole"), set("role.3.id", "story:heir"), set("role.3.mode", "inherited"), set("role.3.from_node", "story:a"), set("role.3.from_role", "story:many"), set("role.3.max", "2")]);
    // Connections: one that resolves the obligation, one that escalates.
    s.extend([pick("beat", "story:a"), click("b.addEdge"), set("e.target", "story:b"), set("e.kind", "resolves"), set("e.token", "story:debt"), set("e.status", "waived")]);
    s.extend([pick("beat", "story:b"), click("b.addEdge"), set("e.target", "story:c"), set("e.kind", "escalates"), set("e.urg", "5")]);
    // One that says which time it means: by the holders of a role, and one by number.
    s.extend([pick("beat", "story:a"), click("b.addEdge"), set("e.target", "story:d"), set("e.kind", "enables"), set("e.scope", "graph"), set("e.which", "occurrence"), set("e.which.nth", "2")]);
    s.extend([pick("beat", "story:b"), click("b.addEdge"), set("e.target", "story:d"), set("e.kind", "enables"), set("e.which", "same_binding_key"), set("e.which.roles", "story:who")]);
    // The obligation, with every control.
    s.extend([
        pick("graph", "story:all"),
        click("g.addObligation"),
        set("id", "story:debt"),
        set("ob.open", "story:a"),
        set("ob.disp", "done, lapsed"),
        set("ob.due", "9"),
        set("ob.req", "no"),
        set("ob.pri", "4"),
        click("ob.addEsc"),
        set("esc.0.id", "story:press"),
        set("esc.0.after", "2"),
        set("esc.0.urg", "3"),
        set("esc.0.target", "story:c"),
        set("esc.0.gate", "story:rage"),
        set("ob.dd", "lapsed"),
        set("ob.dd.status", "broken"),
        set("ob.state.lapsed", "broken"),
        click("ob.addRc"),
        set("rc.0.disp", "lapsed"),
        set("rc.0.status", "broken"),
    ]);
    s.extend([pick("graph", "story:all"), click("g.addConstraint"), set("con.0.target", "story:c"), set("con.0.penalty", "2"), set("con.0.code", "story:WAIT"), set("con.0.severity", "soft"), set("con.0.until", "30")]);
    s.extend([click("g.addConstraint"), set("con.1.scope", "arc"), set("con.1.arc", "side"), set("con.1.phase", "outcome")]);
    s.extend([click("g.addGroup"), click("og.0.addMember"), set("og.0.m.0.node", "story:a"), set("og.0.m.0.outcome", "done"), set("og.0.scope", "arc"), set("og.0.due", "20"), set("og.0.fallback", "set_gate"), set("og.0.fallback.gate", "story:late")]);
    drive(&mut studio, s);

    let (_, raw) = exported_pack(&mut studio);
    let graph = raw.get("graphs").and_then(|g| g.get("story:all")).expect("the progression in the pack").clone();
    let mut page = pack_forms(&graph);
    // The graph's identifier is the pack's key for it, not a field of its document.
    page.get_mut("graph").unwrap().insert("id".into());
    let omen_graph: Vec<&String> = omen["graph"].iter().collect();
    assert!(omen_graph.contains(&&"version".to_string()) && omen["obligation"].contains("priority"), "OMEN's loader as read: {omen:?}");
    for (form, keys) in &omen {
        let mut read = keys.clone();
        if *form == "graph" {
            read.insert("id".into());
        }
        assert_eq!(page.get(form), Some(&read), "the {form} form against what OMEN's loader reads");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T1, T2 for what OMEN 17 asks of each obligation ("permitted dispositions, resolution conditions"; "Map each
/// authored disposition to a terminal state"). Made in the page, saved, exported and run on OMEN alone: a debt opened by
/// the first beat is closed by the world reaching tick 3, with no beat happening, and counts as what its way of closing
/// was said to count as. A beat that the condition names is renamed and the condition follows; a way taken off the list
/// takes what it counted as with it; and a condition that names no beat of the progression is an error at the condition.
#[test]
fn an_obligation_made_in_the_page_closes_by_its_own_condition_and_counts_as_what_was_said() {
    let (dir, mut studio) = names_studio("self-closing");
    let mut s = new_graph("story:debts");
    s.push(click("g.done.add"));
    s.extend(cond("g.done", "tick_at_least", &[("tick", "50")]));
    s.extend(new_beat("story:borrow", "narrative"));
    s.extend([pick("graph", "story:debts"), click("g.addObligation"), set("id", "story:debt"), set("ob.open", "story:borrow"), set("ob.disp", "paid, forgotten")]);
    s.extend([set("ob.state.paid", "fulfilled"), set("ob.state.forgotten", "waived"), click("ob.addRc"), set("rc.0.disp", "forgotten")]);
    // "All of" comes with one condition to fill in.
    s.extend(cond("rc.0.when", "all", &[]));
    s.extend(cond("rc.0.when.0", "outcome_is", &[("node", "story:borrow"), ("outcome", "done")]));
    s.push(click("rc.0.when.add"));
    s.extend(cond("rc.0.when.1", "tick_at_least", &[("tick", "3")]));
    s.extend([pick("beat", "story:borrow"), set("id", "story:loan")]);
    drive(&mut studio, s);

    let debt = |dir: &std::path::Path| part(graph_of(&Project::load(dir).unwrap().doc, "story:debts"), "obligations", "story:debt").clone();
    let made = debt(&dir);
    assert_eq!(made.get("disposition_states"), Some(&v(r#"{"paid": "fulfilled", "forgotten": "waived"}"#)));
    let closes = &list(&made, "resolution_conditions")[0];
    assert_eq!((text(closes, "disposition"), text(closes, "status")), ("forgotten", "waived"), "the way's own status comes with it");
    assert_eq!(text(&list(closes.get("when").unwrap(), "args")[0], "node"), "story:loan", "the condition follows the beat's new name");

    let (pack, _) = exported_pack(&mut studio);
    let mut world = ReferenceNarrativeWorld::new("world:debts");
    let mut dom = domain(pack, &world);
    let iid = dom.instantiate_graph("story:debts", BTreeMap::new(), "cmd:start").unwrap();
    let mut closed = Vec::new();
    for _ in 1..=4 {
        world.advance_tick(1);
        dom.process_epoch(&world, 64).unwrap();
        closed.push(dom.instances[&iid].obligations.values().map(|o| (o.status.as_str().to_string(), o.disposition.clone())).collect::<Vec<_>>());
    }
    let (open, forgotten) = (vec![("open".to_string(), None)], vec![("waived".to_string(), Some("forgotten".to_string()))]);
    assert_eq!(closed, vec![open.clone(), open, forgotten.clone(), forgotten]);

    // A way taken off the list takes what it counted as with it, and the condition that used it is reported.
    drive(&mut studio, vec![view(NARRATIVE), pick("graph", "story:debts"), pick("oblig", "story:debt"), set("ob.disp", "paid")]);
    assert_eq!(debt(&dir).get("disposition_states"), Some(&v(r#"{"paid": "fulfilled"}"#)));
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert!(diagnostics(&state).iter().any(|(s, _, m)| s == "error" && m.contains("forgotten")), "{:?}", diagnostics(&state));

    // A condition that names a beat the progression does not have is an error at the condition.
    let mut doc = Project::load(&dir).unwrap().doc;
    doc = json::parse(&json::encode(&doc).replace("\"disposition\":\"forgotten\"", "\"disposition\":\"paid\"").replace("\"status\":\"waived\"", "\"status\":\"fulfilled\"").replace("\"node\":\"story:loan\"", "\"node\":\"story:nobody\"")).unwrap();
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    let (_, state) = studio.handle("GET", "/api/state", "");
    let at = "graphs/story:debts/obligations/story:debt/resolution_conditions/0/when";
    assert!(diagnostics(&state).iter().any(|(_, p, m)| p.starts_with(at) && m.contains("story:nobody")), "{:?}", diagnostics(&state));
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T2 for the fields of OMEN 10, 13 and 14 the progression, beat, connection and constraint forms write: said in
/// the page, saved, exported, and what happens on OMEN alone is what was said. A scripted beat whose conditions never
/// hold ends with its other outcome; an arc's constraint holds its beat back until the tick it ends at; a connection
/// that means the second time a beat happens waits for the second; and a constraint on the end of the progression keeps
/// it running until it is over. What OMEN reads and does nothing with is a warning at the field, and an arc that is
/// taken off the list takes its policy with it.
#[test]
fn scripted_beats_arc_constraints_and_which_time_a_connection_means_run_on_omen_as_they_were_said() {
    let (dir, mut studio) = names_studio("scopes");
    let mut s = new_graph("story:trial");
    s.extend([set("g.arcs", "main, side"), set("g.arcpol.side", "scripted")]);
    s.extend(new_beat("story:knock", "narrative"));
    s.extend([set("b.rep", "1"), set("b.rep.max", "3"), set("b.rep.cool", "1")]);
    s.extend(new_beat("story:answer", "narrative"));
    s.extend(new_beat("story:plea", "narrative"));
    s.extend([set("b.arc", "side"), click("o.addOutcome"), set("o.1.id", "refused"), set("b.alt", "refused")]);
    s.extend(cond("b.when", "gate_active", &[("gate_id", "story:mercy")]));
    s.extend([pick("beat", "story:knock"), click("b.addEdge"), set("e.target", "story:answer"), set("e.kind", "requires"), set("e.which", "occurrence"), set("e.which.nth", "2")]);
    s.extend([pick("graph", "story:trial"), click("g.done.add")]);
    s.extend(cond("g.done", "outcome_is", &[("node", "story:answer"), ("outcome", "done")]));
    s.extend([click("g.addConstraint"), set("con.0.scope", "arc"), set("con.0.arc", "side"), set("con.0.until", "4")]);
    s.extend([click("g.addConstraint"), set("con.1.phase", "completion"), set("con.1.until", "6")]);
    drive(&mut studio, s);
    let saved = Project::load(&dir).unwrap().doc;
    let g = graph_of(&saved, "story:trial");
    assert_eq!(part(g, "nodes", "story:plea").get("alternate_disposition"), Some(&v(r#"{"outcome": "refused"}"#)));

    let (pack, _) = exported_pack(&mut studio);
    let mut world = ReferenceNarrativeWorld::new("world:trial");
    let mut dom = domain(pack, &world);
    let iid = dom.instantiate_graph("story:trial", BTreeMap::new(), "cmd:start").unwrap();
    let (mut ended, mut done_at) = (BTreeMap::new(), None);
    for tick in 1..=8i64 {
        world.advance_tick(1);
        dom.process_epoch(&world, 64).unwrap();
        for o in dom.instances[&iid].occurrences.values().filter(|o| o.outcome_id.is_some()) {
            ended.entry(o.occurrence_id.clone()).or_insert((tick, o.node_id.clone(), o.outcome_id.clone().unwrap()));
        }
        if done_at.is_none() && dom.instances[&iid].status.is_terminal() {
            done_at = Some(tick);
        }
    }
    let of = |node: &str| ended.values().filter(|(_, n, _)| n == node).map(|(t, _, o)| (*t, o.clone())).collect::<Vec<_>>();
    assert_eq!(of("story:plea"), [(4, "refused".to_string())], "held back until tick 4, then it ends the other way");
    let (knocks, answer) = (of("story:knock"), of("story:answer"));
    assert!(knocks.len() >= 2 && answer.len() == 1 && answer[0].0 >= knocks.iter().map(|k| k.0).nth(1).unwrap(), "the answer waits for the second knock: {ended:?}");
    assert_eq!(done_at, Some(6), "the end waits for the constraint on it: {ended:?}");

    // An arc taken off the list takes its policy with it; and what OMEN does nothing with is said at the field.
    drive(&mut studio, vec![view(NARRATIVE), pick("beat", "story:plea"), set("b.arc", "main"), pick("graph", "story:trial"), set("con.0.scope", "instance"), set("g.arcs", "main")]);
    let mut doc = Project::load(&dir).unwrap().doc;
    assert_eq!(graph_of(&doc, "story:trial").get("arc_policies"), None);
    doc = json::parse(&json::encode(&doc).replace(r#""alternate_disposition":{"outcome":"refused"}"#, r#""alternate_disposition":{"set_gate":"story:g"}"#)).unwrap();
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert!(diagnostics(&state).iter().any(|(s, p, _)| s == "warning" && p == "graphs/story:trial/nodes/story:plea/alternate_disposition"), "{:?}", diagnostics(&state));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The dues: who is paid first, and the obligation adjustment each payment had when that choice was made.
fn first_payment(pack: ContentPack) -> (String, i64, i64) {
    let mut world = ReferenceNarrativeWorld::new("world:dues");
    let mut dom = domain(pack, &world);
    let iid = dom.instantiate_graph("story:dues", BTreeMap::new(), "cmd:start").unwrap();
    for _ in 0..4 {
        world.advance_tick(1);
        dom.process_epoch(&world, 64).unwrap();
    }
    let mut paid: Vec<(u64, String, String)> = dom.instances[&iid]
        .occurrences
        .values()
        .filter(|o| o.node_id.starts_with("story:pay_"))
        .map(|o| (o.occurrence_id.rsplit(':').next().unwrap().parse().unwrap(), o.node_id.clone(), o.occurrence_id.clone()))
        .collect();
    paid.sort();
    let (_, node, occ) = paid.first().cloned().expect("a payment is chosen");
    let trace = dom.explain_selection(&occ).expect("the choice is explained");
    let adjustment = |n: &str| trace.ranking.iter().find(|c| c.node_id == n).map(|c| c.terms.obligation_adjustment).unwrap_or_else(|| panic!("{n} was not ranked with {node}: {trace:?}"));
    let (rent, tithe) = (adjustment("story:pay_rent"), adjustment("story:pay_tithe"));
    (node, rent, tithe)
}

/// SC-01.T1, T2 for an obligation's priority (OMEN 17: "Each obligation shall contain ... priority"; 15.1: the
/// score's obligation_adjustment; omen_addendum_01.md section 3). Opening the dues opens two obligations, rent and
/// tithe; a payment of each is possible at once, both want the one purse (an exclusion key) and have the same base
/// priority, and each closes its own obligation. Made in the page, saved, exported and run on OMEN alone: with no
/// priority the tie goes to rent; a tithe of priority 30 set in the page is paid first, with an obligation adjustment of
/// 30 against 0; a rent of 50 then outranks it again; cleared in the page, the key is gone from the document.
#[test]
fn an_obligations_priority_made_in_the_page_changes_which_beat_omen_chooses() {
    let (dir, mut studio) = names_studio("dues");
    let mut s = new_graph("story:dues");
    // The dues stay open past the run: OMEN's default would end them while no obligation is open yet.
    s.extend([click("g.done.add")]);
    s.extend(cond("g.done", "tick_at_least", &[("tick", "50")]));
    s.extend(new_beat("story:open", "narrative"));
    for pay in ["story:pay_rent", "story:pay_tithe"] {
        s.extend(new_beat(pay, "narrative"));
        s.extend([set("b.excl", "story:purse")]);
        s.extend(cond("b.when", "outcome_is", &[("node", "story:open"), ("outcome", "done")]));
    }
    for ob in ["story:rent", "story:tithe"] {
        s.extend([pick("graph", "story:dues"), click("g.addObligation"), set("id", ob), set("ob.open", "story:open"), set("ob.disp", "paid")]);
    }
    for (pay, ob) in [("story:pay_rent", "story:rent"), ("story:pay_tithe", "story:tithe")] {
        s.push(pick("beat", pay));
        s.extend(effect("o.0.fx", 0, "dispose_obligation", &[("obligation", ob), ("disposition", "paid"), ("status", "fulfilled")]));
    }
    drive(&mut studio, s);
    let (pack, _) = exported_pack(&mut studio);
    assert_eq!(first_payment(pack), ("story:pay_rent".to_string(), 0, 0), "no priority: the tie goes to the first");

    // The tithe weighs more: set in the page, saved, exported, and OMEN pays it first.
    drive(&mut studio, vec![view(NARRATIVE), pick("graph", "story:dues"), pick("oblig", "story:tithe"), set("ob.pri", "30")]);
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(part(graph_of(&saved, "story:dues"), "obligations", "story:tithe").get("priority"), Some(&30.into()));
    let (pack, raw) = exported_pack(&mut studio);
    let exported = raw.get("graphs").and_then(|g| g.get("story:dues")).unwrap();
    assert_eq!(part(exported, "obligations", "story:tithe").get("priority"), Some(&30.into()), "the pack holds the priority");
    assert_eq!(pack.graphs["story:dues"].obligation_priorities.get("story:tithe"), Some(&30), "OMEN reads it");
    assert_eq!(first_payment(pack), ("story:pay_tithe".to_string(), 0, 30));

    // The rent weighs more still.
    drive(&mut studio, vec![view(NARRATIVE), pick("graph", "story:dues"), pick("oblig", "story:rent"), set("ob.pri", "50")]);
    let (pack, _) = exported_pack(&mut studio);
    assert_eq!(first_payment(pack), ("story:pay_rent".to_string(), 50, 30));

    // Cleared in the page: no key, OMEN's default of 0.
    drive(&mut studio, vec![view(NARRATIVE), pick("graph", "story:dues"), pick("oblig", "story:rent"), set("ob.pri", "")]);
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(part(graph_of(&saved, "story:dues"), "obligations", "story:rent").get("priority"), None);
    let (pack, _) = exported_pack(&mut studio);
    assert_eq!(first_payment(pack), ("story:pay_tithe".to_string(), 0, 30));
    let _ = std::fs::remove_dir_all(&dir);
}
