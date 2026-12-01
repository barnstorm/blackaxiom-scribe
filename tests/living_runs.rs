//! A living run puts the world, the actors and the narrative together through the game's own adapters, and checks
//! what emerges against the run's expectations.

use nexus::{json, Value};
use scribe::workspace::list;

fn doc() -> Value {
    json::parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:living", "version": "0.1.0", "label": "Living", "world_id": "living", "seed": 1, "profile": "minimal"},
  "modules": {"world": true, "narrative": true, "actors": true},
  "entity_types": [{"id": "example:store", "label": "Store", "holds_resources": false, "attributes": [{"key": "guarded", "type": "bool"}]},
                   {"id": "example:person", "label": "Person", "holds_resources": false, "attributes": []}],
  "relationship_kinds": [], "resources": [],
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
    // Deterministic: the same run twice ends in the same world.
    let again = scribe::living::run(&b, &d, &list(&d, "living_runs")[0]).unwrap();
    assert_eq!(report.get("world_hash"), again.get("world_hash"));
}
