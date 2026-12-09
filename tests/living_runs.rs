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

/// The project of the integrated test: two actors (one whose seizure the world accepts, one whose seizure it
/// refuses), a world with attributes, balances and a fact, and a graph that opens an obligation, discloses and keeps
/// one occurrence waiting.
fn integrated_doc() -> Value {
    json::parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:integrated", "version": "0.1.0", "label": "Integrated", "world_id": "integrated", "seed": 3, "profile": "persistent_society"},
  "modules": {"world": true, "narrative": true, "actors": true},
  "entity_types": [{"id": "example:store", "label": "Store", "holds_resources": true, "attributes": [{"key": "guarded", "type": "bool"}]},
                   {"id": "example:person", "label": "Person", "holds_resources": true, "attributes": []}],
  "relationship_kinds": [],
  "units": [{"id": "coin", "label": "Coin"}],
  "resources": [{"id": "example:coin", "label": "Coin", "unit": "coin"}],
  "predicates": [{"id": "guarded", "type": "bool"}],
  "event_types": [{"id": "example:seize", "label": "Seized", "fields": [{"name": "target", "kind": "entity"}]},
                  {"id": "example:alarm", "label": "Alarm", "fields": []},
                  {"id": "example:relief", "label": "Relief", "fields": []}],
  "entities": [{"id": "store:1", "type": "example:store", "attrs": {"guarded": false}, "balances": {"example:coin": 5}},
               {"id": "store:2", "type": "example:store", "attrs": {"guarded": true}, "balances": {"example:coin": 7}},
               {"id": "person:a", "type": "example:person", "attrs": {}, "balances": {}},
               {"id": "person:b", "type": "example:person", "attrs": {}, "balances": {}}],
  "relationships": [], "rules": [], "checks": [], "scenarios": [],
  "world_actions": [
    {"id": "example:seize", "command": "core:emit", "inputs": ["target"],
     "precondition": {"op": "eq", "args": [{"attr": {"entity": {"event_field": "target"}, "key": "guarded"}}, {"lit": false}]},
     "effects": [{"type": "core:set_attr", "args": {"entity": {"event_field": "target"}, "key": "guarded", "value": {"lit": true}}},
                 {"type": "core:transfer", "args": {"from": "account:store:1", "to": "account:person:a", "resource": "example:coin", "quantity": 2}}]}
  ],
  "graphs": [
    {"id": "example:response", "label": "Response", "version": 1, "arcs": ["a"],
     "obligations": [{"id": "example:answer_raid", "open_on": "example:raise_alarm", "permitted_dispositions": ["answered"], "deadline_ticks": 20, "closure_required": true}],
     "nodes": [
       {"id": "example:raise_alarm", "label": "Raise the alarm", "arc_id": "a", "kind": "world_action", "priority": 10,
        "eligibility": {"op": "event_occurred", "event_type": "example:seize"},
        "start_effects": [{"type": "request_world_action", "action": "core:emit", "parameters": {"event_type": "example:alarm"}}],
        "outcomes": [{"id": "raised", "order": 1, "when": {"op": "request_result_is", "value": "completed"}, "effects": []}]},
       {"id": "example:tell_town", "label": "Tell the town", "arc_id": "a", "kind": "disclose", "priority": 8,
        "eligibility": {"op": "event_occurred", "event_type": "example:alarm"},
        "start_effects": [{"type": "request_disclosure", "audience": "audience:town", "content": "example:raid_notice", "parameters": {}}],
        "outcomes": [{"id": "told", "order": 1, "when": {"op": "request_result_is", "value": "completed"},
                      "effects": [{"type": "dispose_obligation", "obligation": "example:answer_raid", "disposition": "answered", "status": "fulfilled"}]}]},
       {"id": "example:await_relief", "label": "Wait for relief", "arc_id": "a", "kind": "narrative", "priority": 6,
        "eligibility": {"op": "event_occurred", "event_type": "example:alarm"},
        "outcomes": [{"id": "relieved", "order": 1, "when": {"op": "event_occurred", "event_type": "example:relief"}, "effects": []}]}
     ],
     "edges": []}
  ],
  "trials": [],
  "needs": [],
  "goals": [{"id": "goal:hold", "label": "Hold a store", "wants": {"store:1.guarded": true}, "urgency": 100},
            {"id": "goal:hold_second", "label": "Hold the second store", "wants": {"store:2.guarded": true}, "urgency": 50}],
  "actions": [
    {"id": "action:seize", "label": "Seize", "requires": {"{target}.guarded": false}, "produces": {"{target}.guarded": true},
     "targets": [{"name": "target", "believed": "guarded", "equals": false}],
     "performs": {"command": "example:seize", "params": {"target": "{target}"}}}
  ],
  "archetypes": [{"id": "archetype:raider", "label": "Raider", "goals": ["goal:hold"], "actions": ["action:seize"]},
                 {"id": "archetype:rival", "label": "Rival", "goals": ["goal:hold_second"], "actions": ["action:seize"]}],
  "actors": [{"id": "agent:a", "archetype": "archetype:raider", "entity": "person:a", "knows": {"store:1.guarded": false}},
             {"id": "agent:b", "archetype": "archetype:rival", "entity": "person:b", "knows": {"store:2.guarded": false}}],
  "actor_runs": [],
  "perception": [
    {"id": "perception:attribute", "label": "Seeing a change", "event_type": "entity.attribute_set",
     "subject": {"payload": "entity"}, "predicate": {"payload": "key"}, "value": {"payload": "value"}}
  ],
  "living_runs": [
    {"id": "run:integrated", "until": 5, "graphs": ["example:response"],
     "steps": [{"tick": 2, "command": "core:assert_fact", "params": {"id": "fact:watch", "subject": "store:2", "predicate": "example:watched_by", "value": "person:a"}}],
     "expect": [
       {"id": "w_attr_ok", "kind": "attribute", "entity": "store:1", "key": "guarded", "equals": true},
       {"id": "w_attr_absent_ok", "kind": "attribute", "entity": "store:1", "key": "painted", "absent": true},
       {"id": "w_attr_no", "kind": "attribute", "entity": "store:1", "key": "guarded", "equals": false},
       {"id": "w_attr_missing_no", "kind": "attribute", "entity": "store:1", "key": "painted", "equals": 1},
       {"id": "w_bal_ok", "kind": "balance", "entity": "person:a", "resource": "example:coin", "equals": 2},
       {"id": "w_bal_range_ok", "kind": "balance", "entity": "store:1", "resource": "example:coin", "min": 3, "max": 3},
       {"id": "w_bal_no", "kind": "balance", "entity": "store:1", "resource": "example:coin", "equals": 5},
       {"id": "w_fact_ok", "kind": "fact", "subject": "store:2", "predicate": "example:watched_by", "equals": "person:a"},
       {"id": "w_fact_absent_ok", "kind": "fact", "subject": "store:1", "predicate": "example:watched_by", "absent": true},
       {"id": "w_fact_no", "kind": "fact", "subject": "store:2", "predicate": "example:watched_by", "equals": "person:b"},
       {"id": "w_fact_missing_no", "kind": "fact", "subject": "store:1", "predicate": "example:watched_by", "equals": "person:a"},

       {"id": "a_goal_ok", "kind": "goal", "actor": "agent:a", "equals": "goal:hold"},
       {"id": "a_goal_no", "kind": "goal", "actor": "agent:b", "equals": "goal:hold"},
       {"id": "a_plan_ok", "kind": "plan", "actor": "agent:b", "goal": "goal:hold_second", "steps": ["action:seize?target=store:2"]},
       {"id": "a_plan_no", "kind": "plan", "actor": "agent:a", "goal": "goal:hold", "steps": ["action:seize?target=store:1"]},
       {"id": "a_decision_ok", "kind": "decision_count", "decision": "goal.selected", "actor": "agent:a", "about": "goal:hold", "min": 1, "max": 1},
       {"id": "a_decision_reason_ok", "kind": "decision_count", "decision": "plan.rejected", "actor": "agent:b", "reason": "PROVEN_INFEASIBLE", "min": 1},
       {"id": "a_decision_no", "kind": "decision_count", "decision": "plan.rejected", "actor": "agent:a", "min": 1},
       {"id": "a_intent_goal_ok", "kind": "intent_count", "action": "action:seize", "goal": "goal:hold", "status": "committed", "min": 1, "max": 1},
       {"id": "a_intent_goal_no", "kind": "intent_count", "action": "action:seize", "goal": "goal:hold_second", "status": "committed", "min": 1},

       {"id": "o_success_ok", "kind": "outcome_count", "action": "action:seize", "actor": "agent:a", "ok": true, "min": 1, "max": 1},
       {"id": "o_rejected_ok", "kind": "outcome_count", "action": "action:seize", "actor": "agent:b", "ok": false, "code": "PRECONDITION_FAILED", "min": 1},
       {"id": "o_success_no", "kind": "outcome_count", "action": "action:seize", "actor": "agent:b", "ok": true, "min": 1},
       {"id": "o_rejected_no", "kind": "outcome_count", "action": "action:seize", "actor": "agent:b", "ok": false, "max": 0},

       {"id": "n_dev_ok", "kind": "development", "graph": "example:response", "status": "resolved", "outcome": "answered", "min": 1, "max": 1},
       {"id": "n_dev_no", "kind": "development", "graph": "example:response", "status": "running", "min": 1},
       {"id": "n_occ_ok", "kind": "occurrence_count", "graph": "example:response", "node": "example:raise_alarm", "status": "resolved", "outcome": "raised", "min": 1, "max": 1},
       {"id": "n_occ_active_ok", "kind": "occurrence_count", "status": "active", "min": 1, "max": 1},
       {"id": "n_occ_no", "kind": "occurrence_count", "node": "example:await_relief", "status": "resolved", "min": 1},
       {"id": "n_obl_ok", "kind": "obligation_count", "obligation": "example:answer_raid", "status": "fulfilled", "disposition": "answered", "min": 1, "max": 1},
       {"id": "n_obl_no", "kind": "obligation_count", "obligation": "example:answer_raid", "status": "open", "min": 1},
       {"id": "n_dis_ok", "kind": "disclosure_count", "audience": "audience:town", "content": "example:raid_notice", "acknowledged": true, "min": 1, "max": 1},
       {"id": "n_dis_no", "kind": "disclosure_count", "audience": "audience:town", "acknowledged": false, "min": 1},

       {"id": "old_event_no", "kind": "event_count", "event_type": "example:alarm", "max": 0},
       {"id": "old_event_none_no", "kind": "event_count", "event_type": "example:relief", "min": 1},
       {"id": "old_each_tick_no", "kind": "each_tick", "event_types": ["example:alarm"]},
       {"id": "old_basis_no", "kind": "basis_cites", "action": "action:seize", "predicate": "painted"},
       {"id": "old_condition_no", "kind": "condition_met", "condition": "example:lost", "min": 1},
       {"id": "old_belief_no", "kind": "belief", "actor": "agent:a", "fact": "store:1.guarded", "equals": false},
       {"id": "old_actor_count_no", "kind": "actor_count", "archetype": "archetype:raider", "min": 2},
       {"id": "old_fidelity_no", "kind": "fidelity", "actor": "agent:a", "profile": "embodied"},
       {"id": "old_report_no", "kind": "report_count", "min": 1},
       {"id": "old_assignment_no", "kind": "assignment_count", "min": 1},
       {"id": "old_record_no", "kind": "record_count", "table": "facts", "where": {"subject": "store:2"}, "max": 0},
       {"id": "old_check_no", "kind": "check", "expr": {"op": "eq", "args": [{"attr": {"entity": "store:1", "key": "guarded"}}, {"lit": false}]}},
       {"id": "old_unknown_no", "kind": "nonsense"}
     ]}
  ]
}"#,
    )
    .unwrap()
}

