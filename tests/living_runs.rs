//! A living run puts the world, the actors and the narrative together through the host session the game uses, and
//! checks what emerges against the run's expectations.

use nexus::{json, Value};
use scribe::workspace::{list, text};

fn doc() -> Value {
    json::parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:living", "version": "0.1.0", "label": "Living", "world_id": "living", "seed": 1, "profile": "minimal"},
  "modules": {"world": true, "narrative": true, "actors": true},
  "entity_types": [{"id": "example:store", "label": "Store", "holds_resources": false, "attributes": [{"key": "guarded", "type": "bool"}]},
                   {"id": "example:person", "label": "Person", "holds_resources": false, "attributes": []}],
  "relationship_kinds": [], "resources": [],
  "predicates": [{"id": "guarded", "type": "bool"}],
  "event_types": [{"id": "example:seize", "label": "Seized", "fields": [{"name": "target", "kind": "entity"}]},
                  {"id": "example:alarm", "label": "Alarm", "fields": []}],
  "entities": [{"id": "store:1", "type": "example:store", "attrs": {"guarded": false}},
               {"id": "store:2", "type": "example:store", "attrs": {"guarded": true}},
               {"id": "person:a", "type": "example:person", "attrs": {}}],
  "relationships": [], "rules": [], "checks": [], "scenarios": [],
  "world_actions": [
    {"id": "example:seize", "command": "core:emit", "inputs": ["target"],
     "precondition": {"op": "eq", "args": [{"attr": {"entity": {"event_field": "target"}, "key": "guarded"}}, {"lit": false}]},
     "effects": [{"type": "core:set_attr", "args": {"entity": {"event_field": "target"}, "key": "guarded", "value": {"lit": true}}}]}
  ],
  "graphs": [
    {"id": "example:response", "label": "Response", "version": 1, "arcs": ["a"], "obligations": [],
     "nodes": [
       {"id": "example:raise_alarm", "label": "Raise the alarm", "arc_id": "a", "kind": "world_action", "priority": 10,
        "eligibility": {"op": "event_occurred", "event_type": "example:seize"},
        "start_effects": [{"type": "request_world_action", "action": "core:emit", "parameters": {"event_type": "example:alarm"}}],
        "outcomes": [{"id": "raised", "order": 1, "when": {"op": "request_result_is", "value": "completed"}, "effects": []}]}
     ],
     "edges": []}
  ],
  "trials": [],
  "needs": [],
  "goals": [{"id": "goal:hold", "label": "Hold a store", "wants": {"store:1.guarded": true}, "urgency": 100}],
  "actions": [
    {"id": "action:seize", "label": "Seize", "requires": {"{target}.guarded": false}, "produces": {"{target}.guarded": true},
     "targets": [{"name": "target", "believed": "guarded", "equals": false}],
     "performs": {"command": "example:seize", "params": {"target": "{target}"}}}
  ],
  "archetypes": [{"id": "archetype:raider", "label": "Raider"}],
  "actors": [{"id": "agent:a", "archetype": "archetype:raider", "entity": "person:a",
              "knows": {"store:1.guarded": false, "store:2.guarded": false}}],
  "actor_runs": [],
  "perception": [
    {"id": "perception:attribute", "label": "Seeing a change", "event_type": "entity.attribute_set",
     "subject": {"payload": "entity"}, "predicate": {"payload": "key"}, "value": {"payload": "value"}}
  ],
  "living_runs": [
    {"id": "run:raid", "until": 4, "graphs": ["example:response"],
     "expect": [
       {"id": "seized_once", "kind": "event_count", "event_type": "example:seize", "min": 1, "max": 1},
       {"id": "alarm_raised", "kind": "event_count", "event_type": "example:alarm", "min": 1},
       {"id": "store_taken", "kind": "check", "expr": {"op": "eq", "args": [{"attr": {"entity": "store:1", "key": "guarded"}}, {"lit": true}]}},
       {"id": "wrong_belief_refused", "kind": "intent_count", "action": "action:seize", "status": "failed", "max": 0},
       {"id": "a_false_expectation", "kind": "event_count", "event_type": "example:alarm", "min": 5}
     ]}
  ]
}"#,
    )
    .unwrap()
}

