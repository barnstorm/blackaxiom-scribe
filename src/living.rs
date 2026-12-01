//! Living runs: the world, the actors and the narrative running together through the same adapters a game uses
//! (`blackaxiom-link`), so a project can prove what emerges when all three meet. The studio stands in only for the
//! host: it submits the run's own commands, and answers the actors' and the narrative's requests for the host by
//! the run's stated policy.
//!
//! A run in `living_runs`:
//! ```json
//! {"id": "run:x", "until": 8, "graphs": ["graph:id"],
//!  "host": {"intents": "complete", "requests": "complete"},
//!  "steps": [{"tick": 2, "command": "core:emit", "params": {"event_type": "example:x"}}],
//!  "expect": [{"id": "e1", "kind": "event_count", "event_type": "example:y", "min": 1, "max": 1},
//!             {"id": "e2", "kind": "intent_count", "action": "action:z", "status": "failed", "min": 1},
//!             {"id": "e3", "kind": "check", "expr": {...EDICT expression...}},
//!             {"id": "e4", "kind": "condition_met", "condition": "example:lost", "max": 0}]}
//! ```
//! Each tick:
//! 1. The run's steps for that tick are submitted to the world.
//! 2. The narrative routes its requests.
//! 3. The actors and the world step through the actor link.
//! 4. World results return to the narrative.
//! 5. The host's intents and requests are answered by policy.
//!
//! The report lists each tick's events, intents (with their basis), outcomes and narrative requests, then each
//! expectation with pass or fail.

use crate::workspace::{list, text, uses};
use crate::Build;
use edict::rules::Expr;
use link::living::Living;
use nexus::Value;

fn count_ok(e: &Value, n: i64) -> bool {
    e.get("min").and_then(Value::as_int).map_or(true, |m| n >= m) && e.get("max").and_then(Value::as_int).map_or(true, |m| n <= m)
}

