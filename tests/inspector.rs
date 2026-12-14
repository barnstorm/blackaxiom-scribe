//! The inspector over a recorded living run (BA-CAR-001 SC-04): history and its filters, the state at a recorded
//! frontier, the comparison of two recorded runs, and a separate session from a checkpoint.

use nexus::{json, Value};
use scribe::inspect;
use scribe::studio::StudioState;
use scribe::workspace::{list, text, Project};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Two actors and two stores: agent:a seizes store:1 (the world carries it out and moves coin), agent:b's seizure of
/// the guarded store:2 is refused. The seizure makes the narrative raise the alarm, tell the town and wait for a
/// relief that the run as stated never sends.
fn doc() -> Value {
    json::parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:inspected", "version": "0.1.0", "label": "Inspected", "world_id": "inspected", "seed": 3, "profile": "persistent_society"},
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
    {"id": "run:inspected", "until": 7, "graphs": ["example:response"],
     "steps": [{"tick": 2, "command": "core:assert_fact", "params": {"id": "fact:watch", "subject": "store:2", "predicate": "example:watched_by", "value": "person:a"}}],
     "expect": [
       {"id": "seized", "kind": "attribute", "entity": "store:1", "key": "guarded", "equals": true},
       {"id": "alarm_once", "kind": "event_count", "event_type": "example:alarm", "min": 1, "max": 1},
       {"id": "no_relief", "kind": "occurrence_count", "node": "example:await_relief", "status": "resolved", "max": 0}
     ]}
  ]
}"#,
    )
    .unwrap()
}

fn q(s: &str) -> Value {
    json::parse(s).unwrap()
}

fn int(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_int).unwrap_or_else(|| panic!("{key} of {}", json::encode(v)))
}

/// A value at a path of keys and list positions.
fn at<'a>(v: &'a Value, path: &[&str]) -> &'a Value {
    path.iter().fold(v, |v, k| match v {
        Value::List(l) => &l[k.parse::<usize>().unwrap()],
        other => other.get(k).unwrap_or(&Value::Null),
    })
}

fn set(v: &mut Value, path: &[&str], to: Value) {
    let (last, before) = path.split_last().unwrap();
    let mut cur = v;
    for k in before {
        cur = match cur {
            Value::List(l) => &mut l[k.parse::<usize>().unwrap()],
            Value::Map(m) => m.get_mut(*k).unwrap_or_else(|| panic!("no {k}")),
            _ => panic!("no {k}"),
        };
    }
    match cur {
        Value::List(l) => l[last.parse::<usize>().unwrap()] = to,
        Value::Map(m) => drop(m.insert(last.to_string(), to)),
        _ => panic!("no {last}"),
    }
}

/// A project folder of its own with the fixture in it.
fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scribe-inspector-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("project.json"), json::encode(&doc())).unwrap();
    dir
}

fn scribe_cli(args: &[&str]) -> (Option<i32>, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
}

/// The fixture built, with its run and the record of it.
fn recorded(options: &str) -> (scribe::Build, Value, Value) {
    let b = scribe::build(&doc());
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let spec = list(&b.composed, "living_runs")[0].clone();
    let record = scribe::living::record(&b, &b.composed, &spec, &q(options)).unwrap();
    (b, spec, record)
}

fn rows<'a>(v: &'a Value) -> &'a [Value] {
    list(v, "events")
}

fn ids(v: &Value) -> Vec<&str> {
    rows(v).iter().map(|r| text(r, "id")).collect()
}

fn refusal_code(r: Result<Value, Value>) -> String {
    text(&r.expect_err("a refusal"), "code").to_string()
}