/// SC-02.T1-T3: one test on the actual run-times asserts the authoritative world state (an attribute, a balance, a
/// fact), the actors' decisions (the goal chosen, the plan, the agency's own record of choosing), a confirmed
/// successful outcome and a confirmed rejected one, and the state of the conditional development (the graph instance,
/// its occurrences, an obligation, a disclosure). Every failed expectation names the component, the condition, what
/// was expected and what was observed, and the causal references that tie the engines together: the tick, the
/// actor's intent, the world's event and the narrative's occurrence. Every report carries the manifest of what ran
/// (package hashes, run-time versions, seed), and the library, `scribe run --json` and the page's
/// `POST /api/living_run` give the one report.
#[test]
fn integrated_test_asserts_world_actor_outcome_and_development_state_with_causal_diagnostics() {
    use scribe::studio::StudioState;
    use scribe::workspace::Project;
    let d = integrated_doc();
    let dir = std::env::temp_dir().join(format!("scribe-living-integrated-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("project.json"), json::encode(&d)).unwrap();
    let p = Project::load(&dir).unwrap();
    let b = p.build();
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let spec = list(&b.composed, "living_runs")[0].clone();
    let report = scribe::living::run(&b, &b.composed, &spec).unwrap();

    // ---- what happened, read from the report itself: every reference a failure makes resolves in it.
    let ticks = list(&report, "ticks");
    let events: Vec<(i64, Value)> = ticks.iter().flat_map(|t| list(t, "events").iter().map(|e| (t.get("tick").and_then(Value::as_int).unwrap(), e.clone())).collect::<Vec<_>>()).collect();
    let event_of = |ty: &str| events.iter().find(|(_, e)| text(e, "type") == ty).cloned().unwrap_or_else(|| panic!("no {ty} event in {events:?}"));
    let event_id = |ty: &str| event_of(ty).1.get("id").and_then(Value::as_str).unwrap_or_else(|| panic!("an event row names the world's event id: {:?}", event_of(ty))).to_string();
    let intents: Vec<(i64, Value)> = ticks.iter().flat_map(|t| list(t, "intents").iter().map(|i| (t.get("tick").and_then(Value::as_int).unwrap(), i.clone())).collect::<Vec<_>>()).collect();
    let intents_of = |actor: &str| -> Vec<(i64, String)> { intents.iter().filter(|(_, i)| text(i, "actor") == actor).map(|(t, i)| (*t, text(i, "intent").to_string())).collect() };
    let (taken, refused) = (intents_of("agent:a"), intents_of("agent:b"));
    assert_eq!(taken.len(), 1, "the raider seizes once: {intents:?}");
    assert!(!refused.is_empty(), "the rival tries a guarded store: {intents:?}");
    assert_eq!((event_of("example:seize").0, event_of("example:alarm").0), (2, 3), "the seizure at tick 2 and the alarm the narrative asked for at tick 3");
    let (seize_ev, attr_ev, transfer_ev, alarm_ev, fact_ev) = (event_id("example:seize"), event_id("entity.attribute_set"), event_id("resource.transferred"), event_id("example:alarm"), event_id("fact.asserted"));
    // The development state the report carries: the instance with its occurrences, obligations and disclosures.
    let instances = list(&report, "narrative");
    assert_eq!(instances.len(), 1, "one instance of the run's graph: {:?}", report.get("narrative"));
    let inst = &instances[0];
    assert_eq!((text(inst, "graph"), text(inst, "status"), text(inst, "outcome")), ("example:response", "resolved", "answered"), "{inst:?}");
    let occurrence = |node: &str| list(inst, "occurrences").iter().find(|o| text(o, "node") == node).cloned().unwrap_or_else(|| panic!("no occurrence of {node}: {inst:?}"));
    let (occ_alarm, occ_tell, occ_wait) = (occurrence("example:raise_alarm"), occurrence("example:tell_town"), occurrence("example:await_relief"));
    assert_eq!((text(&occ_alarm, "status"), text(&occ_alarm, "outcome"), text(&occ_tell, "status"), text(&occ_wait, "status")), ("resolved", "raised", "resolved", "active"));
    let id_of = |v: &Value| text(v, "id").to_string();
    assert_eq!(list(inst, "obligations").len(), 1, "{inst:?}");
    assert_eq!(list(inst, "disclosures").len(), 1, "{inst:?}");
    // The agency's own record of choosing, which the report carries too.
    let decisions = list(&report, "decisions");
    let decision = |ty: &str, actor: &str| decisions.iter().filter(|x| text(x, "type") == ty && text(x, "actor") == actor).cloned().collect::<Vec<_>>();
    assert_eq!(decision("goal.selected", "agent:a").len(), 1, "{decisions:?}");
    assert!(!decision("plan.rejected", "agent:b").is_empty(), "{decisions:?}");

    // ---- every expectation: the ones that hold pass, the ones that do not fail, and nothing else.
    let by_id = |id: &str| list(&report, "expectations").iter().find(|e| text(e, "id") == id).cloned().unwrap_or_else(|| panic!("no expectation {id}"));
    let all: Vec<&Value> = list(&report, "expectations").iter().collect();
    assert_eq!(all.len(), list(&spec, "expect").len());
    for e in &all {
        let (id, passed) = (text(e, "id"), e.get("passed") == Some(&Value::Bool(true)));
        assert_eq!(passed, id.ends_with("_ok"), "{id}: {e:?}");
        let keys: Vec<&str> = e.as_map().unwrap().keys().map(String::as_str).collect();
        if passed {
            assert_eq!(keys, ["id", "label", "observed", "passed"], "a passing expectation's result is as it was: {e:?}");
            continue;
        }
        // A failed expectation: the component, the condition, expected against observed, and the causal references.
        let f = e.get("failure").unwrap_or_else(|| panic!("{id}: a failed expectation says why: {e:?}"));
        let component = text(f, "component");
        let wanted = match id.split('_').next().unwrap() {
            "w" => "world",
            "a" => "agency",
            "o" => "host",
            "n" => "narrative",
            _ => match id {
                "old_event_no" | "old_event_none_no" | "old_each_tick_no" | "old_condition_no" | "old_report_no" | "old_record_no" | "old_check_no" => "world",
                "old_basis_no" | "old_belief_no" | "old_actor_count_no" | "old_fidelity_no" | "old_assignment_no" => "agency",
                "old_unknown_no" => "scribe",
                other => panic!("unclassified {other}"),
            },
        };
        assert_eq!(component, wanted, "{id}: the component whose state the expectation reads: {f:?}");
        assert!(text(f, "condition").len() > 8, "{id}: the condition in words: {f:?}");
        assert!(f.get("expected").is_some(), "{id}: what was expected: {f:?}");
        assert_eq!(f.get("observed"), e.get("observed"), "{id}: what was observed: {f:?}");
        assert_eq!(f.get("frontier").and_then(|x| x.get("tick")), Some(&Value::Int(6)), "{id}: read at the run's last tick: {f:?}");
        let trace = f.get("trace").and_then(Value::as_list).unwrap_or_else(|| panic!("{id}: the causal references: {f:?}"));
        for row in trace {
            let keys: Vec<&str> = row.as_map().unwrap().keys().map(String::as_str).filter(|k| *k != "journal").collect();
            assert_eq!(keys, ["intent", "occurrence", "tick", "world_event"], "{id}: a reference names the tick, the intent, the world event and the occurrence: {row:?}");
            assert!(row.get("tick").and_then(Value::as_int).is_some(), "{id}: {row:?}");
            // Whatever a reference names is in the report.
            if let Some(i) = row.get("intent").and_then(Value::as_str) {
                assert!(intents.iter().any(|(_, x)| text(x, "intent") == i), "{id}: {i} is an intent of the report");
            }
            if let Some(w) = row.get("world_event").and_then(Value::as_str) {
                // An event of the world's setup (tick 1) is before the first tick the report lists.
                assert!(events.iter().any(|(_, x)| text(x, "id") == w) || row.get("tick") == Some(&Value::Int(1)), "{id}: {w} is a world event of the report");
            }
            if let Some(o) = row.get("occurrence").and_then(Value::as_str) {
                assert!(list(inst, "occurrences").iter().any(|x| text(x, "id") == o), "{id}: {o} is an occurrence of the report");
            }
            if let Some(j) = row.get("journal") {
                assert!(matches!(text(j, "component"), "agency" | "narrative") && !text(j, "event").is_empty() && !text(j, "type").is_empty(), "{id}: {j:?}");
            }
        }
    }
    assert_eq!(report.get("failed"), Some(&Value::Int(all.iter().filter(|e| !text(e, "id").ends_with("_ok")).count() as i64)));

    // ---- the failures one by one: expected against observed, and the references that tie the engines together.
    let v = |s: &str| json::parse(s).unwrap();
    let failure = |id: &str| by_id(id).get("failure").cloned().unwrap();
    let trace = |id: &str| failure(id).get("trace").and_then(Value::as_list).unwrap().to_vec();
    let row = |tick: i64, intent: Option<&str>, world_event: Option<&str>, occurrence: Option<&str>| {
        let s = |x: Option<&str>| x.map_or(Value::Null, Value::from);
        Value::map([("tick", tick.into()), ("intent", s(intent)), ("world_event", s(world_event)), ("occurrence", s(occurrence))])
    };
    let a = taken[0].1.as_str();
    // The world: the attribute is what the raider's intent made it; the world's event carries the intent.
    let f = failure("w_attr_no");
    assert_eq!((f.get("expected"), f.get("observed"), text(&f, "condition")), (Some(&Value::Bool(false)), Some(&Value::Bool(true)), "attribute store:1.guarded equals false"), "{f:?}");
    assert!(trace("w_attr_no").contains(&row(2, Some(a), Some(&attr_ev), None)), "{:?}", trace("w_attr_no"));
    let f = failure("w_attr_missing_no");
    assert_eq!((f.get("expected"), f.get("observed")), (Some(&Value::Int(1)), Some(&Value::Null)), "{f:?}");
    assert!(!trace("w_attr_missing_no").is_empty() && trace("w_attr_missing_no").iter().all(|r| r.get("tick") == Some(&Value::Int(1)) && r.get("intent") == Some(&Value::Null)), "only the store's creation is about it: {:?}", trace("w_attr_missing_no"));
    let f = failure("w_bal_no");
    assert_eq!((f.get("expected"), f.get("observed"), text(&f, "condition")), (Some(&Value::Int(5)), Some(&Value::Int(3)), "balance of example:coin held by store:1 equals 5"), "{f:?}");
    assert!(trace("w_bal_no").contains(&row(2, Some(a), Some(&transfer_ev), None)), "the transfer the seizure made: {:?}", trace("w_bal_no"));
    let f = failure("w_fact_no");
    assert_eq!((f.get("expected"), f.get("observed"), text(&f, "condition")), (Some(&"person:b".into()), Some(&"person:a".into()), "fact store:2 example:watched_by equals \"person:b\""), "{f:?}");
    assert_eq!(trace("w_fact_no"), vec![row(2, None, Some(&fact_ev), None)], "the run's own step asserted it: no actor's intent");
    let f = failure("w_fact_missing_no");
    assert_eq!((f.get("observed"), f.get("trace")), (Some(&Value::Null), Some(&Value::List(vec![]))), "nothing caused what never happened: {f:?}");

    // The actors: the goal chosen, the plan, and the agency's own record of choosing.
    let f = failure("a_goal_no");
    assert_eq!((f.get("expected"), f.get("observed"), text(&f, "condition")), (Some(&"goal:hold".into()), Some(&"goal:hold_second".into()), "goal of agent:b equals \"goal:hold\""), "{f:?}");
    let chose = &decision("goal.selected", "agent:b")[0];
    let journal = |r: &Value| (r.get("tick").cloned(), r.get("journal").map(|j| (text(j, "component").to_string(), text(j, "event").to_string(), text(j, "type").to_string())));
    assert!(trace("a_goal_no").iter().any(|r| journal(r) == (chose.get("tick").cloned(), Some(("agency".into(), text(chose, "event").to_string(), "goal.selected".into())))), "the agency's record of the choice: {:?}", trace("a_goal_no"));
    let f = failure("a_plan_no");
    assert_eq!(f.get("expected"), Some(&v(r#"{"goal": "goal:hold", "steps": ["action:seize?target=store:1"]}"#)), "{f:?}");
    assert_eq!(f.get("observed").and_then(|o| o.get("steps")), Some(&Value::List(vec![])), "the store is held: nothing is left to do: {f:?}");
    assert!(trace("a_plan_no").iter().any(|r| r.get("journal").map(|j| text(j, "type")) == Some("plan.generated")), "{:?}", trace("a_plan_no"));
    let f = failure("a_decision_no");
    assert_eq!((f.get("expected"), f.get("observed")), (Some(&v(r#"{"min": 1}"#)), Some(&Value::Int(0))), "{f:?}");
    assert!(!trace("a_decision_no").is_empty() && trace("a_decision_no").iter().all(|r| r.get("journal").map(|j| text(j, "type")) == Some("plan.generated")), "what the agency did record of the raider's plans: {:?}", trace("a_decision_no"));
    let f = failure("a_intent_goal_no");
    assert_eq!(f.get("observed"), Some(&Value::Int(0)), "{f:?}");
    let refusals: Vec<Value> = refused.iter().map(|(t, i)| row(*t, Some(i), None, None)).collect();
    assert_eq!(trace("a_intent_goal_no"), refusals, "the rival's intents for that goal, which the world refused: no event carries them");

    // The outcomes: one confirmed success and one confirmed rejection, each of which a test can assert and see fail.
    assert_eq!((by_id("o_success_ok").get("observed"), by_id("o_rejected_ok").get("observed")), (Some(&Value::Int(1)), Some(&Value::Int(refused.len() as i64))));
    let f = failure("o_success_no");
    assert_eq!((text(&f, "condition"), f.get("expected"), f.get("observed")), ("count of outcomes with action action:seize, actor agent:b, ok true is at least 1", Some(&v(r#"{"min": 1}"#)), Some(&Value::Int(0))), "{f:?}");
    assert_eq!(trace("o_success_no"), refusals, "the outcomes the rival did have");
    let f = failure("o_rejected_no");
    assert_eq!((f.get("expected"), f.get("observed")), (Some(&v(r#"{"max": 0}"#)), Some(&Value::Int(refused.len() as i64))), "{f:?}");
    assert_eq!(trace("o_rejected_no"), refusals);
    assert_eq!(list(by_id("o_rejected_no").get("evidence").unwrap(), "intents").len(), refused.len(), "the evidence of a count stays beside it");

    // The development: instance, occurrences, obligation and disclosure, tied to the world's events through the
    // requests the narrative made.
    let f = failure("n_dev_no");
    assert_eq!((text(&f, "condition"), f.get("observed")), ("count of instances of example:response with status running is at least 1", Some(&Value::Int(0))), "{f:?}");
    let t = trace("n_dev_no");
    assert!(t.contains(&row(3, None, Some(&alarm_ev), Some(&id_of(&occ_alarm)))), "the alarm the first occurrence asked the world for: {t:?}");
    assert!(t.contains(&row(3, None, None, Some(&id_of(&occ_wait)))), "the occurrence still waiting: {t:?}");
    assert_eq!(trace("n_occ_no"), vec![row(3, None, None, Some(&id_of(&occ_wait)))], "the occurrence of that node that there is, still active");
    assert_eq!(trace("n_obl_no"), vec![row(3, None, Some(&alarm_ev), Some(&id_of(&occ_alarm)))], "the occurrence that opened the obligation, and the world event it caused");
    assert_eq!(trace("n_dis_no"), vec![row(3, None, None, Some(&id_of(&occ_tell)))], "the occurrence whose request disclosed it");
    // A world event the narrative caused names the occurrence; one an actor caused names the intent.
    assert_eq!(trace("old_event_no"), vec![row(3, None, Some(&alarm_ev), Some(&id_of(&occ_alarm)))]);
    assert_eq!(failure("old_event_none_no").get("trace"), Some(&Value::List(vec![])));
    assert_eq!(trace("old_each_tick_no"), [2, 4, 5, 6].iter().map(|t| row(*t, None, None, None)).collect::<Vec<_>>(), "the ticks without the alarm");
    assert!(trace("old_check_no").contains(&row(2, Some(a), Some(&attr_ev), None)), "the events about the entity the check reads: {:?}", trace("old_check_no"));
    assert!(trace("old_basis_no").contains(&row(2, Some(a), Some(&seize_ev), None)), "{:?}", trace("old_basis_no"));
    assert_eq!(trace("old_record_no"), vec![row(2, None, Some(&fact_ev), None)], "the event about the record counted");
    assert_eq!(trace("old_belief_no"), vec![row(2, Some(a), Some(&attr_ev), None)], "the world event the belief was learned from");

    // ---- the manifest of what ran: package hashes, run-time versions and the seed.
    let m = report.get("manifest").unwrap_or_else(|| panic!("the report carries a manifest"));
    assert_eq!((m.get("seed"), report.get("seed")), (Some(&Value::Int(3)), Some(&Value::Int(3))));
    assert_eq!((text(m, "project"), text(m, "version"), text(m, "run")), ("local:integrated", "0.1.0", "run:integrated"));
    // The hashes are those of the files `scribe export` writes and of the manifest and lock it writes beside them.
    let out = std::env::temp_dir().join(format!("scribe-living-integrated-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    scribe::write_export(&b, &b.composed, &out).unwrap();
    let read = |name: &str| json::parse(&std::fs::read_to_string(out.join(name)).unwrap()).unwrap();
    let exported = nexus::ContentManifest::from_value(&read("blackaxiom.manifest.json")).unwrap();
    let hashes = m.get("package_hashes").and_then(Value::as_map).unwrap();
    assert_eq!(hashes.len(), exported.definitions.len());
    assert!(hashes.len() >= 4, "the world's, the actors' and the narrative's packages and the symbol file: {hashes:?}");
    for (file, hash) in &exported.definitions {
        assert_eq!(hashes.get(file), Some(&hash.as_str().into()), "{file}");
        assert_eq!(json::hash(&read(file)), *hash, "{file} on disk");
    }
    assert_eq!(text(m, "content_hash"), exported.content_hash);
    assert_eq!(m.get("lock_hash"), read("blackaxiom.lock.json").get("lockfile_hash"));
    let session = blackaxiom_host::Session::open(out.to_str().unwrap(), "integrated", 3, None, &["example:response".to_string()]).unwrap();
    assert_eq!(text(m, "export_hash"), session.export_hash(), "the export the host session opened");
    let described = session.describe();
    let versions = m.get("runtime_versions").and_then(Value::as_map).unwrap();
    for slot in ["world", "agency", "narrative"] {
        let part = described.get(slot).unwrap();
        assert_eq!(versions.get(text(part, "engine_type")), part.get("engine_version"), "{slot}: {versions:?}");
    }
    assert_eq!(versions.keys().map(String::as_str).collect::<Vec<_>>(), ["animus", "edict", "nexus", "omen", "scribe"], "{versions:?}");
    assert_eq!((versions.get("nexus"), versions.get("scribe")), (Some(&nexus::vocabulary::VERSION.into()), Some(&env!("CARGO_PKG_VERSION").into())));
    // Another seed is another manifest; other content is other hashes.
    let reseeded = scribe::living::run_seeded(&b, &b.composed, &spec, Some(9)).unwrap();
    assert_eq!(reseeded.get("manifest").and_then(|x| x.get("seed")), Some(&Value::Int(9)));
    assert_eq!(reseeded.get("manifest").and_then(|x| x.get("package_hashes")), m.get("package_hashes"));
    let other = json::parse(&json::encode(&d).replace("\"example:coin\":7", "\"example:coin\":8")).unwrap();
    assert_ne!(other, d);
    let ob = scribe::build(&other);
    let changed = scribe::living::run(&ob, &ob.composed, &spec).unwrap();
    let (was, now) = (m.get("package_hashes").unwrap(), changed.get("manifest").and_then(|x| x.get("package_hashes")).unwrap());
    assert_ne!(was.get("integrated.edictpack.json"), now.get("integrated.edictpack.json"), "the world's package changed");
    assert_eq!(was.get("integrated.animuspack.json"), now.get("integrated.animuspack.json"), "the actors' did not");
    assert_ne!(text(m, "content_hash"), text(changed.get("manifest").unwrap(), "content_hash"));

    // ---- headless and through the authoring interface: the one report, manifest and failures included.
    let headless = json::encode(&report);
    let mut studio = StudioState::new(p.clone());
    let (status, from_page) = studio.handle("POST", "/api/living_run", r#"{"run_id":"run:integrated"}"#);
    assert_eq!(status, 200, "{from_page:?}");
    assert_eq!(json::encode(&from_page), headless, "the page's report is the headless one");
    let cli = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["run", dir.to_str().unwrap(), "run:integrated", "--json"]).output().unwrap();
    assert_eq!(cli.status.code(), Some(1), "expectations failed: exit code 1 (SCRIBE 25): {}", String::from_utf8_lossy(&cli.stderr));
    assert_eq!(json::encode(&json::parse(&String::from_utf8_lossy(&cli.stdout)).unwrap()), headless, "the CLI's report is the headless one");
    // The CLI's own words name the same failure.
    let words = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["run", dir.to_str().unwrap(), "run:integrated"]).output().unwrap();
    let words = String::from_utf8_lossy(&words.stdout).to_string();
    assert!(words.contains("world: balance of example:coin held by store:1 equals 5"), "{words}");
    assert!(words.contains(&format!("tick 2 intent {a} world event {transfer_ev}")), "{words}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&out);
}