/// Runs one living run: the project exported as a bundle (with the run's graphs) and opened in `link::living`, the
/// runtime a game uses, with the studio as the host.
pub fn run(build: &Build, doc: &Value, spec: &Value) -> Result<Value, String> {
    if !uses(doc, "world") {
        return Err("a living run needs the world module".into());
    }
    let until = spec.get("until").and_then(Value::as_int).unwrap_or(1).max(1);
    let graphs: Vec<String> = list(spec, "graphs").iter().filter_map(|g| g.as_str().map(str::to_string)).collect();
    if !graphs.is_empty() && !uses(doc, "narrative") {
        return Err("a living run with graphs needs the narrative module".into());
    }
    let bundle = crate::bundle::export(build, doc, Some(graphs))?;
    let seed = doc.get("project").and_then(|p| p.get("seed")).and_then(Value::as_int).unwrap_or(1).max(0) as u64;
    let mut l = Living::open(&bundle, seed).map_err(|e| e.message)?;

    let host = spec.get("host").cloned().unwrap_or(Value::Null);
    let intents_ok = text(&host, "intents") != "fail";
    let requests_ok = matches!(text(&host, "requests"), "" | "completed" | "complete");
    let mut intent_log: Vec<Value> = Vec::new();
    let mut ticks = Vec::new();
    let mut step_no = 0usize;
    // The world has run its setup by now; a step before the first tick the run steps would never happen.
    let first = l.tick() + 1;
    if let Some(early) = list(spec, "steps").iter().find(|s| s.get("tick").and_then(Value::as_int).map_or(true, |t| t < first)) {
        return Err(format!("a step at tick {} is before the run's first tick, {first} (the world's setup runs at tick 1)", early.get("tick").and_then(Value::as_int).unwrap_or(0)));
    }
    for _ in 0..until {
        let tick = l.tick() + 1;
        for s in list(spec, "steps").iter().filter(|s| s.get("tick").and_then(Value::as_int) == Some(tick)) {
            step_no += 1;
            let cmd = Value::map([
                ("id", format!("living:step:{step_no}").as_str().into()),
                ("type", text(s, "command").into()),
                ("params", s.get("params").cloned().unwrap_or(Value::map([]))),
            ]);
            let r = l.submit(&cmd).map_err(|e| format!("step at tick {tick}: {}", e.message))?;
            if text(&r, "status") == "rejected" {
                return Err(format!("step at tick {tick} ({}) was rejected: {}", text(s, "command"), text(&r, "message")));
            }
        }
        let report = l.step().map_err(|e| e.message)?;
        // The studio is the host: it answers the actors' and the narrative's requests by the run's policy.
        let mut host_done = Vec::new();
        for i in l.host_intents().as_list().unwrap_or(&[]).to_vec() {
            let id = text(&i, "intent_id").to_string();
            l.report_outcome(&id, intents_ok, if intents_ok { "OK" } else { "HOST_REFUSED" }).map_err(|e| e.message)?;
            host_done.push(Value::from(id.as_str()));
        }
        let mut host_requests = Vec::new();
        for r in l.host_requests().as_list().unwrap_or(&[]).to_vec() {
            l.report_outcome(text(&r, "id"), requests_ok, if requests_ok { "OK" } else { "HOST_REFUSED" }).map_err(|e| e.message)?;
            host_requests.push(Value::map([("request", r.get("id").cloned().unwrap_or(Value::Null)), ("type", r.get("type").cloned().unwrap_or(Value::Null)), ("adapter", r.get("adapter").cloned().unwrap_or(Value::Null))]));
        }
        // The report in the studio's terms: steps with their receipts; host intents settled by the policy.
        let steps: Vec<Value> = list(&report, "receipts")
            .iter()
            .map(|r| Value::map([("step", r.get("operation_id").cloned().unwrap_or(Value::Null)), ("status", r.get("status").cloned().unwrap_or(Value::Null)), ("message", r.get("message").cloned().unwrap_or(Value::Null))]))
            .collect();
        let intents: Vec<Value> = list(&report, "intents")
            .iter()
            .map(|i| {
                let status = match text(i, "status") {
                    "host" => if intents_ok { "committed" } else { "failed" },
                    other => other,
                };
                Value::map([
                    ("intent", i.get("id").cloned().unwrap_or(Value::Null)),
                    ("actor", i.get("actor").cloned().unwrap_or(Value::Null)),
                    ("action", i.get("action").cloned().unwrap_or(Value::Null)),
                    ("parameters", i.get("parameters").cloned().unwrap_or(Value::Null)),
                    ("route", i.get("route").cloned().unwrap_or(Value::Null)),
                    ("status", status.into()),
                    ("basis", i.get("basis").cloned().unwrap_or(Value::Null)),
                ])
            })
            .collect();
        intent_log.extend(intents.iter().cloned());
        let events: Vec<Value> = list(&report, "events")
            .iter()
            .map(|e| Value::map([("type", e.get("type").cloned().unwrap_or(Value::Null)), ("payload", e.get("payload").cloned().unwrap_or(Value::Null)), ("actor", e.get("actor").cloned().unwrap_or(Value::Null)), ("intent", e.get("intent").cloned().unwrap_or(Value::Null))]))
            .collect();
        ticks.push(Value::map([
            ("tick", tick.into()),
            ("steps", Value::List(steps)),
            ("events", Value::List(events)),
            ("intents", Value::List(intents)),
            ("host_intents", Value::List(host_done)),
            ("narrative_results", report.get("narrative_results").cloned().unwrap_or(Value::List(vec![]))),
            ("host_requests", Value::List(host_requests)),
            ("projections", report.get("projections").cloned().unwrap_or(Value::Null)),
        ]));
    }
    let world = l.world();

    // Expectations.
    let mut state = world.state().clone();
    let all_events = world.events();
    let mut results = Vec::new();
    for e in list(spec, "expect") {
        let (passed, observed) = match text(e, "kind") {
            "event_count" => {
                // One event type, or several in `event_types` counted together.
                let types: Vec<&str> = match e.get("event_types").and_then(Value::as_list) {
                    Some(l) => l.iter().filter_map(Value::as_str).collect(),
                    None => vec![text(e, "event_type")],
                };
                let n = all_events.iter().filter(|x| types.contains(&x.event_type.as_str())).count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "intent_count" => {
                let n = intent_log
                    .iter()
                    .filter(|i| (text(e, "action").is_empty() || text(i, "action") == text(e, "action")) && (text(e, "status").is_empty() || text(i, "status") == text(e, "status")))
                    .count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "each_tick" => {
                // Every stepped tick has one of `event_types`, unless it has one of `unless` (an excused week).
                let types: Vec<&str> = list(e, "event_types").iter().filter_map(Value::as_str).collect();
                let unless: Vec<&str> = list(e, "unless").iter().filter_map(Value::as_str).collect();
                let missing: Vec<Value> = ticks
                    .iter()
                    .filter(|t| {
                        let evs = list(t, "events");
                        let has = |ts: &[&str]| evs.iter().any(|x| ts.contains(&text(x, "type")));
                        !has(&types) && !has(&unless)
                    })
                    .map(|t| t.get("tick").cloned().unwrap_or(Value::Null))
                    .collect();
                (missing.is_empty(), Value::map([("ticks_without", Value::List(missing))]))
            }
            "basis_cites" => {
                // Every intent for `action` (with `status`, if given) cites a belief with this `predicate` in its basis.
                let wanted: Vec<&Value> = intent_log
                    .iter()
                    .filter(|i| text(i, "action") == text(e, "action") && (text(e, "status").is_empty() || text(i, "status") == text(e, "status")))
                    .collect();
                let cites = |i: &Value| {
                    let b = i.get("basis").cloned().unwrap_or(Value::Null);
                    list(&b, "action_beliefs").iter().any(|c| text(c, "belief").ends_with(&format!(".{}", text(e, "predicate"))))
                };
                let ok = !wanted.is_empty() && wanted.iter().all(|i| cites(i));
                (ok, Value::map([("intents", Value::from(wanted.len() as i64)), ("citing", Value::from(wanted.iter().filter(|i| cites(i)).count() as i64))]))
            }
            "condition_met" => {
                // How many times the condition started holding during the run.
                let n = all_events.iter().filter(|x| x.event_type == "world.condition_met" && x.payload.get("condition") == Some(&Value::from(text(e, "condition")))).count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "check" => match Expr::parse(e.get("expr").unwrap_or(&Value::Null)) {
                Err(err) => (false, Value::from(err.message.as_str())),
                Ok(x) => match x.eval(&mut state, None) {
                    Ok(v) => (v == Value::Bool(true), v),
                    Err(err) => (false, Value::from(err.message.as_str())),
                },
            },
            other => (false, Value::from(format!("unknown expectation kind {other:?}").as_str())),
        };
        results.push(Value::map([("id", text(e, "id").into()), ("label", e.get("label").cloned().unwrap_or(Value::Null)), ("passed", passed.into()), ("observed", observed)]));
    }
    let failed = results.iter().filter(|r| r.get("passed") != Some(&Value::Bool(true))).count() as i64;
    Ok(Value::map([
        ("run", text(spec, "id").into()),
        ("ticks", Value::List(ticks)),
        ("expectations", Value::List(results)),
        ("failed", failed.into()),
        ("terminal", Value::List(world.terminal_conditions().into_iter().map(Value::from).collect())),
        ("projections", Value::Map(world.content().projections.iter().map(|p| (p.id.clone(), world.projection(&p.id))).collect())),
        ("world_hash", world.state_hash().into()),
    ]))
}
