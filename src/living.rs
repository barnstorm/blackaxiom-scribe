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
use link::narrative::NarrativeLink;
use link::{belief_perception, Link, LinkConfig};
use nexus::{Intent, Value};
use omen::{DomainConfig, OmenDomain};
use std::collections::BTreeMap;

const HOST: &str = "host:scribe";

fn count_ok(e: &Value, n: i64) -> bool {
    e.get("min").and_then(Value::as_int).map_or(true, |m| n >= m) && e.get("max").and_then(Value::as_int).map_or(true, |m| n <= m)
}

pub fn run(build: &Build, doc: &Value, spec: &Value) -> Result<Value, String> {
    if !uses(doc, "world") {
        return Err("a living run needs the world module".into());
    }
    let wp = build.world.as_ref().and_then(|w| w.package.as_ref()).ok_or("the world has errors, so it cannot run")?;
    let mut world = wp.instantiate(false).map_err(|e| e.message)?;
    let until = spec.get("until").and_then(Value::as_int).unwrap_or(1).max(1);
    let budget = spec.get("budget").and_then(Value::as_int).unwrap_or(1000).max(1) as usize;

    // Actors: the project's package and bindings, with the world's belief channel as a sensor.
    let mut kernel = match build.actors.as_ref().and_then(|a| a.package.as_ref()) {
        Some(p) if uses(doc, "actors") => p.instantiate().map_err(|e| e.message)?,
        _ => animus::AnimusKernel::new(animus::KernelConfig::new("scribe:no_actors", 1)),
    };
    if !kernel.perception_rules.iter().any(|r| r.id == belief_perception().id) {
        kernel.perception_rules.push(belief_perception());
    }
    if kernel.start().is_err() && kernel.state != animus::types::InstanceState::Running {
        return Err("the actor kernel could not start".into());
    }
    let cfg = if uses(doc, "actors") { LinkConfig::from_bindings("provider:world", &crate::actors::bindings(doc)).map_err(|e| e.message)? } else { LinkConfig::new("provider:world") };
    let mut actors = Link::attach(cfg, &mut world, &mut kernel).map_err(|e| e.message)?;

    // Narrative: the listed graphs on the live world.
    let mut omen = None;
    if uses(doc, "narrative") && !list(spec, "graphs").is_empty() {
        let pkg = build.narrative.as_ref().and_then(|n| n.package.as_ref()).ok_or("the narrative has errors, so it cannot run")?;
        let pack = pkg.lower_to_omen().map_err(|e| e.message)?;
        let view = link::narrative::EdictView(&world);
        let seed = doc.get("project").and_then(|p| p.get("seed")).and_then(Value::as_int).unwrap_or(1).max(0) as u64;
        let world_id = world.state().world_id.clone();
        let mut dom = OmenDomain::create_domain(DomainConfig::new("scribe_living", &world_id, seed), pack, &omen::provider::WorldView::capabilities(&view)).map_err(|e| e.message)?;
        for (i, g) in list(spec, "graphs").iter().enumerate() {
            let gid = g.as_str().ok_or("graphs lists graph ids")?;
            dom.instantiate_graph(gid, BTreeMap::new(), &format!("living:{i}")).map_err(|e| format!("{gid}: {}", e.message))?;
        }
        omen = Some(dom);
    }
    let mut narrative = NarrativeLink::new("omen:");

    let host = spec.get("host").cloned().unwrap_or(Value::Null);
    let intents_ok = text(&host, "intents") != "fail";
    let requests_status = if text(&host, "requests").is_empty() { "completed" } else { text(&host, "requests") }.to_string();
    let mut intent_log: Vec<Value> = Vec::new();
    let mut ticks = Vec::new();
    let mut step_no = 0usize;
    // The world has run its setup by now; a step before the first tick the run steps would never happen.
    let first = world.tick() + 1;
    if let Some(early) = list(spec, "steps").iter().find(|s| s.get("tick").and_then(Value::as_int).map_or(true, |t| t < first)) {
        return Err(format!("a step at tick {} is before the run's first tick, {first} (the world's setup runs at tick 1)", early.get("tick").and_then(Value::as_int).unwrap_or(0)));
    }
    for _ in 0..until {
        let tick = world.tick() + 1;
        let mut submitted_steps: Vec<String> = Vec::new();
        for s in list(spec, "steps").iter().filter(|s| s.get("tick").and_then(Value::as_int) == Some(tick)) {
            step_no += 1;
            let intent = Intent {
                operation_id: format!("living:step:{step_no}"),
                issuer_id: HOST.into(),
                actor_ref: None,
                action_type: text(s, "command").into(),
                schema_version: 1,
                effective_tick: None,
                expected_revision: None,
                execution_epoch: None,
                parameters: s.get("params").cloned().unwrap_or(Value::Map(BTreeMap::new())),
            };
            let r = world.submit_command(&intent).map_err(|e| format!("step at tick {tick}: {}", e.message))?;
            if r.status == nexus::Status::Rejected {
                return Err(format!("step at tick {tick} ({}) was rejected: {}", text(s, "command"), r.message));
            }
            submitted_steps.push(intent.operation_id.clone());
        }
        let first_event = world.events().len();
        if let Some(dom) = omen.as_mut() {
            narrative.before_world(&mut world, dom, Some(&mut actors), budget).map_err(|e| e.message)?;
        }
        let t = actors.step(&mut world, &mut kernel, budget).map_err(|e| e.message)?;
        let narrative_results = match omen.as_mut() {
            Some(dom) => narrative.after_world(&world, dom).map_err(|e| e.message)?,
            None => Vec::new(),
        };
        // Each step's receipt: a step the world refused is reported, not silently lost.
        let steps: Vec<Value> = submitted_steps
            .iter()
            .map(|id| {
                let r = world.command_status(id);
                Value::map([
                    ("step", id.as_str().into()),
                    ("status", r.as_ref().map_or("unknown", |r| r.status.as_str()).into()),
                    ("message", r.as_ref().map_or(String::new(), |r| r.message.clone()).as_str().into()),
                ])
            })
            .collect();
        let mut host_done = Vec::new();
        for i in actors.take_host_intents() {
            let code = if intents_ok { "OK" } else { "HOST_REFUSED" };
            actors.report_host_outcome(&mut kernel, &i.intent_id, intents_ok, code).map_err(|e| e.message)?;
            host_done.push(i.intent_id.clone());
        }
        let mut host_requests = Vec::new();
        if let Some(dom) = omen.as_mut() {
            for r in narrative.take_host_requests() {
                narrative.report_host_result(dom, &r.request_id, &requests_status, Value::Null).map_err(|e| e.message)?;
                host_requests.push(Value::map([("request", r.request_id.as_str().into()), ("type", r.action_type.as_str().into()), ("adapter", r.target_adapter.as_str().into())]));
            }
        }
        let outcome_of: BTreeMap<String, bool> = t.outcomes.iter().cloned().collect();
        let intents: Vec<Value> = t
            .to_world
            .iter()
            .map(|id| (id, "world"))
            .chain(t.to_host.iter().map(|id| (id, "host")))
            .map(|(id, route)| {
                let i = &kernel.intents[id];
                let status = match (route, outcome_of.get(id)) {
                    ("host", _) => if intents_ok { "committed" } else { "failed" },
                    (_, Some(true)) => "committed",
                    (_, Some(false)) => "failed",
                    _ => "pending",
                };
                Value::map([
                    ("intent", id.as_str().into()),
                    ("actor", i.agent_id.as_str().into()),
                    ("action", i.action_type.as_str().into()),
                    ("parameters", i.parameters.clone()),
                    ("route", route.into()),
                    ("status", status.into()),
                    ("basis", kernel.intent_basis.get(id).cloned().unwrap_or(Value::Null)),
                ])
            })
            .collect();
        intent_log.extend(intents.iter().cloned());
        let events: Vec<Value> = world.events()[first_event..]
            .iter()
            .map(|e| Value::map([("type", e.event_type.as_str().into()), ("payload", e.payload.clone()), ("actor", e.actor_id.as_deref().map_or(Value::Null, Value::from))]))
            .collect();
        ticks.push(Value::map([
            ("tick", tick.into()),
            ("steps", Value::List(steps)),
            ("events", Value::List(events)),
            ("intents", Value::List(intents)),
            ("host_intents", Value::List(host_done.into_iter().map(Value::from).collect())),
            ("narrative_results", Value::List(narrative_results.iter().map(|(r, ok)| Value::map([("request", r.as_str().into()), ("completed", (*ok).into())])).collect())),
            ("host_requests", Value::List(host_requests)),
            ("projections", Value::Map(world.content().projections.iter().map(|p| (p.id.clone(), world.projection(&p.id))).collect())),
        ]));
    }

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