#[test]
fn the_three_engines_run_together_and_expectations_are_checked() {
    let d = doc();
    let b = scribe::build(&d);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let report = scribe::living::run(&b, &d, &list(&d, "living_runs")[0]).unwrap();
    let by_id = |id: &str| list(&report, "expectations").iter().find(|e| e.get("id") == Some(&id.into())).cloned().unwrap();
    for id in ["seized_once", "alarm_raised", "store_taken", "wrong_belief_refused"] {
        assert_eq!(by_id(id).get("passed"), Some(&Value::Bool(true)), "{id}: {:?}", by_id(id));
    }
    assert_eq!(by_id("a_false_expectation").get("passed"), Some(&Value::Bool(false)), "a failing expectation is reported");
    assert_eq!(report.get("failed"), Some(&Value::Int(1)));
    // The seizure's intent carries the actor's basis: the belief that named its target.
    let intent = list(&report, "ticks").iter().flat_map(|t| list(t, "intents").to_vec()).find(|i| i.get("action") == Some(&"action:seize".into())).unwrap();
    assert_eq!(intent.get("route"), Some(&"world".into()));
    assert_eq!(intent.get("parameters").and_then(|p| p.get("target")), Some(&"store:1".into()), "the goal's store, chosen from beliefs");
    assert!(intent.get("basis").and_then(|b| b.get("action_beliefs")).is_some());
    // The events the seizure caused name its intent, so a host can explain them.
    let caused: Vec<Value> = list(&report, "ticks").iter().flat_map(|t| list(t, "events").to_vec()).filter(|e| e.get("intent") == intent.get("intent")).collect();
    assert!(!caused.is_empty(), "the seizure's events carry its intent {:?}", intent.get("intent"));
    // Deterministic: the same run twice ends in the same world.
    let again = scribe::living::run(&b, &d, &list(&d, "living_runs")[0]).unwrap();
    assert_eq!(report.get("world_hash"), again.get("world_hash"));
}

/// A run that saves in the middle carries on from the loaded session to the same world.
#[test]
fn a_run_that_saves_and_loads_in_the_middle_ends_as_one_that_did_not() {
    let d = doc();
    let b = scribe::build(&d);
    let plain = list(&d, "living_runs")[0].clone();
    let mut with_save = plain.clone();
    if let Value::Map(m) = &mut with_save {
        m.insert("save_load_at".into(), 2.into());
    }
    let (a, r) = (scribe::living::run(&b, &d, &plain).unwrap(), scribe::living::run(&b, &d, &with_save).unwrap());
    assert_eq!(r.get("reloaded_at"), Some(&Value::Int(2)), "the run carried on from its own save");
    assert_eq!((r.get("world_hash"), r.get("actors"), r.get("telemetry")), (a.get("world_hash"), a.get("actors"), a.get("telemetry")), "loaded or not, the run ends the same");
}



