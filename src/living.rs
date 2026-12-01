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
//! A step is a world command by default. Three other kinds stand for what a game's host does with an actor:
//! ```json
//! {"tick": 3, "kind": "claim", "actor": "agent:a", "executor": "host:view"}
//! {"tick": 6, "kind": "release", "actor": "agent:a", "report": {"location": "place:x", "observations": [...]}}
//! {"tick": 2, "kind": "demand", "actor": "agent:a", "demand": 900}
//! ```
//! `host.actions` says how the stand-in host carries out a named action when it is the host's to carry out:
//! `{"action:id": {"ok": true, "code": "OK", "measures": {"harm": 1}, "commands": [{"command": "...", "params":
//! {...}}]}}`. In a command's params, `"$actor"` is the acting actor's world individual and `"{name}"` is that
//! parameter of the intent. With commands, the stand-in host reports the action's outcome once the world has
//! answered them, the tick after: the action succeeded only if the world carried every command out. `"save_load_at": 5` saves the run after tick 5, loads the save, and carries on from
//! the loaded copy, so the run also proves that its state survives a save.
//!
//! Further expectation kinds: `belief` (an actor believes `fact`, `equals` a value, or is `absent`),
//! `actor_count`, `fidelity`, `report_count`, `assignment_count`, `outcome_count` and `record_count`.
//!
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
    run_seeded(build, doc, spec, None)
}

/// An action the stand-in host carried out with world commands, waiting for the world's answer.
struct Awaiting {
    intent: String,
    commands: Vec<String>,
    ok: bool,
    code: String,
    measures: Value,
}

/// A value with `"$actor"` and `"{name}"` filled in from an intent.
fn fill(v: &Value, entity: &str, params: &Value) -> Value {
    match v {
        Value::Str(s) if s == "$actor" => entity.into(),
        Value::Str(s) if s.starts_with('{') && s.ends_with('}') && s.len() > 2 => params.get(&s[1..s.len() - 1]).cloned().unwrap_or_else(|| v.clone()),
        Value::List(l) => Value::List(l.iter().map(|x| fill(x, entity, params)).collect()),
        Value::Map(m) => Value::Map(m.iter().map(|(k, x)| (k.clone(), fill(x, entity, params))).collect()),
        other => other.clone(),
    }
}

fn matches(v: &Value, wanted: &Value, keys: &[&str]) -> bool {
    keys.iter().all(|k| wanted.get(k).map_or(true, |w| v.get(k) == Some(w)))
}