/// The fixture's run with agent:a in the host's hands: it is claimed at tick 2, the stand-in host carries its
/// seizure out with the world's command and reports the outcome the tick after, once the world has answered.
fn played(options: &str) -> Value {
    let b = scribe::build(&doc());
    let mut spec = list(&b.composed, "living_runs")[0].clone();
    set(&mut spec, &["steps"], q(r#"[{"tick": 2, "kind": "claim", "actor": "agent:a", "executor": "host:view"}]"#));
    set(&mut spec, &["host"], q(r#"{"actions": {"action:seize": {"ok": true, "measures": {"effort": 2}, "commands": [{"command": "example:seize", "params": {"target": "{target}"}}]}}}"#));
    scribe::living::record(&b, &b.composed, &spec, &q(options)).unwrap()
}

const RELIEF: &str = r#"{"tick": 6, "command": "core:emit", "params": {"event_type": "example:relief"}}"#;

/// SC-04.T1: "A user can inspect a recorded sequence, filter events and recover the associated state at a supported
/// frontier." A living run is recorded through `scribe run --record`; its history is filtered by component, event
/// type, entity, actor and tick range (and by intent, occurrence and correlation); its checkpoints, trends, causal
/// lineage and developments are read; and the state at every recorded frontier is recovered from a real session
/// loaded from the record's own checkpoint, also where the frontier has no checkpoint of its own. The command line,
/// the page's endpoints and the library give the one answer, and the record is not changed by any of it.
#[test]
fn inspector_filters_history_and_recovers_state_at_recorded_frontier() {
    let dir = project("history");
    let file = dir.join("run.record.json");
    let (d, f) = (dir.to_str().unwrap(), file.to_str().unwrap());
    let (b, spec, record) = recorded("{}");

    // ---- the record: made by the command line, the same as the library's, and of the same run `scribe run` runs.
    let (code, out, err) = scribe_cli(&["run", d, "run:inspected", "--record", f]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains("PASS run:inspected") && out.contains(&format!("recorded run:inspected as {}", &text(&record, "id")[..12])), "{out}");
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(q(&String::from_utf8(bytes.clone()).unwrap()), record, "the record the command line wrote is the library's");
    assert_eq!(record.get("report"), Some(&scribe::living::run(&b, &b.composed, &spec).unwrap()), "recording a run does not change the run");
    assert_eq!((text(&record, "format"), int(&record, "format_version")), ("scribe.run_record", 1));
    assert_eq!(record.get("spec"), Some(&spec));
    let (code, _, err) = scribe_cli(&["run", d, "--record", f]);
    assert_eq!(code, Some(2), "a record is of one run, named: {err}");
    let untouched = record.clone();

    // ---- the recorded sequence: every journal entry and every host call, in the order of the run.
    let all = inspect::history(&record, &Value::Null).unwrap();
    assert_eq!((int(&all, "total"), int(&all, "matched")), (47, 47));
    assert_eq!(rows(&all).iter().map(|r| int(r, "seq")).collect::<Vec<_>>(), (1..=47).collect::<Vec<_>>());
    assert!(rows(&all).windows(2).all(|w| int(&w[0], "tick") <= int(&w[1], "tick")), "by tick");
    let keys: BTreeSet<&str> = ["seq", "tick", "component", "id", "type", "actor", "entities", "correlation", "causes", "intent", "occurrence", "payload"].into();
    assert!(rows(&all).iter().all(|r| keys.iter().all(|k| r.get(k).is_some())), "every row has every field");
    // The world's rows are the world events the run's report lists, by the world's own ids.
    let reported: Vec<&str> = list(at(&record, &["report"]), "ticks").iter().flat_map(|t| list(t, "events").iter().map(|e| text(e, "id"))).collect();
    let stepped = inspect::history(&record, &q(r#"{"component": "world", "from": 2}"#)).unwrap();
    assert_eq!(ids(&stepped), reported);
    assert_eq!(reported, ["event:11", "event:12", "event:13", "event:14", "event:15"]);

    // ---- filters. By component, one and several.
    let filtered = |filter: &str| inspect::history(&record, &q(filter)).unwrap();
    fn components(v: &Value) -> BTreeSet<String> {
        rows(v).iter().map(|r| text(r, "component").to_string()).collect()
    }
    for (component, n) in [("world", 15), ("agency", 20), ("narrative", 10), ("host", 2)] {
        let v = filtered(&format!(r#"{{"component": "{component}"}}"#));
        assert_eq!((components(&v), int(&v, "matched")), ([component.to_string()].into(), n), "{component}");
    }
    let v = filtered(r#"{"component": ["agency", "narrative"]}"#);
    assert_eq!((components(&v), int(&v, "matched")), (["agency".to_string(), "narrative".to_string()].into(), 30));
    // By event type: one, several, and a family.
    let seize = filtered(r#"{"type": "example:seize"}"#);
    assert_eq!(ids(&seize), ["event:12"]);
    assert_eq!((text(&rows(&seize)[0], "actor"), text(&rows(&seize)[0], "intent"), at(&rows(&seize)[0], &["payload", "target"])), ("person:a", "intent.1", &Value::from("store:1")));
    assert_eq!(ids(&filtered(r#"{"type": ["example:seize", "example:alarm"]}"#)), ["event:12", "event:15"]);
    let plans = filtered(r#"{"type": "plan.*"}"#);
    assert_eq!(int(&plans, "matched"), rows(&all).iter().filter(|r| text(r, "type").starts_with("plan.")).count() as i64);
    assert!(int(&plans, "matched") > 10 && rows(&plans).iter().all(|r| text(r, "type").starts_with("plan.") && text(r, "component") == "agency"));
    // By entity: named among the row's entities, or in its payload.
    assert_eq!(ids(&filtered(r#"{"entity": "store:1"}"#)), ["event:1", "event:5", "event:12", "event:13"]);
    assert_eq!(ids(&filtered(r#"{"entity": "fact:watch"}"#)), ["living:step:1", "event:11"], "the host's command names it in its payload, the world's event among its subjects");
    // By actor: its own entries, the world's events by its individual, and the events that carry its intents.
    let of_a = filtered(r#"{"actor": "agent:a"}"#);
    assert!(rows(&of_a).iter().all(|r| text(r, "actor") == "agent:a" || text(r, "actor") == "person:a"));
    assert_eq!(rows(&of_a).iter().filter(|r| text(r, "component") == "world").map(|r| text(r, "id")).collect::<Vec<_>>(), ["event:12", "event:13", "event:14"]);
    assert_eq!(rows(&of_a).iter().filter(|r| text(r, "component") == "agency").count(), 9);
    assert!(rows(&of_a).iter().any(|r| text(r, "type") == "goal.selected" && text(r, "correlation") == "goal:hold"));
    let of_b = filtered(r#"{"actor": "agent:b"}"#);
    assert!(int(&of_b, "matched") == 11 && rows(&of_b).iter().all(|r| text(r, "actor") == "agent:b"), "the actor whose action the world refused left no world event");
    // By tick range: both ends, one end.
    let third = filtered(r#"{"from": 3, "to": 3}"#);
    assert!(rows(&third).iter().all(|r| int(r, "tick") == 3));
    assert_eq!(rows(&third).iter().filter(|r| text(r, "component") != "agency").map(|r| text(r, "id")).collect::<Vec<_>>(), ["event:15", "cng:event:5", "cng:event:6", "cng:event:7", "cng:event:8", "cng:event:9", "request:6"]);
    assert_eq!(int(&filtered(r#"{"from": 3}"#), "matched") + int(&filtered(r#"{"to": 2}"#), "matched"), 47);
    assert!(rows(&filtered(r#"{"to": 2}"#)).iter().all(|r| int(r, "tick") <= 2));
    // By what a row belongs to.
    assert_eq!(ids(&filtered(r#"{"intent": "intent.1"}"#)), ["event:12", "event:13", "event:14"]);
    assert_eq!(ids(&filtered(r#"{"occurrence": "occurrence:2"}"#)), ["cng:event:2", "cng:event:3", "cng:event:4", "event:15"], "the occurrence's own entries and the world event its request caused");
    assert_eq!(ids(&filtered(r#"{"correlation": "living:step:1"}"#)), ["event:11"]);
    // The narrative's obligation: opened by the occurrence that raised the alarm, and its disposal journaled by the
    // occurrence that told the town, at the tick the host answered (OMEN 30.1 invariant 8: every disposal has its
    // journal record).
    let obligation = filtered(r#"{"type": "obligation.*"}"#);
    assert_eq!(
        rows(&obligation).iter().map(|r| (int(r, "tick"), text(r, "id"), text(r, "type"), text(r, "occurrence"), json::encode(at(r, &["payload"])))).collect::<Vec<_>>(),
        [
            (2, "cng:event:3", "obligation.opened", "occurrence:2", r#"{"obligation_id":"obligation:4"}"#.to_string()),
            (3, "cng:event:8", "obligation.disposed", "occurrence:5", r#"{"disposition":"answered","obligation_id":"obligation:4"}"#.to_string())
        ]
    );
    // By graph: the entries about its instance, the world event one of its occurrences asked for, and the host's
    // answer to another's request; a graph the run did not start has no rows.
    let of_graph = filtered(r#"{"graph": "example:response"}"#);
    assert_eq!(rows(&of_graph).iter().filter(|r| text(r, "component") != "narrative").map(|r| (text(r, "component"), text(r, "id"), text(r, "occurrence"))).collect::<Vec<_>>(), [("world", "event:15", "occurrence:2"), ("host", "request:6", "occurrence:5")]);
    assert_eq!((int(&of_graph, "matched"), rows(&of_graph).iter().filter(|r| text(r, "component") == "narrative").count()), (12, 10));
    assert_eq!(int(&filtered(r#"{"graph": "example:other"}"#), "matched"), 0);
    assert_eq!(ids(&filtered(r#"{"graph": "example:response", "component": "world"}"#)), ["event:15"]);
    // The host's calls: the run's step before its tick, and the answer to the narrative's request after its tick.
    let host = filtered(r#"{"component": "host"}"#);
    assert_eq!(rows(&host).iter().map(|r| (int(r, "tick"), text(r, "when"), text(r, "type"), text(r, "id"), text(r, "occurrence"))).collect::<Vec<_>>(), [(2, "before", "submit", "living:step:1", ""), (3, "after", "outcome", "request:6", "occurrence:5")]);
    // Together.
    assert_eq!(ids(&filtered(r#"{"component": "world", "actor": "agent:a", "type": "entity.*", "from": 2, "to": 2}"#)), ["event:13"]);
    assert_eq!(int(&filtered(r#"{"component": "narrative", "actor": "agent:a"}"#), "matched"), 0);
    // What the filter cannot read is refused, not ignored.
    for (filter, key) in [(r#"{"colour": "red"}"#, ""), (r#"{"component": "weather"}"#, "component"), (r#"{"from": "two"}"#, "from"), (r#"{"entity": 3}"#, "entity"), (r#"{"graph": ["example:response"]}"#, "graph"), (r#"{"type": [1]}"#, "type"), (r#""world""#, "")] {
        let refused = inspect::history(&record, &q(filter)).unwrap_err();
        assert_eq!((text(&refused, "code"), text(&refused, "key")), ("UNSUPPORTED_FILTER", key), "{filter}: {refused:?}");
    }
    assert_eq!(at(&inspect::history(&record, &q(r#"{"colour": "red"}"#)).unwrap_err(), &["unknown"]), &q(r#"["colour"]"#));
    assert_eq!(refusal_code(inspect::history(&q(r#"{"format": "scribe.project"}"#), &Value::Null)), "NOT_A_RECORD");
    let mut newer = record.clone();
    set(&mut newer, &["format_version"], 2.into());
    assert_eq!(refusal_code(inspect::summary(&newer)), "UNSUPPORTED_RECORD_VERSION");

    // ---- the summary and the saved checkpoints.
    let summary = inspect::summary(&record).unwrap();
    assert_eq!((text(&summary, "id"), text(&summary, "run"), int(&summary, "seed"), at(&summary, &["ticks"])), (text(&record, "id"), "run:inspected", 3, &q(r#"{"from": 1, "to": 8}"#)));
    assert_eq!(at(&summary, &["events"]), &q(r#"{"agency": 20, "host": 2, "narrative": 10, "world": 15}"#));
    assert_eq!(at(&summary, &["types", "host"]), &q(r#"["outcome", "submit"]"#));
    assert_eq!(at(&summary, &["checkpoints"]), &q("[1, 2, 3, 4, 5, 6, 7, 8]"));
    let saved = inspect::checkpoints(&record).unwrap();
    assert_eq!(list(&saved, "checkpoints").len(), 8);
    for (c, frontier) in list(&saved, "checkpoints").iter().zip(list(&record, "frontiers")) {
        assert_eq!((c.get("tick"), c.get("hashes"), c.get("world")), (frontier.get("tick"), frontier.get("hashes"), frontier.get("world")), "a checkpoint is at a recorded frontier");
        assert_eq!(at(c, &["hashes"]).as_map().unwrap().keys().map(String::as_str).collect::<Vec<_>>(), ["agency", "narrative", "world"]);
    }
    assert!(list(&record, "checkpoints").iter().all(|c| at(c, &["block", "recording"]) == &Value::Null && text(at(c, &["block"]), "checkpoint").len() > 100), "a checkpoint is the session's save; the record keeps the recording once");

    // ---- the state at a recorded frontier, read from a session loaded from the record's own checkpoint.
    let queries = [
        q(r#"{"kind": "attribute", "entity": "store:1", "key": "guarded"}"#),
        q(r#"{"kind": "balance", "entity": "person:a", "resource": "example:coin"}"#),
        q(r#"{"kind": "balance", "account": "account:store:1", "resource": "example:coin"}"#),
        q(r#"{"kind": "fact", "subject": "store:2", "predicate": "example:watched_by"}"#),
        q(r#"{"kind": "goal", "actor": "agent:b"}"#),
        q(r#"{"kind": "plan", "actor": "agent:a"}"#),
        q(r#"{"kind": "belief", "actor": "agent:a", "fact": "store:1.guarded"}"#),
    ];
    let values = |state: &Value| list(at(state, &["state"]), "answers").iter().map(|a| json::encode(at(a, &["value"]))).collect::<Vec<_>>();
    let state = |tick: i64| inspect::state_at(&record, tick, &queries).unwrap();
    assert_eq!(values(&state(1)), ["false", "0", "5", "null", "null", "null", "null"], "before the first tick");
    assert_eq!(values(&state(2)), ["true", "2", "3", r#""person:a""#, r#""goal:hold_second""#, r#"{"goal":"goal:hold","next_step":1,"steps":["action:seize?target=store:1"],"valid":true}"#, "false"], "the seizure is in the world; the actor has not seen it yet");
    assert_eq!(values(&state(3)), ["true", "2", "3", r#""person:a""#, r#""goal:hold_second""#, r#"{"goal":"goal:hold","next_step":0,"steps":[],"valid":true}"#, "true"], "the actor has seen it");
    for tick in 1..=8 {
        let s = state(tick);
        assert_eq!((at(&s, &["frontier"]), int(&s, "tick")), (&list(&record, "frontiers")[tick as usize - 1], tick), "the frontier is the recorded one");
        assert_eq!(at(&s, &["recovered_from"]), &Value::map([("checkpoint", tick.into()), ("replayed_ticks", 0.into())]));
        assert_eq!(list(at(&s, &["state"]), "answers").iter().map(|a| at(a, &["query"]).clone()).collect::<Vec<_>>(), queries);
    }
    // The world's own causal lineage of a value it holds: what set it, by the tick asked about.
    let lineage_of = |s: &Value, n: usize| list(&list(at(s, &["state"]), "answers")[n], "lineage").iter().map(|l| (text(l, "event").to_string(), text(l, "type").to_string(), text(l, "correlation").to_string())).collect::<Vec<_>>();
    // The checkpoints at ticks 1 and 2 were saved after the stand-in host's inputs at those ticks, and EDICT gives
    // a world loaded from one the frontiers after it, not its own: the lineage there is the world's as the run
    // carried on from the checkpoint before (tick 2), or run again from the export's beginning (tick 1), gives it.
    let (s1, s2) = (state(1), state(2));
    assert_eq!(s1.get("lineage_from"), Some(&q(r#"{"checkpoint": null, "replayed_ticks": 0}"#)));
    assert_eq!(s2.get("lineage_from"), Some(&q(r#"{"checkpoint": 1, "replayed_ticks": 1}"#)));
    assert_eq!(state(3).get("lineage_from"), None, "a frontier its own checkpoint serves");
    assert!(!lineage_of(&s1, 0).is_empty(), "the world names what set store:1's attribute at tick 1");
    assert!(!lineage_of(&s1, 0).iter().any(|(e, _, _)| e == "event:13"));
    assert!(lineage_of(&state(2), 0).contains(&("event:13".into(), "entity.attribute_set".into(), "intent.1".into())), "{:?}", lineage_of(&state(2), 0));
    assert_eq!(lineage_of(&state(2), 2).iter().map(|(e, t, _)| (e.as_str(), t.as_str())).collect::<Vec<_>>(), [("event:5", "account.created"), ("event:6", "resource.produced"), ("event:14", "resource.transferred")]);
    assert_eq!(lineage_of(&state(2), 3), [("event:11".to_string(), "fact.asserted".to_string(), "living:step:1".to_string())]);
    assert!(lineage_of(&state(1), 3).is_empty() && lineage_of(&state(2), 4).is_empty(), "nothing is named for a value that is not there, or is not the world's");
    // A subject with two facts: the lineage of one is the event that asserted it, not the other's.
    let mut two_facts = spec.clone();
    set(&mut two_facts, &["steps"], Value::List(vec![list(&spec, "steps")[0].clone(), q(r#"{"tick": 3, "command": "core:assert_fact", "params": {"id": "fact:owner", "subject": "store:2", "predicate": "example:owned_by", "value": "person:b"}}"#)]));
    let two_facts = scribe::living::record(&b, &b.composed, &two_facts, &Value::map([])).unwrap();
    let owned = ids(&inspect::history(&two_facts, &q(r#"{"correlation": "living:step:2"}"#)).unwrap()).iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(owned.len(), 1, "{owned:?}");
    let both = inspect::state_at(&two_facts, 3, &[queries[3].clone(), q(r#"{"kind": "fact", "subject": "store:2", "predicate": "example:owned_by"}"#)]).unwrap();
    assert_eq!(values(&both), [r#""person:a""#, r#""person:b""#]);
    assert_eq!(lineage_of(&both, 0), [("event:11".to_string(), "fact.asserted".to_string(), "living:step:1".to_string())]);
    assert_eq!(lineage_of(&both, 1), [(owned[0].clone(), "fact.asserted".to_string(), "living:step:2".to_string())]);
    assert_ne!(owned[0], "event:11");
    // Who pursues what, and the developments, at that frontier.
    assert_eq!(at(&state(1), &["state", "actors"]), &q(r#"[{"actor": "agent:a", "entity": "person:a", "goal": null}, {"actor": "agent:b", "entity": "person:b", "goal": null}]"#));
    assert_eq!(at(&state(2), &["state", "actors", "0", "goal"]), &Value::from("goal:hold"));
    assert_eq!(list(at(&state(1), &["state", "developments", "0"]), "occurrences").len(), 0);
    assert_eq!(list(at(&state(3), &["state", "developments", "0"]), "occurrences").len(), 3);
    // A development can be asked for as a query too.
    let dev = inspect::state_at(&record, 2, &[q(r#"{"kind": "development", "graph": "example:response"}"#), q(r#"{"kind": "development", "graph": "example:other"}"#)]).unwrap();
    assert_eq!((text(at(&dev, &["state", "answers", "0", "value", "0", "obligations", "0"]), "status"), at(&dev, &["state", "answers", "1", "value"])), ("open", &Value::List(vec![])));
    // What is not a recorded frontier, or not a state query, is refused.
    for tick in [0, 9, -1] {
        let refused = inspect::state_at(&record, tick, &[]).unwrap_err();
        assert_eq!((text(&refused, "code"), int(&refused, "from"), int(&refused, "to")), ("NO_SUCH_FRONTIER", 1, 8), "{refused:?}");
    }
    assert_eq!(refusal_code(inspect::state_at(&record, 2, &[q(r#"{"kind": "weather"}"#)])), "UNSUPPORTED_QUERY");
    assert_eq!(refusal_code(inspect::state_at(&record, 2, &[q(r#"{"kind": "attribute", "entity": "store:1"}"#)])), "UNSUPPORTED_QUERY");

    // ---- a frontier without a checkpoint of its own: the nearest checkpoint before it, stepped on as recorded.
    let (_, _, sparse) = recorded(r#"{"checkpoint_every": 3}"#);
    assert_eq!(at(&inspect::summary(&sparse).unwrap(), &["checkpoints"]), &q("[1, 4, 7, 8]"), "the start, every third tick, the end");
    assert_eq!((list(&sparse, "frontiers"), rows(&sparse), sparse.get("report")), (list(&record, "frontiers"), rows(&record), record.get("report")), "the same run");
    for (tick, checkpoint) in [(1, 1), (2, 1), (3, 1), (4, 4), (5, 4), (6, 4), (7, 7), (8, 8)] {
        let s = inspect::state_at(&sparse, tick, &queries).unwrap();
        assert_eq!(at(&s, &["recovered_from"]), &Value::map([("checkpoint", checkpoint.into()), ("replayed_ticks", (tick - checkpoint).into())]));
        assert_eq!((at(&s, &["state"]), at(&s, &["frontier"])), (at(&state(tick), &["state"]), at(&state(tick), &["frontier"])), "tick {tick}: the state is the one a checkpoint at that tick gives");
    }
    // The session must stand where the record says the run stood: a record that says otherwise is not believed.
    let mut wrong = sparse.clone();
    set(&mut wrong, &["frontiers", "4", "hashes", "world"], "0000".into());
    let refused = inspect::state_at(&wrong, 5, &[]).unwrap_err();
    assert_eq!((text(&refused, "code"), int(&refused, "tick"), int(&refused, "checkpoint")), ("FRONTIER_NOT_REPRODUCED", 5, 4), "{refused:?}");
    let mut wrong = sparse.clone();
    set(&mut wrong, &["checkpoints", "1", "hashes", "agency"], "0000".into());
    assert_eq!(refusal_code(inspect::state_at(&wrong, 5, &[])), "CHECKPOINT_INVALID");
    assert!(inspect::state_at(&wrong, 3, &[]).is_ok(), "a frontier that does not need that checkpoint is still read");

    // ---- trends: one query at every recorded frontier.
    let coin = inspect::trend(&record, &queries[1], None, None).unwrap();
    assert_eq!(list(&coin, "points").iter().map(|p| (int(p, "tick"), int(p, "value"))).collect::<Vec<_>>(), [(1, 0), (2, 2), (3, 2), (4, 2), (5, 2), (6, 2), (7, 2), (8, 2)]);
    assert_eq!(at(&coin, &["changes"]), &q(r#"[{"tick": 2, "from": 0, "to": 2}]"#));
    assert_eq!(inspect::trend(&sparse, &queries[1], None, None).unwrap(), coin, "the trend does not depend on where the checkpoints are");
    let belief = inspect::trend(&record, &queries[6], Some(1), Some(4)).unwrap();
    assert_eq!(at(&belief, &["changes"]), &q(r#"[{"tick": 2, "from": null, "to": false}, {"tick": 3, "from": false, "to": true}]"#));
    assert_eq!(list(&belief, "points").len(), 4);
    assert_eq!(at(&inspect::trend(&record, &queries[1], Some(3), Some(5)).unwrap(), &["changes"]), &Value::List(vec![]));
    assert_eq!(refusal_code(inspect::trend(&record, &queries[1], Some(5), Some(3))), "NO_SUCH_FRONTIER");
    assert_eq!(refusal_code(inspect::trend(&record, &queries[1], Some(5), Some(30))), "NO_SUCH_FRONTIER");
    assert_eq!(refusal_code(inspect::trend(&record, &q(r#"{"kind": "weather"}"#), None, None)), "UNSUPPORTED_QUERY");

    // ---- causal lineage, as the journals record it.
    let set_attr = inspect::lineage(&record, &q(r#"{"event": "event:13"}"#)).unwrap();
    assert_eq!((text(at(&set_attr, &["event"]), "type"), text(at(&set_attr, &["intent"]), "intent"), text(at(&set_attr, &["intent"]), "actor"), text(at(&set_attr, &["intent"]), "action"), text(at(&set_attr, &["intent", "basis"]), "goal"), int(at(&set_attr, &["intent"]), "tick")), ("entity.attribute_set", "intent.1", "agent:a", "action:seize", "goal:hold", 2));
    let decisions = list(&set_attr, "decisions");
    assert_eq!(decisions.iter().map(|r| text(r, "type")).collect::<Vec<_>>(), ["goal.selected", "plan.generated", "goal.put"], "the agency's entries behind the intent");
    assert!(decisions.iter().all(|r| text(r, "actor") == "agent:a" && text(r, "correlation") == "goal:hold" && int(r, "seq") < int(at(&set_attr, &["event"]), "seq")));
    assert_eq!(list(&set_attr, "world").iter().map(|r| text(r, "id")).collect::<Vec<_>>(), ["event:12", "event:14"], "the world's other events of the same intent");
    assert_eq!((at(&set_attr, &["occurrence"]), list(&set_attr, "narrative").len()), (&Value::Null, 0));
    let alarm = inspect::lineage(&record, &q(r#"{"event": "event:15"}"#)).unwrap();
    assert_eq!((text(at(&alarm, &["occurrence"]), "id"), text(at(&alarm, &["occurrence"]), "node"), text(at(&alarm, &["occurrence"]), "graph"), text(at(&alarm, &["occurrence"]), "instance")), ("occurrence:2", "example:raise_alarm", "example:response", "instance:1"));
    assert_eq!(list(&alarm, "narrative").iter().map(|r| text(r, "type")).collect::<Vec<_>>(), ["node.selected", "obligation.opened", "node.resolved"]);
    assert_eq!(at(&alarm, &["intent"]), &Value::Null);
    // A world event the host's command caused, the command the events of which are asked for, and an entry of the
    // agency with what it led to; by id or by the row's number.
    let fact = inspect::lineage(&record, &q(r#"{"event": "event:11"}"#)).unwrap();
    assert_eq!(list(&fact, "host").iter().map(|r| (text(r, "type"), text(r, "id"))).collect::<Vec<_>>(), [("submit", "living:step:1")]);
    let step = inspect::lineage(&record, &q(r#"{"event": "living:step:1"}"#)).unwrap();
    assert_eq!(list(&step, "world").iter().map(|r| text(r, "id")).collect::<Vec<_>>(), ["event:11"]);
    let chosen = inspect::lineage(&record, &q(r#"{"seq": 2}"#)).unwrap();
    assert_eq!((text(at(&chosen, &["event"]), "type"), text(at(&chosen, &["event"]), "actor")), ("goal.selected", "agent:a"));
    assert_eq!(list(&chosen, "world").iter().map(|r| text(r, "id")).collect::<Vec<_>>(), ["event:12", "event:13", "event:14"], "the events of the intent the actor made for that goal");
    let told = inspect::lineage(&record, &q(r#"{"event": "request:6"}"#)).unwrap();
    assert_eq!((text(at(&told, &["occurrence"]), "node"), list(&told, "narrative").iter().map(|r| text(r, "type")).collect::<Vec<_>>()), ("example:tell_town", vec!["node.selected", "disclosure.acknowledged", "obligation.disposed", "node.resolved"]), "the host's answer belongs to the occurrence that asked");
    assert_eq!(refusal_code(inspect::lineage(&record, &q(r#"{"event": "event:99"}"#))), "UNKNOWN_EVENT");
    assert_eq!(refusal_code(inspect::lineage(&record, &q(r#"{"seq": 48}"#))), "UNKNOWN_EVENT");
    assert_eq!(refusal_code(inspect::lineage(&record, &q("{}"))), "UNKNOWN_EVENT");

    // ---- an action the host carries out: the claim, the world's command the host submits for the intent, and the
    // outcome it reports are rows of the history; the world's events are the host's command's, and the actor's by
    // the intent they carry.
    let in_hand = played("{}");
    let calls = inspect::history(&in_hand, &q(r#"{"component": "host", "actor": "agent:a"}"#)).unwrap();
    assert_eq!(
        rows(&calls).iter().map(|r| (int(r, "tick"), text(r, "when"), text(r, "type"), text(r, "id"), text(r, "intent"))).collect::<Vec<_>>(),
        [(2, "before", "claim", "", ""), (2, "after", "submit", "living:host:intent.1:0", "intent.1"), (3, "after", "outcome", "intent.1", "intent.1")]
    );
    assert_eq!(at(&rows(&calls)[2], &["payload"]), &q(r#"{"ok": true, "code": "OK", "measures": {"effort": 2}}"#));
    let carried = inspect::history(&in_hand, &q(r#"{"component": "world", "actor": "agent:a"}"#)).unwrap();
    assert_eq!(rows(&carried).iter().map(|r| (text(r, "id"), text(r, "actor"), text(r, "intent"), text(r, "correlation"))).collect::<Vec<_>>(), [("event:11", "host:game", "intent.1", "living:host:intent.1:0"), ("event:12", "host:game", "intent.1", "living:host:intent.1:0"), ("event:13", "host:game", "intent.1", "living:host:intent.1:0")]);
    let by_host = inspect::lineage(&in_hand, &q(r#"{"event": "event:12"}"#)).unwrap();
    assert_eq!((text(at(&by_host, &["intent"]), "intent"), text(at(&by_host, &["intent"]), "route"), text(at(&by_host, &["intent"]), "status"), text(at(&by_host, &["intent"]), "actor")), ("intent.1", "host", "committed", "agent:a"));
    assert_eq!(list(&by_host, "host").iter().map(|r| text(r, "type")).collect::<Vec<_>>(), ["submit", "outcome"]);
    assert_eq!(list(&by_host, "world").iter().map(|r| text(r, "id")).collect::<Vec<_>>(), ["event:11", "event:13"]);
    assert!(!list(&by_host, "decisions").is_empty() && list(&by_host, "decisions").iter().all(|r| text(r, "actor") == "agent:a"));
    let command = inspect::lineage(&in_hand, &q(r#"{"event": "living:host:intent.1:0"}"#)).unwrap();
    assert_eq!((list(&command, "world").iter().map(|r| text(r, "id")).collect::<Vec<_>>(), list(&command, "host").iter().map(|r| text(r, "type")).collect::<Vec<_>>()), (vec!["event:11", "event:12", "event:13"], vec!["outcome"]));

    // ---- active developments, at a frontier and at the end.
    let under_way = |tick: Option<i64>| inspect::developments(&record, tick).unwrap();
    let open = |v: &Value, key: &str| list(at(v, &["active", "0"]), key).iter().map(|x| (text(x, if key == "occurrences" { "node" } else { "obligation" }).to_string(), text(x, "status").to_string())).collect::<Vec<_>>();
    assert_eq!((open(&under_way(Some(1)), "occurrences"), open(&under_way(Some(1)), "obligations")), (vec![], vec![]), "started, nothing selected yet");
    assert_eq!((open(&under_way(Some(2)), "occurrences"), open(&under_way(Some(2)), "obligations")), (vec![("example:raise_alarm".to_string(), "active".to_string())], vec![("example:answer_raid".to_string(), "open".to_string())]));
    assert_eq!((open(&under_way(Some(3)), "occurrences"), open(&under_way(Some(3)), "obligations")), (vec![("example:await_relief".to_string(), "active".to_string())], vec![]));
    assert_eq!((list(&under_way(Some(4)), "active").len(), text(at(&under_way(Some(4)), &["developments", "0"]), "status")), (0, "resolved"));
    assert_eq!((int(&under_way(None), "tick"), at(&under_way(None), &["developments"]), list(&under_way(None), "active").len()), (8, at(&record, &["report", "narrative"]), 0));
    assert_eq!(under_way(Some(8)), under_way(None));

    // ---- the command line: the same views, as data and as text.
    let cli_json = |args: &[&str]| {
        let (code, out, err) = scribe_cli(&[&["inspect", f], args, &["--json"]].concat());
        assert_eq!(code, Some(0), "{args:?}: {out}{err}");
        q(&out)
    };
    assert_eq!(cli_json(&[]), summary);
    assert_eq!(cli_json(&["checkpoints"]), saved);
    assert_eq!(cli_json(&["history"]), all);
    assert_eq!(cli_json(&["history", "--component", "agency,narrative"]), filtered(r#"{"component": ["agency", "narrative"]}"#));
    assert_eq!(cli_json(&["history", "--component", "world", "--type", "entity.*", "--actor", "agent:a", "--from", "2", "--to", "2"]), filtered(r#"{"component": "world", "actor": "agent:a", "type": "entity.*", "from": 2, "to": 2}"#));
    assert_eq!(cli_json(&["history", "--entity", "store:1"]), filtered(r#"{"entity": "store:1"}"#));
    assert_eq!(cli_json(&["history", "--intent", "intent.1"]), filtered(r#"{"intent": "intent.1"}"#));
    assert_eq!(cli_json(&["history", "--occurrence", "occurrence:2"]), filtered(r#"{"occurrence": "occurrence:2"}"#));
    assert_eq!(cli_json(&["history", "--correlation", "living:step:1"]), filtered(r#"{"correlation": "living:step:1"}"#));
    assert_eq!(cli_json(&["history", "--graph", "example:response", "--component", "world,host"]), filtered(r#"{"graph": "example:response", "component": ["world", "host"]}"#));
    assert_eq!(
        cli_json(&["state", "--tick", "2", "--attribute", "store:1=guarded", "--balance", "person:a=example:coin", "--fact", "store:2=example:watched_by", "--goal", "agent:b", "--plan", "agent:a", "--belief", "agent:a=store:1.guarded", "--development", "example:response"]),
        inspect::state_at(&record, 2, &[queries[0].clone(), queries[3].clone(), queries[1].clone(), queries[4].clone(), queries[5].clone(), queries[6].clone(), q(r#"{"kind": "development", "graph": "example:response"}"#)]).unwrap()
    );
    assert_eq!(cli_json(&["trend", "--balance", "person:a=example:coin"]), coin);
    assert_eq!(cli_json(&["trend", "--belief", "agent:a=store:1.guarded", "--from", "1", "--to", "4"]), belief);
    assert_eq!(cli_json(&["lineage", "--event", "event:13"]), set_attr);
    assert_eq!(cli_json(&["lineage", "--seq", "2"]), chosen);
    assert_eq!(cli_json(&["developments", "--tick", "3"]), under_way(Some(3)));
    assert_eq!(cli_json(&["developments"]), under_way(None));
    let text_of = |args: &[&str]| {
        let (code, out, err) = scribe_cli(&[&["inspect", f], args].concat());
        assert_eq!(code, Some(0), "{args:?}: {out}{err}");
        out
    };
    for (args, lines) in [
        (vec![], vec!["of run:inspected (local:inspected), seed 3", "ticks 1 to 8", "world: 15 rows", "checkpoints at ticks 1, 2, 3, 4, 5, 6, 7, 8"]),
        (vec!["history", "--type", "example:seize"], vec!["tick 2   world     example:seize event:12 by person:a intent intent.1", "1 of 47 rows"]),
        (vec!["history", "--component", "host"], vec!["host      submit living:step:1", "host      outcome request:6 occurrence occurrence:5", "2 of 47 rows"]),
        (vec!["state", "--tick", "2", "--attribute", "store:1=guarded"], vec!["state at tick 2 (from the checkpoint at tick 2, 0 tick(s) stepped again)", "the world's lineage from the checkpoint at tick 1, 1 tick(s) stepped again", "attribute entity store:1, key guarded: true", "from tick 2 entity.attribute_set event:13", "actor agent:a (person:a) pursues goal:hold", "development instance:1 of example:response: running"]),
        (vec!["trend", "--balance", "person:a=example:coin"], vec!["tick 1   0", "tick 2   2", "changed at tick 2: 0 to 2"]),
        (vec!["lineage", "--event", "event:13"], vec!["intent intent.1 of agent:a: action:seize (committed, reported at tick 2), for goal:hold", "decisions behind it:", "agency    goal.selected animus:ev:1 by agent:a", "the world's events of the same operation:"]),
        (vec!["developments", "--tick", "2"], vec!["developments at tick 2", "under way: instance:1 of example:response", "occurrence occurrence:2 of example:raise_alarm: active", "obligation obligation:4 (example:answer_raid): open"]),
        (vec!["checkpoints"], vec!["tick 1   world r10", "tick 8   world r13"]),
    ] {
        let out = text_of(&args);
        for line in lines {
            assert!(out.contains(line), "{args:?} says {line:?}:\n{out}");
        }
    }
    for (args, code) in [(vec!["state", "--tick", "99"], "NO_SUCH_FRONTIER"), (vec!["state"], "NO_SUCH_FRONTIER"), (vec!["history", "--component", "weather"], "UNSUPPORTED_FILTER"), (vec!["lineage", "--event", "event:99"], "UNKNOWN_EVENT"), (vec!["weather"], "UNKNOWN_VIEW"), (vec!["state", "--tick", "2", "--attribute", "store:1"], "takes entity=key"), (vec!["trend"], "a trend follows one query")] {
        let (status, out, err) = scribe_cli(&[&["inspect", f], &args[..]].concat());
        assert_eq!(status, Some(2), "{args:?}: {out}{err}");
        assert!(err.contains(code), "{args:?}: {err}");
    }
    let (status, _, err) = scribe_cli(&["inspect", dir.join("project.json").to_str().unwrap()]);
    assert!(status == Some(2) && err.contains("NOT_A_RECORD"), "{err}");

    // ---- the page's endpoints: the same answers, and they only read.
    let on_disk = || std::fs::read(dir.join("project.json")).unwrap();
    let before = on_disk();
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let mut ask = |path: &str, body: &str| studio.handle("POST", &format!("/api/inspect/{path}"), body);
    let (status, made) = ask("record", r#"{"run_id": "run:inspected"}"#);
    assert_eq!((status, text(&made, "record"), at(&made, &["summary"]), at(&made, &["report"])), (200, text(&record, "id"), &summary, at(&record, &["report"])));
    let id = text(&record, "id");
    assert_eq!(ask("export", &format!(r#"{{"record": "{id}"}}"#)), (200, record.clone()));
    assert_eq!(ask("history", &format!(r#"{{"record": "{id}", "filter": {{"component": "world", "actor": "agent:a"}}}}"#)), (200, filtered(r#"{"component": "world", "actor": "agent:a"}"#)));
    assert_eq!(ask("history", &format!(r#"{{"record": "{id}"}}"#)), (200, all.clone()));
    assert_eq!(ask("history", &format!(r#"{{"record": "{id}", "filter": {{"graph": "example:response"}}}}"#)), (200, of_graph.clone()));
    assert_eq!(ask("summary", &format!(r#"{{"record": "{id}"}}"#)), (200, summary.clone()));
    assert_eq!(ask("checkpoints", &format!(r#"{{"record": "{id}"}}"#)), (200, saved.clone()));
    assert_eq!(ask("state", &json::encode(&Value::map([("record", id.into()), ("tick", 2.into()), ("queries", Value::List(queries.to_vec()))]))), (200, state(2)));
    assert_eq!(ask("trend", &json::encode(&Value::map([("record", id.into()), ("query", queries[1].clone())]))), (200, coin.clone()));
    assert_eq!(ask("lineage", &format!(r#"{{"record": "{id}", "event": "event:13"}}"#)), (200, set_attr.clone()));
    assert_eq!(ask("developments", &format!(r#"{{"record": "{id}", "tick": 3}}"#)), (200, under_way(Some(3))));
    // A record made elsewhere can be given whole.
    assert_eq!(ask("history", &json::encode(&Value::map([("record", sparse.clone()), ("filter", q(r#"{"type": "example:alarm"}"#))]))), (200, filtered(r#"{"type": "example:alarm"}"#)));
    let (status, listed) = ask("records", "");
    assert_eq!((status, list(&listed, "records")), (200, &[summary.clone()][..]));
    // Refusals are answered as refusals.
    for (path, body, code) in [("history", format!(r#"{{"record": "{id}", "filter": {{"colour": 1}}}}"#), "UNSUPPORTED_FILTER"), ("state", format!(r#"{{"record": "{id}", "tick": 40}}"#), "NO_SUCH_FRONTIER"), ("weather", format!(r#"{{"record": "{id}"}}"#), "UNKNOWN_VIEW")] {
        let (status, refused) = ask(path, &body);
        assert_eq!((status, text(at(&refused, &["refusal"]), "code")), (400, code), "{refused:?}");
        assert!(text(&refused, "error").starts_with(code));
    }
    assert_eq!(ask("history", r#"{"record": "nothing"}"#).0, 400);
    assert_eq!(ask("history", "{}").0, 400);
    let (_, studio_state) = studio.handle("GET", "/api/state", "");
    assert_eq!((at(&studio_state, &["can_undo"]), at(&studio_state, &["doc"])), (&Value::Bool(false), &doc()), "the inspector's endpoints do not edit the project");
    assert_eq!(on_disk(), before, "nor its file");

    // ---- none of it changed the record.
    assert_eq!(record, untouched);
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "the record's file is as it was written");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-04.T2: "The inspector can compare two recorded runs and identify their first available differing causal event
/// or state transition." Two recorded runs are compared by the session's own comparison of their recordings
/// (NEXUS's `DivergenceReport`): identical runs are identical; runs that differ by an input name that input, the
/// first state transition that differs (the tick, the component and both hashes, which are the records' own
/// frontier hashes) and the first differing causal event as each record's history has it, in the world's journal
/// and in the narrative's; a run and the run carried on from one of its checkpoints are compared from that
/// checkpoint. The command line and the page give the same comparison.
#[test]
fn inspector_compares_two_runs_and_reports_first_diverging_causal_event() {
    let dir = project("compare");
    let (b, spec, record) = recorded("{}");
    let with = |change: &dyn Fn(&mut Value)| {
        let mut other = spec.clone();
        change(&mut other);
        scribe::living::record(&b, &b.composed, &other, &Value::map([])).unwrap()
    };
    let hash_at = |r: &Value, tick: i64, component: &str| text(at(list(r, "frontiers").iter().find(|f| int(f, "tick") == tick).unwrap(), &["hashes"]), component).to_string();

    // ---- the same run twice: nothing differs.
    let (_, _, again) = recorded("{}");
    let same = inspect::compare(&record, &again).unwrap();
    assert_eq!((at(&same, &["identical"]), at(&same, &["first"]), at(&same, &["first_differing_input"]), at(&same, &["divergence"]), at(&same, &["transition"]), at(&same, &["event"])), (&Value::Bool(true), &Value::Null, &Value::Null, &Value::Null, &Value::Null, &Value::Null));
    assert_eq!((int(&same, "compared_from"), int(&same, "compared_ticks"), at(&same, &["ticks"])), (1, 7, &q(r#"{"expected": 7, "actual": 7}"#)));
    assert_eq!((text(at(&same, &["expected"]), "id"), text(at(&same, &["actual"]), "id")), (text(&record, "id"), text(&record, "id")));

    // ---- one more step in the other run: a relief at tick 5. The input, the state transition and the causal event.
    let relieved = with(&|s| {
        let mut steps = list(s, "steps").to_vec();
        steps.push(q(r#"{"tick": 5, "command": "core:emit", "params": {"event_type": "example:relief"}}"#));
        set(s, &["steps"], Value::List(steps));
    });
    let relief = inspect::history(&relieved, &q(r#"{"type": "example:relief"}"#)).unwrap();
    assert_eq!((rows(&relief).len(), int(&rows(&relief)[0], "tick")), (1, 5));
    assert_eq!(int(&inspect::history(&record, &q(r#"{"type": "example:relief"}"#)).unwrap(), "matched"), 0);
    let found = inspect::compare(&record, &relieved).unwrap();
    assert_eq!((at(&found, &["identical"]), text(&found, "first")), (&Value::Bool(false), "input"));
    let input = at(&found, &["first_differing_input"]);
    assert_eq!((text(input, "kind"), text(input, "call"), int(input, "tick"), at(input, &["expected"]), at(input, &["actual", "command", "params"])), ("call", "submit", 5, &Value::Null, &q(r#"{"event_type": "example:relief"}"#)), "the first input one run was given and the other was not");
    // NEXUS's divergence report: the first tick and component whose canonical hash differs, with both hashes: the
    // hashes the two records hold for that frontier, and no earlier frontier differs.
    let divergence = at(&found, &["divergence"]);
    assert_eq!((int(divergence, "tick"), text(divergence, "component"), text(divergence, "expected"), text(divergence, "actual")), (5, "world", hash_at(&record, 5, "world").as_str(), hash_at(&relieved, 5, "world").as_str()));
    assert_ne!(hash_at(&record, 5, "world"), hash_at(&relieved, 5, "world"));
    assert!((1..5).all(|t| ["world", "agency", "narrative"].iter().all(|c| hash_at(&record, t, c) == hash_at(&relieved, t, c))), "no frontier before it differs");
    assert_eq!(text(divergence, "first_differing_event"), text(&rows(&relief)[0], "id"));
    assert_eq!((at(divergence, &["frontier", "expected"]), at(divergence, &["frontier", "actual"])), (at(&list(&record, "frontiers")[4], &["world"]), at(&list(&relieved, "frontiers")[4], &["world"])));
    assert_eq!(at(&found, &["transition"]), &Value::map([("tick", 5.into()), ("component", "world".into()), ("expected", hash_at(&record, 5, "world").as_str().into()), ("actual", hash_at(&relieved, 5, "world").as_str().into())]));
    // The first differing causal event, as each record's own history has it.
    assert_eq!(at(&found, &["event"]), &Value::map([("component", "world".into()), ("tick", 5.into()), ("expected", Value::Null), ("actual", rows(&relief)[0].clone())]));
    // The other way round, the event is the expected run's.
    let back = inspect::compare(&relieved, &record).unwrap();
    assert_eq!((at(&back, &["event", "expected"]), at(&back, &["event", "actual"]), text(at(&back, &["transition"]), "expected")), (&rows(&relief)[0], &Value::Null, hash_at(&relieved, 5, "world").as_str()));
    assert_eq!((at(&back, &["first_differing_input", "actual"]), int(at(&back, &["first_differing_input"]), "tick")), (&Value::Null, 5));

    // ---- a host that refuses the narrative's request: the first differing event is in the narrative's journal.
    let refused = with(&|s| set(s, &["host"], q(r#"{"requests": "fail"}"#)));
    let found = inspect::compare(&record, &refused).unwrap();
    assert_eq!((text(at(&found, &["first_differing_input"]), "call"), at(&found, &["first_differing_input", "expected", "ok"]), at(&found, &["first_differing_input", "actual", "ok"]), at(&found, &["first_differing_input", "actual", "id"])), ("report_outcome", &Value::Bool(true), &Value::Bool(false), &Value::from("request:6")));
    let acknowledged = inspect::history(&record, &q(r#"{"type": "disclosure.acknowledged"}"#)).unwrap();
    assert_eq!((text(at(&found, &["transition"]), "component"), text(at(&found, &["event"]), "component"), at(&found, &["event", "expected"]), text(at(&found, &["divergence"]), "first_differing_event")), ("narrative", "narrative", &rows(&acknowledged)[0], "cng:event:7"));
    let tick = int(at(&found, &["transition"]), "tick");
    assert_eq!((text(at(&found, &["transition"]), "expected"), text(at(&found, &["transition"]), "actual")), (hash_at(&record, tick, "narrative").as_str(), hash_at(&refused, tick, "narrative").as_str()));
    assert_eq!(hash_at(&record, tick, "world"), hash_at(&refused, tick, "world"), "the world is the same there: the narrative is where the runs part");
    assert_ne!(at(&found, &["event", "actual"]), at(&found, &["event", "expected"]));

    // ---- another seed: the input is the seed, and the state differs from the start.
    let seeded = scribe::living::record(&b, &b.composed, &spec, &q(r#"{"seed": 4}"#)).unwrap();
    let found = inspect::compare(&record, &seeded).unwrap();
    assert_eq!(at(&found, &["first_differing_input"]), &q(r#"{"kind": "seed", "tick": 1, "expected": 3, "actual": 4}"#));
    assert_eq!((int(at(&found, &["transition"]), "tick"), text(at(&found, &["transition"]), "expected"), text(at(&found, &["transition"]), "actual")), (1, hash_at(&record, 1, "world").as_str(), hash_at(&seeded, 1, "world").as_str()));
    assert_eq!((at(&found, &["identical"]), at(&found, &["event"])), (&Value::Bool(false), &Value::Null), "no event differs where the starting states already do");
    // A longer run of the same course: identical over the ticks both hold.
    let longer = with(&|s| set(s, &["until"], 9.into()));
    let found = inspect::compare(&record, &longer).unwrap();
    assert_eq!((at(&found, &["identical"]), int(&found, "compared_ticks"), at(&found, &["ticks"])), (&Value::Bool(true), 7, &q(r#"{"expected": 7, "actual": 9}"#)));

    // ---- a run and the run carried on from its checkpoint: compared from the checkpoint.
    let unchanged = inspect::branch(&record, 4, &Value::Null).unwrap();
    let found = inspect::compare(&record, &unchanged).unwrap();
    assert_eq!((at(&found, &["identical"]), int(&found, "compared_from"), int(&found, "compared_ticks"), at(&found, &["ticks"])), (&Value::Bool(true), 4, 4, &q(r#"{"expected": 4, "actual": 4}"#)));
    let changed = inspect::branch(&record, 4, &q(&format!(r#"{{"steps": [{RELIEF}]}}"#))).unwrap();
    let relief = inspect::history(&changed, &q(r#"{"type": "example:relief"}"#)).unwrap();
    for (found, origin_is) in [(inspect::compare(&record, &changed).unwrap(), "expected"), (inspect::compare(&changed, &record).unwrap(), "actual")] {
        let other = if origin_is == "expected" { "actual" } else { "expected" };
        assert_eq!((at(&found, &["identical"]), text(&found, "first"), int(&found, "compared_from")), (&Value::Bool(false), "input", 4));
        assert_eq!((text(at(&found, &["first_differing_input"]), "call"), int(at(&found, &["first_differing_input"]), "tick"), at(&found, &["first_differing_input", origin_is])), ("submit", 6, &Value::Null), "the step the branch was given, not its start from a checkpoint");
        assert_eq!((int(at(&found, &["transition"]), "tick"), text(at(&found, &["transition"]), "component"), text(at(&found, &["transition"]), origin_is), text(at(&found, &["transition"]), other)), (6, "world", hash_at(&record, 6, "world").as_str(), hash_at(&changed, 6, "world").as_str()));
        assert_eq!((at(&found, &["event", origin_is]), at(&found, &["event", other])), (&Value::Null, &rows(&relief)[0]));
    }
    // Two runs that share no frontier to compare from, and a record that does not hold the course it was carried on
    // from, are refused.
    let (early, late) = (inspect::branch(&record, 2, &Value::Null).unwrap(), inspect::branch(&record, 5, &Value::Null).unwrap());
    let not = inspect::compare(&early, &late).unwrap_err();
    assert_eq!((text(&not, "code"), int(&not, "expected_from"), int(&not, "actual_from")), ("NOT_COMPARABLE", 2, 5));
    assert_eq!(at(&inspect::compare(&early, &inspect::branch(&record, 2, &q(r#"{"until": 9}"#)).unwrap()).unwrap(), &["identical"]), &Value::Bool(true), "two runs carried on from the same checkpoint share it");
    let mut wrong = record.clone();
    set(&mut wrong, &["frontiers", "6", "hashes", "world"], "0000".into());
    let refused_code = inspect::compare(&wrong, &changed).unwrap_err();
    assert_eq!((text(&refused_code, "code"), int(&refused_code, "checkpoint"), int(&refused_code, "tick")), ("FRONTIER_NOT_REPRODUCED", 4, 7), "{refused_code:?}");
    assert_eq!(refusal_code(inspect::compare(&record, &q(r#"{"format": "scribe.project"}"#))), "NOT_A_RECORD");

    // ---- the command line and the page give the same comparison.
    let found = inspect::compare(&record, &relieved).unwrap();
    let (fa, fb) = (dir.join("a.json"), dir.join("b.json"));
    std::fs::write(&fa, json::encode(&record)).unwrap();
    std::fs::write(&fb, json::encode(&relieved)).unwrap();
    let (a, bfile) = (fa.to_str().unwrap(), fb.to_str().unwrap());
    let (code, out, err) = scribe_cli(&["inspect", a, "compare", bfile, "--json"]);
    assert_eq!((code, q(&out)), (Some(1), found.clone()), "two runs that differ: exit 1. {err}");
    let (code, out, _) = scribe_cli(&["inspect", a, "compare", bfile]);
    assert_eq!(code, Some(1));
    for line in ["compared from tick 1: 7 tick(s) of 7 and 7", "first differing input: call before tick 5 (submit)", "first differing state transition: tick 5 component world", &format!("expected {}", hash_at(&record, 5, "world")), "first differing causal event (world):", "expected no such event", "world     example:relief event:16", "the input differs first"] {
        assert!(out.contains(line), "the comparison says {line:?}:\n{out}");
    }
    let (code, out, _) = scribe_cli(&["inspect", a, "compare", a]);
    assert!(code == Some(0) && out.contains("identical: no input and no state differs"), "{out}");
    let (code, _, err) = scribe_cli(&["inspect", a, "compare"]);
    assert!(code == Some(2) && err.contains("missing the other record"), "{err}");
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let (status, made) = studio.handle("POST", "/api/inspect/record", r#"{"run_id": "run:inspected"}"#);
    assert_eq!((status, text(&made, "record")), (200, text(&record, "id")));
    assert_eq!(studio.handle("POST", "/api/inspect/compare", &json::encode(&Value::map([("a", text(&record, "id").into()), ("b", relieved.clone())]))), (200, found));
    let (status, refused) = studio.handle("POST", "/api/inspect/compare", &json::encode(&Value::map([("a", early.clone()), ("b", late.clone())])));
    assert_eq!((status, text(at(&refused, &["refusal"]), "code")), (400, "NOT_COMPARABLE"));
    assert_eq!(studio.handle("POST", "/api/inspect/compare", r#"{"a": "nothing", "b": "nothing"}"#).0, 400);
    assert_eq!(std::fs::read(&fa).unwrap(), json::encode(&record).into_bytes(), "comparing writes neither record");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-04.T3: "A selected valid checkpoint can start a separate session without modifying the original record." A
/// checkpoint of a recorded run starts a session of its own, with the engines alone and through the inspector, which
/// carries the run on in it as stated or changed; the carried-on run has a record of its own that names where it came
/// from, begins with the original's history, and can be inspected and carried on again. The original record, its
/// checkpoint and its file are as they were. A tick without a checkpoint, a checkpoint that does not load and one
/// that loads to another state than the record holds are refused, and nothing is started or written.
#[test]
fn selected_checkpoint_starts_separate_session_without_modifying_original() {
    let dir = project("branch");
    let d = dir.to_str().unwrap();
    let (fa, fb, fsteps) = (dir.join("a.json"), dir.join("b.json"), dir.join("steps.json"));
    let (a, bfile) = (fa.to_str().unwrap(), fb.to_str().unwrap());
    let (code, out, err) = scribe_cli(&["run", d, "run:inspected", "--record", a]);
    assert_eq!(code, Some(0), "{out}{err}");
    let bytes = std::fs::read(&fa).unwrap();
    let record = q(&String::from_utf8(bytes.clone()).unwrap());
    let untouched = record.clone();
    let checkpoint = list(&record, "checkpoints")[3].clone();
    assert_eq!(int(&checkpoint, "tick"), 4);
    let frontiers = |r: &Value| list(r, "frontiers").to_vec();
    let hash_at = |r: &Value, tick: i64, component: &str| text(at(list(r, "frontiers").iter().find(|f| int(f, "tick") == tick).unwrap(), &["hashes"]), component).to_string();

    // ---- the checkpoint is the session's own save: the host's session loads it with the engines alone, from the
    // packages the record carries, and stands at the recorded frontier.
    let alone = dir.join("alone");
    std::fs::create_dir_all(&alone).unwrap();
    for (name, value) in at(&record, &["export", "files"]).as_map().unwrap() {
        std::fs::write(alone.join(name), json::encode(value)).unwrap();
    }
    let (mut session, loaded) = blackaxiom_host::Session::load(alone.to_str().unwrap(), text(&record, "world_id"), at(&checkpoint, &["block"]), None, false).unwrap();
    assert_eq!((session.tick(), &session.state_hashes(), list(&loaded, "mismatched").len()), (4, at(&checkpoint, &["hashes"]), 0));
    assert!(!session.is_recording(), "a session of its own: it is not the recorded run's");
    session.submit(&q(r#"{"id": "test:relief", "type": "core:emit", "params": {"event_type": "example:relief"}}"#)).unwrap();
    session.step_tick(5, blackaxiom_host::DEFAULT_BUDGET as usize).unwrap();
    assert_eq!(session.tick(), 5);
    assert_ne!(text(&session.state_hashes(), "world"), hash_at(&record, 5, "world"), "it went its own way");
    assert_eq!(record, untouched, "and the record is as it was");

    // ---- the run carried on from the checkpoint as stated: the same course, in a record of its own.
    let unchanged = inspect::branch(&record, 4, &Value::Null).unwrap();
    assert_eq!(record, untouched);
    assert_ne!(text(&unchanged, "id"), text(&record, "id"));
    assert_eq!(at(&unchanged, &["branched_from"]), &Value::map([("record", text(&record, "id").into()), ("run", "run:inspected".into()), ("tick", 4.into()), ("hashes", at(&checkpoint, &["hashes"]).clone()), ("changes", Value::map([]))]));
    // The same frontiers and the same report, but for the ids of the agency's own journal: it is not in the agency's
    // checkpoint, so a loaded agency numbers its entries afresh.
    let unnumbered = |report: &Value| {
        let mut r = report.clone();
        let decisions = list(report, "decisions").iter().map(|d| Value::Map(d.as_map().unwrap().iter().filter(|(k, _)| k.as_str() != "event").map(|(k, v)| (k.clone(), v.clone())).collect())).collect();
        set(&mut r, &["decisions"], Value::List(decisions));
        r
    };
    assert_eq!((frontiers(&unchanged), unnumbered(at(&unchanged, &["report"])), at(&unchanged, &["spec"])), (frontiers(&record), unnumbered(at(&record, &["report"])), at(&record, &["spec"])), "the same frontiers and the same report");
    assert_eq!(list(at(&unchanged, &["report"]), "decisions")[..11], list(at(&record, &["report"]), "decisions")[..11], "what the agency recorded before the checkpoint is the original's, ids and all");
    assert_ne!(at(&unchanged, &["recording"]), at(&record, &["recording"]), "its session recording is its own, from the checkpoint");
    for key in ["manifest", "export", "world_id", "graphs", "host", "checkpoint_every"] {
        assert_eq!(unchanged.get(key), record.get(key), "{key}");
    }
    let upto = |r: &Value, tick: i64| list(r, "events").iter().filter(|x| int(x, "tick") <= tick).cloned().collect::<Vec<_>>();
    assert_eq!((upto(&unchanged, 4), upto(&unchanged, 4).len()), (upto(&record, 4), 38), "its history begins with the original's");
    assert_eq!(list(&unchanged, "events").len(), 47);
    assert_eq!(list(&unchanged, "checkpoints")[..4], list(&record, "checkpoints")[..4]);
    assert_eq!(list(&unchanged, "checkpoints").iter().map(|c| (int(c, "tick"), at(c, &["hashes"]).clone())).collect::<Vec<_>>(), list(&record, "checkpoints").iter().map(|c| (int(c, "tick"), at(c, &["hashes"]).clone())).collect::<Vec<_>>());
    // From every checkpoint the run has, the first and the last among them.
    for tick in [1, 2, 3, 5, 6, 7, 8] {
        let again = inspect::branch(&record, tick, &Value::Null).unwrap();
        assert_eq!((frontiers(&again), at(&again, &["report", "expectations"]), list(&again, "events").len(), int(at(&again, &["branched_from"]), "tick")), (frontiers(&record), at(&record, &["report", "expectations"]), 47, tick), "from tick {tick}");
    }

    // ---- the run carried on with another step: it parts from the original where the step is, and only there.
    let changes = q(&format!(r#"{{"steps": [{RELIEF}]}}"#));
    let branch = inspect::branch(&record, 4, &changes).unwrap();
    assert_eq!(record, untouched);
    assert_eq!((at(&branch, &["branched_from", "changes"]), text(at(&branch, &["branched_from"]), "record")), (&changes, text(&record, "id")));
    assert_eq!(at(&branch, &["spec", "steps"]), &Value::List(vec![list(at(&record, &["spec"]), "steps")[0].clone(), q(RELIEF)]), "the steps up to the checkpoint happened; the branch's follow");
    assert_eq!(frontiers(&branch)[..5], frontiers(&record)[..5], "the same up to tick 5");
    assert!((6..=8).all(|t| hash_at(&branch, t, "world") != hash_at(&record, t, "world")), "another world from tick 6");
    let relief = inspect::history(&branch, &q(r#"{"type": "example:relief"}"#)).unwrap();
    assert_eq!(list(&relief, "events").iter().map(|r| (int(r, "tick"), text(r, "correlation"))).collect::<Vec<_>>(), [(6, "living:step:2")]);
    assert_eq!(int(&inspect::history(&record, &q(r#"{"type": "example:relief"}"#)).unwrap(), "matched"), 0);
    assert_eq!(list(&inspect::history(&branch, &q(r#"{"component": "host", "type": "submit"}"#)).unwrap(), "events").iter().map(|r| (int(r, "tick"), text(r, "id"))).collect::<Vec<_>>(), [(2, "living:step:1"), (6, "living:step:2")]);
    assert_eq!(upto(&branch, 5), upto(&unchanged, 5));
    // Its report is of the whole run: what happened before the checkpoint counts.
    let expectations = list(at(&branch, &["report"]), "expectations");
    assert_eq!(expectations.iter().map(|e| (text(e, "id"), e.get("passed") == Some(&Value::Bool(true)), json::encode(at(e, &["observed"])))).collect::<Vec<_>>(), [("seized", true, "true".to_string()), ("alarm_once", true, "1".to_string()), ("no_relief", true, "0".to_string())]);
    assert_eq!(list(at(&branch, &["report"]), "ticks").iter().map(|t| int(t, "tick")).collect::<Vec<_>>(), (2..=8).collect::<Vec<_>>());
    assert_eq!(list(at(&branch, &["report"]), "ticks")[..3], list(at(&record, &["report"]), "ticks")[..3]);
    // What the branch expects of its own end.
    let expecting = inspect::branch(&record, 4, &q(&format!(r#"{{"steps": [{RELIEF}], "expect": [{{"id": "relieved", "kind": "event_count", "event_type": "example:relief", "min": 1, "max": 1}}, {{"id": "no_alarm", "kind": "event_count", "event_type": "example:alarm", "max": 0}}]}}"#))).unwrap();
    assert_eq!(list(at(&expecting, &["report"]), "expectations").iter().map(|e| (text(e, "id"), e.get("passed") == Some(&Value::Bool(true)))).collect::<Vec<_>>(), [("relieved", true), ("no_alarm", false)]);
    assert_eq!(at(&expecting, &["report", "expectations", "1", "failure", "trace", "0", "world_event"]), &Value::from("event:15"), "a failure is traced to an event from before the checkpoint");
    // The branch is a record like any other: its state is read, it is compared, and it is carried on again.
    assert_eq!(at(&inspect::state_at(&branch, 3, &[]).unwrap(), &["state"]), at(&inspect::state_at(&record, 3, &[]).unwrap(), &["state"]));
    assert!(inspect::state_at(&branch, 7, &[q(r#"{"kind": "attribute", "entity": "store:1", "key": "guarded"}"#)]).is_ok());
    // The agency keeps its decision journal in its checkpoint and goes on numbering it after a load (ANIMUS 5508e01),
    // so the branch's agency rows, from before the checkpoint at tick 4 and after it, each have an id of their own,
    // and an id names the same row as its number in the history.
    let agency: Vec<&Value> = list(&branch, "events").iter().filter(|r| text(r, "component") == "agency").collect();
    assert!(agency.iter().any(|r| int(r, "tick") <= 4) && agency.iter().any(|r| int(r, "tick") > 4), "{agency:?}");
    let ids: BTreeSet<&str> = agency.iter().map(|r| text(r, "id")).collect();
    assert_eq!(ids.len(), agency.len(), "no agency id twice in a branch");
    for id in ["animus:ev:1", text(agency.last().unwrap(), "id")] {
        let seq = int(agency.iter().find(|r| text(r, "id") == id).unwrap(), "seq");
        assert_eq!(inspect::lineage(&branch, &q(&format!(r#"{{"event": "{id}"}}"#))).unwrap(), inspect::lineage(&branch, &q(&format!(r#"{{"seq": {seq}}}"#))).unwrap(), "{id}");
    }
    let further = inspect::branch(&branch, 7, &q(r#"{"until": 9}"#)).unwrap();
    assert_eq!((text(at(&further, &["branched_from"]), "record"), int(at(&further, &["branched_from"]), "tick"), at(&inspect::summary(&further).unwrap(), &["ticks"])), (text(&branch, "id"), 7, &q(r#"{"from": 1, "to": 10}"#)));
    assert_eq!(frontiers(&further)[..8], frontiers(&branch)[..]);
    assert_eq!(at(&inspect::compare(&branch, &further).unwrap(), &["identical"]), &Value::Bool(true));
    // A branch may stop where it starts.
    let stopped = inspect::branch(&record, 4, &q(r#"{"until": 3}"#)).unwrap();
    assert_eq!((at(&inspect::summary(&stopped).unwrap(), &["ticks"]), frontiers(&stopped)), (&q(r#"{"from": 1, "to": 4}"#), frontiers(&record)[..4].to_vec()));

    // ---- a checkpoint in the middle of what the stand-in host is doing. At tick 2 it has submitted the world's
    // command for the claimed actor's intent and has not yet reported the outcome: the run carried on from there
    // reports it, as the original did.
    let in_hand = played("{}");
    let middle = at(&list(&in_hand, "checkpoints")[1], &["stand"]);
    assert_eq!((int(&list(&in_hand, "checkpoints")[1], "tick"), text(at(middle, &["awaiting", "0"]), "intent"), at(middle, &["awaiting", "0", "commands"]), at(middle, &["settled"])), (2, "intent.1", &q(r#"["living:host:intent.1:0"]"#), &Value::map([])));
    let outcome_of = |r: &Value, actor: &str| list(at(r, &["report", "telemetry"]), "records").iter().find(|x| text(x, "actor") == actor).map(|x| (x.get("ok") == Some(&Value::Bool(true)), text(x, "code").to_string(), int(x, "completed_tick")));
    assert_eq!(outcome_of(&in_hand, "agent:a"), Some((true, "OK".to_string(), 3)));
    for tick in [1, 2, 3] {
        let on = inspect::branch(&in_hand, tick, &Value::Null).unwrap();
        assert_eq!((frontiers(&on), at(&on, &["report", "telemetry"]), at(&on, &["report", "ticks"])), (frontiers(&in_hand), at(&in_hand, &["report", "telemetry"]), at(&in_hand, &["report", "ticks"])), "from tick {tick}");
        assert_eq!(inspect::history(&on, &q(r#"{"component": ["host", "world"]}"#)).unwrap(), inspect::history(&in_hand, &q(r#"{"component": ["host", "world"]}"#)).unwrap());
    }
    assert_eq!(text(at(&in_hand, &["report", "ticks", "0", "intents"]).as_list().unwrap().iter().find(|i| text(i, "actor") == "agent:a").unwrap(), "status"), "committed");
    // A run carried on that stops before the outcome is reported says the intent is pending: what became of it in
    // the original, later, is the original's to say.
    let status_of = |r: &Value| text(at(r, &["report", "ticks", "0", "intents"]).as_list().unwrap().iter().find(|i| text(i, "actor") == "agent:a").unwrap(), "status").to_string();
    let stopped_in_hand = inspect::branch(&in_hand, 2, &q(r#"{"until": 1}"#)).unwrap();
    assert_eq!((status_of(&stopped_in_hand), outcome_of(&stopped_in_hand, "agent:a"), status_of(&in_hand)), ("pending".to_string(), None, "committed".to_string()));
    // The state between the two is recovered across them where the checkpoints are sparse.
    let guarded = [q(r#"{"kind": "attribute", "entity": "store:1", "key": "guarded"}"#)];
    let sparse_in_hand = played(r#"{"checkpoint_every": 3}"#);
    for (tick, value) in [(2, false), (3, true)] {
        let s = inspect::state_at(&sparse_in_hand, tick, &guarded).unwrap();
        assert_eq!((at(&s, &["recovered_from", "checkpoint"]), at(&s, &["state", "answers", "0", "value"]), at(&s, &["state"])), (&Value::Int(1), &Value::Bool(value), at(&inspect::state_at(&in_hand, tick, &guarded).unwrap(), &["state"])));
    }
    // Another host policy from the start refuses the action; from tick 2 the host has already acted, and the outcome
    // it was waiting for is reported as it was.
    let refusing = q(r#"{"host": {"actions": {"action:seize": {"ok": false, "code": "BUSY"}}}}"#);
    let (from_start, from_middle) = (inspect::branch(&in_hand, 1, &refusing).unwrap(), inspect::branch(&in_hand, 2, &refusing).unwrap());
    assert_eq!(outcome_of(&from_start, "agent:a").map(|(ok, code, _)| (ok, code)), Some((false, "BUSY".to_string())));
    assert_eq!(outcome_of(&from_middle, "agent:a"), Some((true, "OK".to_string(), 3)));
    assert_eq!((at(&inspect::state_at(&from_start, 8, &guarded).unwrap(), &["state", "answers", "0", "value"]), at(&inspect::state_at(&from_middle, 8, &guarded).unwrap(), &["state", "answers", "0", "value"])), (&Value::Bool(false), &Value::Bool(true)));

    // ---- a run whose host declares who becomes an actor: the example's brawl, in which a witness is promoted. A
    // session's save does not carry the host's declarations, so a run carried on is given them again: carried on
    // from before the brawl it promotes the same witness, and from any checkpoint it stands where the original stood.
    let example = Project::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join("alife")).unwrap();
    let eb = example.build();
    assert_eq!(eb.errors(), 0, "{:?}", eb.diagnostics());
    let brawl_spec = list(&eb.composed, "living_runs").iter().find(|r| text(r, "id") == "run:brawl").cloned().unwrap();
    let brawl = scribe::living::record(&eb, &eb.composed, &brawl_spec, &Value::map([])).unwrap();
    assert_eq!(at(&brawl, &["report"]), &scribe::living::run(&eb, &eb.composed, &brawl_spec).unwrap(), "recording the example's run does not change it");
    let promoted = |r: &Value| list(at(r, &["report"]), "ticks").iter().flat_map(|t| list(t, "promoted").iter().map(move |p| (int(t, "tick"), text(p, "rule").to_string(), text(p, "actor").to_string()))).collect::<Vec<_>>();
    assert_eq!(promoted(&brawl).iter().map(|(_, rule, actor)| (rule.as_str(), actor.as_str())).collect::<Vec<_>>(), [("promotion:witness", "agent:dee")]);
    let promoted_at = promoted(&brawl)[0].0;
    assert!(promoted_at >= 3, "the brawl is at tick 3: {promoted_at}");
    assert_eq!(list(at(&brawl, &["host"]), "promotions").iter().map(|p| text(p, "id")).collect::<Vec<_>>(), ["promotion:witness"], "the record keeps what the host declared");
    let brawl_ticks: Vec<i64> = list(&brawl, "checkpoints").iter().map(|c| int(c, "tick")).collect();
    assert!(brawl_ticks.len() >= 5 && brawl_ticks[0] < promoted_at && *brawl_ticks.last().unwrap() > promoted_at, "{brawl_ticks:?}");
    for tick in &brawl_ticks {
        let on = inspect::branch(&brawl, *tick, &Value::Null).unwrap();
        assert_eq!((promoted(&on), frontiers(&on), at(&on, &["report", "actors"]), at(&on, &["report", "expectations"])), (promoted(&brawl), frontiers(&brawl), at(&brawl, &["report", "actors"]), at(&brawl, &["report", "expectations"])), "from tick {tick}");
    }
    // The state after the promotion, recovered by stepping across it from a checkpoint before it.
    let sparse_brawl = scribe::living::record(&eb, &eb.composed, &brawl_spec, &q(r#"{"checkpoint_every": 50}"#)).unwrap();
    assert_eq!(list(&sparse_brawl, "checkpoints").len(), 2, "the start and the end");
    let after = inspect::state_at(&sparse_brawl, promoted_at, &[]).unwrap();
    assert_eq!((at(&after, &["recovered_from", "checkpoint"]), at(&after, &["state"])), (&Value::Int(brawl_ticks[0]), at(&inspect::state_at(&brawl, promoted_at, &[]).unwrap(), &["state"])));
    assert!(list(at(&after, &["state"]), "actors").iter().any(|a| text(a, "actor") == "agent:dee"), "the promoted witness is an actor at that frontier");
    assert!(!list(at(&inspect::state_at(&sparse_brawl, brawl_ticks[0], &[]).unwrap(), &["state"]), "actors").iter().any(|a| text(a, "actor") == "agent:dee"), "and is not one before the brawl");

    // ---- what is not a valid checkpoint starts nothing.
    let none = inspect::branch(&record, 99, &Value::Null).unwrap_err();
    assert_eq!((text(&none, "code"), at(&none, &["checkpoints"])), ("NO_CHECKPOINT", &q("[1, 2, 3, 4, 5, 6, 7, 8]")));
    let (_, _, sparse) = recorded(r#"{"checkpoint_every": 3}"#);
    let none = inspect::branch(&sparse, 2, &Value::Null).unwrap_err();
    assert_eq!((text(&none, "code"), at(&none, &["checkpoints"])), ("NO_CHECKPOINT", &q("[1, 4, 7, 8]")), "a frontier without a checkpoint is read, not branched from");
    assert_eq!(list(&inspect::branch(&sparse, 4, &Value::Null).unwrap(), "checkpoints").iter().map(|c| int(c, "tick")).collect::<Vec<_>>(), [1, 4, 7, 8], "a branch keeps the record's cadence");
    // A checkpoint that says it stood elsewhere, one that does not load, and another tick's save in its place.
    let mut wrong = record.clone();
    set(&mut wrong, &["checkpoints", "3", "hashes", "world"], "0000".into());
    assert_eq!(refusal_code(inspect::branch(&wrong, 4, &Value::Null)), "CHECKPOINT_INVALID");
    let mut wrong = record.clone();
    let encoded = text(at(&checkpoint, &["block"]), "checkpoint");
    set(&mut wrong, &["checkpoints", "3", "block", "checkpoint"], format!("{}0000{}", &encoded[..encoded.len() / 2], &encoded[encoded.len() / 2 + 4..]).as_str().into());
    let refused = inspect::branch(&wrong, 4, &Value::Null).unwrap_err();
    assert!(text(&refused, "code") == "CHECKPOINT_INVALID" && text(&refused, "message").contains("does not load"), "{refused:?}");
    let mut wrong = record.clone();
    set(&mut wrong, &["checkpoints", "3", "block"], at(&list(&record, "checkpoints")[2], &["block"]).clone());
    let refused = inspect::branch(&wrong, 4, &Value::Null).unwrap_err();
    assert!(text(&refused, "code") == "CHECKPOINT_INVALID" && text(&refused, "message").contains("another state"), "{refused:?}");
    assert!(inspect::branch(&wrong, 3, &Value::Null).is_ok(), "the other checkpoints of that record are still valid");
    let mut wrong = record.clone();
    set(&mut wrong, &["export", "files"], Value::map([]));
    assert_eq!(refusal_code(inspect::branch(&wrong, 4, &Value::Null)), "RUN_FAILED");
    // What a branch may change, and when.
    for (changes, code) in [
        (format!(r#"{{"steps": [{}]}}"#, RELIEF.replace("6", "4")), "STEP_BEFORE_CHECKPOINT"),
        (r#"{"steps": [{"command": "core:emit"}]}"#.to_string(), "STEP_BEFORE_CHECKPOINT"),
        (r#"{"steps": "relief"}"#.to_string(), "UNSUPPORTED_CHANGE"),
        (r#"{"until": 2}"#.to_string(), "UNSUPPORTED_CHANGE"),
        (r#"{"seed": 9}"#.to_string(), "UNSUPPORTED_CHANGE"),
        (r#"{"graphs": []}"#.to_string(), "UNSUPPORTED_CHANGE"),
        (r#"[1]"#.to_string(), "UNSUPPORTED_CHANGE"),
    ] {
        assert_eq!(refusal_code(inspect::branch(&record, 4, &q(&changes))), code, "{changes}");
    }
    assert_eq!(record, untouched);

    // ---- the command line: the branch is written to a file of its own; the original's file is as it was.
    std::fs::write(&fsteps, format!("[{RELIEF}]")).unwrap();
    let (code, out, err) = scribe_cli(&["inspect", a, "branch", "--tick", "4", "--out", bfile, "--steps", fsteps.to_str().unwrap()]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(q(&std::fs::read_to_string(&fb).unwrap()), branch, "the branch the command line wrote is the library's");
    for line in [format!("carried on from the checkpoint at tick 4 of record {}", &text(&record, "id")[..12]), "ticks 1 to 8".to_string(), format!("saved {bfile}; {a} is as it was")] {
        assert!(out.contains(&line), "{line:?}:\n{out}");
    }
    assert_eq!(std::fs::read(&fa).unwrap(), bytes, "the original record's file is as it was written");
    let (code, out, _) = scribe_cli(&["inspect", a, "compare", bfile]);
    assert!(code == Some(1) && out.contains("compared from tick 4") && out.contains("first differing input: call before tick 6 (submit)"), "{out}");
    let (code, out, err) = scribe_cli(&["inspect", bfile, "branch", "--tick", "7", "--out", dir.join("c.json").to_str().unwrap(), "--until", "9", "--json"]);
    assert_eq!((code, q(&out)), (Some(0), inspect::summary(&further).unwrap()), "{err}");
    // Naming the original as the branch's file, a tick without a checkpoint, a missing file name: nothing is written.
    let missing = dir.join("never.json");
    for (args, says) in [
        (vec!["inspect", a, "branch", "--tick", "4", "--out", a], "the original is left as it is"),
        (vec!["inspect", a, "branch", "--tick", "99", "--out", missing.to_str().unwrap()], "NO_CHECKPOINT"),
        (vec!["inspect", a, "branch", "--tick", "4"], "name the file"),
        (vec!["inspect", a, "branch", "--out", missing.to_str().unwrap()], "name its tick"),
    ] {
        let (code, out, err) = scribe_cli(&args);
        assert_eq!(code, Some(2), "{args:?}: {out}{err}");
        assert!(err.contains(says), "{args:?}: {err}");
    }
    assert!(!missing.exists());
    assert_eq!(std::fs::read(&fa).unwrap(), bytes);

    // ---- the page: the branch is held beside the record it came from, which is as it was.
    let on_disk = || std::fs::read(dir.join("project.json")).unwrap();
    let before = on_disk();
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let mut ask = |path: &str, body: &str| studio.handle("POST", &format!("/api/inspect/{path}"), body);
    let (status, made) = ask("record", r#"{"run_id": "run:inspected"}"#);
    assert_eq!((status, text(&made, "record")), (200, text(&record, "id")));
    let id = text(&record, "id");
    let (status, carried) = ask("branch", &json::encode(&Value::map([("record", id.into()), ("tick", 4.into()), ("changes", changes.clone())])));
    assert_eq!((status, text(&carried, "record"), at(&carried, &["branched_from"]), at(&carried, &["summary"]), at(&carried, &["report"])), (200, text(&branch, "id"), at(&branch, &["branched_from"]), &inspect::summary(&branch).unwrap(), at(&branch, &["report"])));
    assert_eq!(ask("export", &format!(r#"{{"record": "{}"}}"#, text(&branch, "id"))), (200, branch.clone()));
    assert_eq!(ask("export", &format!(r#"{{"record": "{id}"}}"#)), (200, record.clone()), "the record it came from is as it was");
    let (_, listed) = ask("records", "");
    assert_eq!(list(&listed, "records").iter().map(|s| text(s, "id")).collect::<Vec<_>>(), [id, text(&branch, "id")]);
    assert_eq!(ask("compare", &format!(r#"{{"a": "{id}", "b": "{}"}}"#, text(&branch, "id"))), (200, inspect::compare(&record, &branch).unwrap()));
    for (body, code) in [(format!(r#"{{"record": "{id}", "tick": 99}}"#), "NO_CHECKPOINT"), (format!(r#"{{"record": "{id}", "tick": 4, "changes": {{"seed": 1}}}}"#), "UNSUPPORTED_CHANGE")] {
        let (status, refused) = ask("branch", &body);
        assert_eq!((status, text(at(&refused, &["refusal"]), "code")), (400, code), "{refused:?}");
    }
    assert_eq!(ask("branch", &format!(r#"{{"record": "{id}"}}"#)).0, 400);
    assert_eq!(list(&ask("records", "").1, "records").len(), 2, "a refused branch is not held");
    // The studio holds the last twelve records it was given, in memory; the oldest are let go first.
    for seed in 10..22 {
        let (status, made) = ask("record", &format!(r#"{{"run_id": "run:inspected", "seed": {seed}}}"#));
        assert_eq!((status, int(at(&made, &["summary"]), "seed")), (200, seed));
    }
    let held: Vec<String> = list(&ask("records", "").1, "records").iter().map(|s| text(s, "id").to_string()).collect();
    assert_eq!((held.len(), list(&ask("records", "").1, "records").iter().map(|s| int(s, "seed")).collect::<Vec<_>>()), (12, (10..22).collect::<Vec<_>>()));
    assert!(!held.iter().any(|h| h == id || h == text(&branch, "id")), "the two oldest were let go");
    assert_eq!(ask("history", &format!(r#"{{"record": "{id}"}}"#)).0, 400, "a record the studio no longer holds is not read");
    assert_eq!(ask("history", &json::encode(&Value::map([("record", record.clone())]))).0, 200, "it can still be given whole");
    let (_, studio_state) = studio.handle("GET", "/api/state", "");
    assert_eq!((at(&studio_state, &["can_undo"]), on_disk()), (&Value::Bool(false), before), "the project is not edited");
    assert_eq!(std::fs::read(&fa).unwrap(), bytes);
    assert_eq!(record, untouched);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-04.T1 ("A user can inspect a recorded sequence, filter events and recover the associated state at a supported
/// frontier"; README.md:310-325, GEN-06). Proves that:
/// 1. Recording a run whose project sets `perceive_setup: true` (SCRIBE's own `examples/alife` `run:market`) carries
///    `perceive_setup` in `record.host`, so `inspect::state_at(&record, 1, ...)` and CLI `scribe inspect ... state
///    --tick 1` reproduce the tick-1 frontier from the export's beginning (`lineage_from.checkpoint == null`) with
///    non-empty world lineage instead of failing `FRONTIER_NOT_REPRODUCED`;
/// 2. Missing required query fields (`balance` without `resource` or `entity`/`account`, `plan` without `actor`)
///    return `UNSUPPORTED_QUERY` rather than silently answering `0` or `null`.
#[test]
fn inspector_recovers_state_at_tick_1_with_perceive_setup_and_refuses_incomplete_queries() {
    let alife_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/alife");
    let proj = Project::load(&alife_dir).unwrap();
    assert_eq!(proj.doc.get("perceive_setup"), Some(&Value::Bool(true)), "examples/alife sets perceive_setup: true");
    let built = proj.build();
    assert_eq!(built.errors(), 0, "{:?}", built.diagnostics());
    let spec = list(&proj.doc, "living_runs").iter().find(|r| text(r, "id") == "run:market").cloned().expect("run:market in examples/alife");

    let record = scribe::living::record(&built, &built.composed, &spec, &Value::map([])).unwrap();
    assert_eq!(record.get("host").and_then(|h| h.get("perceive_setup")), Some(&Value::Bool(true)), "record.host carries perceive_setup");

    // Tick 1 state recovery: EDICT refuses query_at_frontier on the loaded tick-1 checkpoint, so inspect::state_at
    // falls back to living::rerun from the export's beginning (which must replay perceive_setup identically).
    let queries = vec![
        q(r#"{"kind": "attribute", "entity": "site:north", "key": "trouble"}"#),
        q(r#"{"kind": "attribute", "entity": "individual:gil", "key": "alive"}"#),
    ];
    let st = inspect::state_at(&record, 1, &queries).expect("state_at at tick 1 must reproduce perceive_setup frontier");
    assert_eq!(int(at(&st, &["recovered_from"]), "checkpoint"), 1);
    assert_eq!(st.get("lineage_from"), Some(&q(r#"{"checkpoint": null, "replayed_ticks": 0}"#)), "tick 1 lineage replays from export beginning");
    let answers = list(at(&st, &["state"]), "answers");
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[0].get("value"), Some(&Value::Bool(true)), "site:north.trouble == true: {:?}", answers[0]);
    assert!(!list(&answers[0], "lineage").is_empty(), "world lineage at tick 1 is non-empty for site:north: {:?}", answers[0]);

    // Real CLI path: `scribe run examples/alife run:market --record ...` then `scribe inspect ... state --tick 1`.
    let tmp = std::env::temp_dir().join(format!("scribe-inspector-alife-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rec_file = tmp.join("market.record.json");
    let (code, out, err) = scribe_cli(&["run", alife_dir.to_str().unwrap(), "run:market", "--record", rec_file.to_str().unwrap()]);
    assert_eq!(code, Some(0), "recording run:market failed: {out}{err}");
    let (code, out, err) = scribe_cli(&[
        "inspect",
        rec_file.to_str().unwrap(),
        "state",
        "--tick",
        "1",
        "--attribute",
        "site:north=trouble",
        "--attribute",
        "individual:gil=alive",
        "--json",
    ]);
    assert_eq!(code, Some(0), "CLI inspect state --tick 1 on perceive_setup run must succeed: {out}{err}");
    let cli_st = q(&out);
    assert_eq!(cli_st, st, "CLI inspect state matches library inspect::state_at");

    // Incomplete state queries must be refused UNSUPPORTED_QUERY, never silently answered 0 or null.
    let (_, _, inspected_record) = recorded("{}");
    for bad in [
        r#"{"kind": "balance", "entity": "store:1"}"#,
        r#"{"kind": "balance", "entity": "store:1", "resource": ""}"#,
        r#"{"kind": "balance", "resource": "example:coin"}"#,
        r#"{"kind": "plan"}"#,
        r#"{"kind": "plan", "actor": ""}"#,
    ] {
        let err = inspect::state_at(&inspected_record, 1, &[q(bad)]).unwrap_err();
        assert_eq!(text(&err, "code"), "UNSUPPORTED_QUERY", "incomplete query {bad} must return UNSUPPORTED_QUERY, got {err:?}");
    }

    let _ = std::fs::remove_dir_all(&tmp);
}