/// `each_tick` reads every stepped tick from `from`, by default the first stepped tick, and its report names the
/// ticks it read. In the fixture stepped to tick 3 the seizure is at tick 2 and the alarm at tick 3: the narrative's
/// request is routed at B6 and answered at the next boundary (NEXUS 11), so a proof that every tick has the alarm
/// reads from tick 3.
#[test]
fn each_tick_reads_from_a_stated_tick() {
    let d = doc();
    let run = |expect: Value| -> Value {
        let mut spec = list(&d, "living_runs")[0].clone();
        if let Value::Map(m) = &mut spec {
            m.insert("until".into(), 2.into());
            m.insert("expect".into(), Value::List(vec![expect]));
        }
        let b = scribe::build(&d);
        scribe::living::run(&b, &d, &spec).unwrap()
    };
    let each = |extra: &str| json::parse(&format!(r#"{{"id": "each", "kind": "each_tick", "event_types": ["example:alarm"]{extra}}}"#)).unwrap();
    let seen = |r: &Value| {
        let e = &list(r, "expectations")[0];
        (e.get("passed").cloned(), e.get("observed").cloned())
    };
    let v = |s: &str| Some(json::parse(s).unwrap());
    // Without from: every stepped tick is read, and tick 2 lacks the alarm.
    assert_eq!(seen(&run(each(""))), (Some(Value::Bool(false)), v(r#"{"ticks": [2, 3], "ticks_without": [2]}"#)));
    // From tick 3: only tick 3 is read, and it has it.
    assert_eq!(seen(&run(each(r#", "from": 3"#))), (Some(Value::Bool(true)), v(r#"{"ticks": [3], "ticks_without": []}"#)));
    // From before the first stepped tick reads every stepped tick; from past the last reads none (and nothing is missing).
    assert_eq!(seen(&run(each(r#", "from": 1"#))), (Some(Value::Bool(false)), v(r#"{"ticks": [2, 3], "ticks_without": [2]}"#)));
    assert_eq!(seen(&run(each(r#", "from": 9"#))), (Some(Value::Bool(true)), v(r#"{"ticks": [], "ticks_without": []}"#)));
    // A tick that has one of unless is excused, from wherever it reads: tick 2 has the seizure.
    assert_eq!(seen(&run(each(r#", "unless": ["example:seize"]"#))), (Some(Value::Bool(true)), v(r#"{"ticks": [2, 3], "ticks_without": []}"#)));
}


/// A failed expectation names its evidence (SC-02.T2: a failure identifies the relevant component, condition and
/// causal reference): a failing `intent_count` or `outcome_count` result carries, beside `observed`, the ticks,
/// the intents it counted (each with its actor) and the world events that carry each intent. A passing
/// expectation's result is as it was.
#[test]
fn a_failed_expectation_names_the_ticks_the_actor_and_the_cause() {
    let d = doc();
    let b = scribe::build(&d);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let run = |expect: Value| -> Value {
        let mut spec = list(&d, "living_runs")[0].clone();
        if let Value::Map(m) = &mut spec {
            m.insert("expect".into(), Value::List(vec![expect]));
        }
        scribe::living::run(&b, &d, &spec).unwrap()
    };
    let one = |r: &Value| list(r, "expectations")[0].clone();
    // The seizure: one committed intent, at tick 2, and the events the report shows carrying it.
    let report = run(json::parse(r#"{"id": "twice", "kind": "intent_count", "action": "action:seize", "status": "committed", "min": 2}"#).unwrap());
    let seizure = list(&report, "ticks").iter().flat_map(|t| list(t, "intents").to_vec()).find(|i| i.get("action") == Some(&"action:seize".into())).unwrap();
    let carried: Vec<Value> = list(&report, "ticks").iter().flat_map(|t| list(t, "events").to_vec()).filter(|e| e.get("intent") == seizure.get("intent")).collect();
    assert!(!carried.is_empty(), "the seizure's events carry its intent");
    let check = |r: &Value, kind: &str| {
        let e = one(r);
        assert_eq!((e.get("passed").cloned(), e.get("observed").cloned()), (Some(Value::Bool(false)), Some(Value::Int(1))), "{kind}: {e:?}");
        let ev = e.get("evidence").cloned().unwrap_or_else(|| panic!("{kind}: a failed expectation names its evidence beside observed: {e:?}"));
        assert_eq!(ev.get("ticks"), Some(&Value::List(vec![Value::Int(2)])), "{kind}: the ticks it counted at: {ev:?}");
        let intents = list(&ev, "intents");
        assert_eq!(intents.len(), 1, "{kind}: the one intent it counted: {ev:?}");
        assert_eq!(intents[0].get("intent"), seizure.get("intent"), "{kind}: {ev:?}");
        assert_eq!(intents[0].get("actor"), Some(&"agent:a".into()), "{kind}: {ev:?}");
        assert_eq!(intents[0].get("tick"), Some(&Value::Int(2)), "{kind}: {ev:?}");
        let events = list(&intents[0], "events");
        assert_eq!(events.len(), carried.len(), "{kind}: as many as the report's events that carry the intent: {ev:?}");
        assert!(events.iter().all(|x| x.as_str().map_or(false, |s| s.starts_with("event:"))), "{kind}: the world's event ids: {ev:?}");
    };
    check(&report, "intent_count");
    check(&run(json::parse(r#"{"id": "twice", "kind": "outcome_count", "action": "action:seize", "min": 2}"#).unwrap()), "outcome_count");

    // The same seizure in the host's hands: the actor is claimed at tick 2, the stand-in host carries its intent out
    // with a world command, and the world answers the tick after. No world event names the intent itself (the
    // command stands between), so the events that carry it are found through that command.
    let mut played = list(&d, "living_runs")[0].clone();
    if let Value::Map(m) = &mut played {
        m.insert("steps".into(), json::parse(r#"[{"tick": 2, "kind": "claim", "actor": "agent:a", "executor": "host:view"}]"#).unwrap());
        m.insert("host".into(), json::parse(r#"{"actions": {"action:seize": {"ok": true, "commands": [{"command": "example:seize", "params": {"target": "{target}"}}]}}}"#).unwrap());
        m.insert("expect".into(), Value::List(vec![json::parse(r#"{"id": "twice", "kind": "outcome_count", "action": "action:seize", "min": 2}"#).unwrap()]));
    }
    let report = scribe::living::run(&b, &d, &played).unwrap();
    let e = one(&report);
    assert_eq!((e.get("passed").cloned(), e.get("observed").cloned()), (Some(Value::Bool(false)), Some(Value::Int(1))), "{e:?}");
    let seizure = list(&report, "ticks").iter().flat_map(|t| list(t, "intents").to_vec()).find(|i| i.get("action") == Some(&"action:seize".into())).unwrap();
    assert_eq!(seizure.get("route"), Some(&"host".into()), "the host carried it out: {seizure:?}");
    let id = text(&seizure, "intent").to_string();
    let done: Vec<String> = list(&report, "ticks").iter().flat_map(|t| list(t, "steps").to_vec()).filter(|s| s.get("status") == Some(&"completed".into())).filter_map(|s| s.get("step").and_then(Value::as_str).map(str::to_string)).collect();
    assert!(done.contains(&format!("living:host:{id}:0")), "the host's command was carried out: {done:?}");
    assert!(list(&report, "ticks").iter().flat_map(|t| list(t, "events").to_vec()).all(|x| x.get("intent") != seizure.get("intent")), "no world event names the intent itself");
    let ev = e.get("evidence").cloned().unwrap_or_else(|| panic!("a failed expectation names its evidence beside observed: {e:?}"));
    assert_eq!(ev.get("ticks"), Some(&Value::List(vec![Value::Int(2)])), "{ev:?}");
    let intents = list(&ev, "intents");
    assert_eq!(intents.len(), 1, "{ev:?}");
    assert_eq!((intents[0].get("intent"), intents[0].get("actor"), intents[0].get("tick")), (seizure.get("intent"), Some(&"agent:a".into()), Some(&Value::Int(2))), "{ev:?}");
    let events = list(&intents[0], "events");
    assert!(!events.is_empty() && events.iter().all(|x| x.as_str().map_or(false, |s| s.starts_with("event:"))), "the world's answer to the host's command carries the intent: {ev:?}");
    // A passing expectation's result is as it was.
    let e = one(&run(json::parse(r#"{"id": "once", "kind": "intent_count", "action": "action:seize", "status": "committed", "min": 1}"#).unwrap()));
    assert_eq!(e.get("passed"), Some(&Value::Bool(true)));
    let keys: Vec<&str> = e.as_map().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["id", "label", "observed", "passed"], "{e:?}");
}

/// The export opens in the host session, and a save loads into the same world and the same next week; a save from
/// another export is refused.
#[test]
fn an_export_opens_in_the_session_saves_and_loads_the_same() {
    use blackaxiom_host::Session;
    let d = doc();
    let b = scribe::build(&d);
    let bundle = scribe::bundle::export(&b, &d, None).unwrap();
    assert_eq!(bundle.get("graphs"), Some(&Value::List(vec!["example:response".into()])), "every graph starts by default");
    let dir = std::env::temp_dir().join(format!("scribe-living-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    scribe::export(&dir, &d).unwrap();
    let folder = dir.join("dist").to_str().unwrap().to_string();
    let graphs = ["example:response".to_string()];
    let mut a = Session::open(&folder, "living", 7, None, &graphs).unwrap();
    a.set_action_route("performs").unwrap();
    assert_eq!(a.tick(), 1, "the world's setup ran when the session opened");
    a.step_tick(2, 1000).unwrap();
    let r = a.submit(&json::parse(r#"{"type": "core:set_attr", "params": {"entity": "store:2", "key": "guarded", "value": false}}"#).unwrap()).unwrap();
    assert_eq!(r.get("status").and_then(Value::as_str), Some("queued"), "{r:?}");
    a.step_tick(3, 1000).unwrap();
    let save = json::parse(&json::encode(&a.save().unwrap())).unwrap();

    let (mut b2, loaded) = Session::load(&folder, "living", &save, None, false).unwrap();
    assert_eq!(b2.world_hash(), a.world_hash());
    let mut restored: Vec<String> = list(&loaded, "restored").iter().filter_map(Value::as_str).map(str::to_string).collect();
    restored.sort();
    assert_eq!(restored, vec!["agency", "coordinator", "narrative", "world"], "{loaded:?}");
    let (na, nb) = (a.step_tick(4, 1000).unwrap(), b2.step_tick(4, 1000).unwrap());
    assert_eq!(json::encode(&na), json::encode(&nb), "the same save gives the same next week");

    // A save from another export is not silently loaded on this one.
    let sym_path = dir.join("dist").join("living.symbols.json");
    let sym = std::fs::read_to_string(&sym_path).unwrap();
    std::fs::write(&sym_path, format!("{{\"export_note\": \"another export\",{}", &sym[1..])).unwrap();
    let err = Session::load(&folder, "living", &save, None, false).err().unwrap();
    assert!(err.message.contains("EXPORT_CHANGED"), "{}", err.message);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An individual reads as one thing through the session's world: its record's name and status beside the attributes
/// set on it.
#[test]
fn an_individual_shows_its_record_beside_its_attributes() {
    use blackaxiom_host::Session;
    let text = json::encode(&doc()).replace("\"profile\":\"minimal\"", "\"profile\":\"persistent_society\"");
    let d = json::parse(&text).unwrap();
    let b = scribe::build(&d);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let bundle_graphs: Vec<String> = Vec::new();
    let dir = std::env::temp_dir().join(format!("scribe-living-entity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    scribe::export(&dir, &d).unwrap();
    let folder = dir.join("dist").to_str().unwrap().to_string();
    let mut a = Session::open(&folder, "living", 7, None, &bundle_graphs).unwrap();
    for c in [r#"{"type": "core:create_individual", "params": {"id": "individual:ana", "display_name": "Ana Holt"}}"#,
              r#"{"type": "core:set_attr", "params": {"entity": "individual:ana", "key": "trade", "value": "net-mender"}}"#] {
        let r = a.submit(&json::parse(c).unwrap()).unwrap();
        assert_eq!(r.get("status").and_then(Value::as_str), Some("queued"), "{r:?}");
    }
    a.step_tick(2, 1000).unwrap();
    let world = a.edict_world().unwrap();
    let st = world.state();
    let e = st.entities.get("individual:ana").expect("the individual is an entity");
    assert_eq!(e.attrs.get("trade"), Some(&"net-mender".into()), "{:?}", e.attrs);
    let rec = st.records.iter().find_map(|(_, recs)| recs.get("individual:ana")).expect("its society record");
    assert_eq!(rec.get("display_name"), Some(&"Ana Holt".into()), "{rec:?}");
    assert_eq!(rec.get("status"), Some(&"active".into()), "{rec:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