/// As `run`, with the project's seed replaced (calibration runs the same run over many seeds).
pub fn run_seeded(build: &Build, doc: &Value, spec: &Value, seed: Option<u64>) -> Result<Value, String> {
    if !uses(doc, "world") {
        return Err("a living run needs the world module".into());
    }
    let until = spec.get("until").and_then(Value::as_int).unwrap_or(1).max(1);
    let graphs: Vec<String> = list(spec, "graphs").iter().filter_map(|g| g.as_str().map(str::to_string)).collect();
    if !graphs.is_empty() && !uses(doc, "narrative") {
        return Err("a living run with graphs needs the narrative module".into());
    }
    let bundle = crate::bundle::export(build, doc, Some(graphs))?;
    let seed = seed.unwrap_or_else(|| doc.get("project").and_then(|p| p.get("seed")).and_then(Value::as_int).unwrap_or(1).max(0) as u64);
    let mut l = Living::open(&bundle, seed).map_err(|e| e.message)?;
    let save_load_at = spec.get("save_load_at").and_then(Value::as_int);
    let mut awaiting: Vec<Awaiting> = Vec::new();
    let mut settled: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::new();
    let mut reloaded_at = Value::Null;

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
            let at = |e: nexus::NexusError| format!("step at tick {tick} ({} {}): {}", text(s, "kind"), text(s, "actor"), e.message);
            match text(s, "kind") {
                "claim" => {
                    l.claim(text(s, "actor"), text(s, "executor")).map_err(at)?;
                    continue;
                }
                "release" => {
                    l.release(text(s, "actor"), s.get("report").unwrap_or(&Value::Null)).map_err(at)?;
                    continue;
                }
                "demand" => {
                    l.set_demand(text(s, "actor"), s.get("demand").and_then(Value::as_int).unwrap_or(0)).map_err(at)?;
                    continue;
                }
                "" | "command" => {}
                other => return Err(format!("step at tick {tick}: unknown kind {other:?} (command, claim, release or demand)")),
            }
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
        let identity: std::collections::BTreeMap<String, String> =
            l.actors().as_list().unwrap_or(&[]).iter().map(|a| (text(a, "actor").to_string(), text(a, "entity").to_string())).collect();
        // Actions the host carried out with world commands last tick: the world has answered them now.
        for w in std::mem::take(&mut awaiting) {
            let refusal = list(&report, "receipts").iter().find(|r| w.commands.iter().any(|c| c == text(r, "operation_id")) && text(r, "status") != "completed").cloned();
            let (ok, code) = match (&refusal, w.ok) {
                (Some(r), _) => (false, if text(r, "code").is_empty() { "WORLD_REFUSED".to_string() } else { text(r, "code").to_string() }),
                (None, ok) => (ok, w.code.clone()),
            };
            l.report_outcome_measured(&w.intent, ok, &code, w.measures.clone()).map_err(|e| e.message)?;
            settled.insert(w.intent.clone(), ok);
            host_done.push(Value::from(w.intent.as_str()));
        }
        for i in l.host_intents().as_list().unwrap_or(&[]).to_vec() {
            let id = text(&i, "intent_id").to_string();
            // How the stand-in host carries this action out: the run's rule for the action, else its general policy.
            let how = host.get("actions").and_then(|a| a.get(text(&i, "action_type"))).cloned().unwrap_or(Value::Null);
            let ok = how.get("ok").and_then(Value::as_bool).unwrap_or(intents_ok);
            let code = match text(&how, "code") {
                "" => if ok { "OK" } else { "HOST_REFUSED" },
                c => c,
            };
            let measures = how.get("measures").cloned().unwrap_or(Value::Null);
            let entity = identity.get(text(&i, "agent_id")).map(String::as_str).unwrap_or("");
            let mut commands = Vec::new();
            for (n, c) in list(&how, "commands").iter().enumerate() {
                let cid = format!("living:host:{id}:{n}");
                let cmd = Value::map([
                    ("id", cid.as_str().into()),
                    ("type", text(c, "command").into()),
                    ("params", fill(c.get("params").unwrap_or(&Value::map([])), entity, i.get("parameters").unwrap_or(&Value::Null))),
                ]);
                l.submit(&cmd).map_err(|e| format!("host command for {id}: {}", e.message))?;
                commands.push(cid);
            }
            if commands.is_empty() || !ok {
                l.report_outcome_measured(&id, ok, code, measures).map_err(|e| e.message)?;
                settled.insert(id.clone(), ok);
                host_done.push(Value::from(id.as_str()));
            } else {
                awaiting.push(Awaiting { intent: id, commands, ok, code: code.to_string(), measures });
            }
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
                // A host intent's status is filled in when the stand-in host reports its outcome.
                let status = text(i, "status");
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
            ("promoted", report.get("promoted").cloned().unwrap_or(Value::List(vec![]))),
            ("retired", report.get("retired").cloned().unwrap_or(Value::List(vec![]))),
            ("fidelity", report.get("fidelity").cloned().unwrap_or(Value::List(vec![]))),
            ("reports", report.get("reports").cloned().unwrap_or(Value::List(vec![]))),
        ]));
        if save_load_at == Some(tick) {
            // The run carries on from a copy loaded from its own save.
            let before = (l.world_hash(), l.actors(), l.telemetry());
            let loaded = Living::load(&bundle, &l.save()).map_err(|e| format!("loading the save made after tick {tick}: {}", e.message))?;
            if (loaded.world_hash(), loaded.actors(), loaded.telemetry()) != before {
                return Err(format!("the save made after tick {tick} does not load to the same world, actors and outcomes"));
            }
            l = loaded;
            reloaded_at = tick.into();
        }
    }
    // What became of each intent the host carried out: committed, failed, or still pending when the run stopped.
    let host_status = |i: &mut Value| {
        if text(i, "status") == "host" {
            let status = match settled.get(text(i, "intent")) {
                Some(true) => "committed",
                Some(false) => "failed",
                None => "pending",
            };
            if let Value::Map(m) = i {
                m.insert("status".into(), status.into());
            }
        }
    };
    intent_log.iter_mut().for_each(host_status);
    for t in ticks.iter_mut() {
        if let Value::Map(m) = t {
            if let Some(Value::List(intents)) = m.get_mut("intents") {
                intents.iter_mut().for_each(host_status);
            }
        }
    }
    let telemetry = l.telemetry();
    let (identity, assignments) = (l.actors(), l.assignments());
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
                    .filter(|i| (text(e, "actor").is_empty() || text(i, "actor") == text(e, "actor")) && (text(e, "route").is_empty() || text(i, "route") == text(e, "route")))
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
            "belief" => {
                // What an actor believes about `fact` (subject.predicate) at the end of the run.
                let held = animus::content::split_fact(text(e, "fact"))
                    .and_then(|(s, p)| l.kernel().beliefs.get(text(e, "actor")).and_then(|b| b.beliefs.get(&(s.to_string(), p.to_string()))))
                    .map(|b| b.value.clone());
                let ok = match (e.get("absent") == Some(&Value::Bool(true)), &held) {
                    (true, h) => h.is_none(),
                    (false, Some(v)) => e.get("equals").map_or(true, |w| w == v),
                    (false, None) => false,
                };
                (ok, held.unwrap_or(Value::Null))
            }
            "actor_count" => {
                // Actors bound to a world individual at the end of the run, optionally of one archetype.
                let n = list(&Value::map([("a", identity.clone())]), "a")
                    .iter()
                    .filter(|a| text(e, "archetype").is_empty() || l.kernel().agents.get(text(a, "actor")).map_or(false, |r| r.archetype == text(e, "archetype")))
                    .filter(|a| text(e, "entity").is_empty() || text(a, "entity") == text(e, "entity"))
                    .count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "fidelity" => {
                let f = l.fidelity(text(e, "actor"));
                (f != Value::Null && matches(&f, e, &["profile", "executor", "claimed"]), f)
            }
            "report_count" => {
                // News worded by the world's report templates; with `individual`, only what that individual could tell.
                let who = Some(text(e, "individual")).filter(|i| !i.is_empty());
                let n = l.reports(0, who).as_list().unwrap_or(&[]).iter().filter(|r| text(e, "report").is_empty() || text(r, "template_id") == text(e, "report")).count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "assignment_count" => {
                let n = assignments.as_list().unwrap_or(&[]).iter().filter(|a| matches(a, e, &["status", "recipient", "target", "issuer"])).count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "outcome_count" => {
                let n = list(&telemetry, "records").iter().filter(|r| matches(r, e, &["action", "actor", "executor", "ok", "code"])).count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "record_count" => {
                // Records in one of the world's tables whose fields equal those in `where`.
                let wanted = e.get("where").and_then(Value::as_map).cloned().unwrap_or_default();
                let n = world.state().recs(text(e, "table")).filter(|(_, r)| wanted.iter().all(|(k, v)| r.get(k) == Some(v))).count() as i64;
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
        ("seed", (seed as i64).into()),
        ("actors", identity),
        ("assignments", assignments),
        ("telemetry", telemetry),
        ("reloaded_at", reloaded_at),
    ]))
}
