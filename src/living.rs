//! Living runs: the world, the actors and the narrative running together through the host session a game uses
//! ('blackaxiom_host::Session', the one session over the NEXUS composition), so a project can prove what emerges when
//! all three meet. The studio stands in only for the host: it submits the run's own commands, answers "who becomes an
//! actor" by the project's promotion rules, and answers the actors' and the narrative's requests by the run's stated
//! policy.
//!
//! A run in 'living_runs':
//! {"id": "run:x", "until": 8, "graphs": ["graph:id"],
//!  "host": {"intents": "complete", "requests": "complete"},
//!  "steps": [{"tick": 2, "command": "core:emit", "params": {"event_type": "example:x"}}],
//!  "expect": [{"id": "e1", "kind": "event_count", "event_type": "example:y", "min": 1, "max": 1},
//!             {"id": "e2", "kind": "intent_count", "action": "action:z", "status": "failed", "min": 1},
//!             {"id": "e3", "kind": "check", "expr": {"op": "eq", "args": []}},
//!             {"id": "e4", "kind": "condition_met", "condition": "example:lost", "max": 0}]}
//! A step is a world command by default. Three other kinds stand for what a game's host does with an actor:
//! {"tick": 3, "kind": "claim", "actor": "agent:a", "executor": "host:view"}
//! {"tick": 6, "kind": "release", "actor": "agent:a", "report": {"location": "place:x", "observations": []}}
//! {"tick": 2, "kind": "demand", "actor": "agent:a", "demand": 900}
//! 'host.actions' says how the stand-in host carries out a named action when it is the host's to carry out:
//! {"action:id": {"ok": true, "code": "OK", "measures": {"harm": 1}, "commands": [{"command": "...", "params": {}}]}}.
//! In a command's params, "$actor" is the acting actor's world individual and "{name}" is that parameter of the
//! intent. With commands, the stand-in host reports the action's outcome once the world has answered them, the tick
//! after: the action succeeded only if the world carried every command out. "save_load_at": 5 saves the run after
//! tick 5, loads the save, and carries on from the loaded copy, so the run also proves that its state survives a save.
//!
//! Further expectation kinds: 'belief' (an actor believes 'fact', 'equals' a value, or is 'absent'), 'actor_count',
//! 'fidelity', 'report_count', 'assignment_count', 'outcome_count' and 'record_count'; and 'each_tick': every stepped
//! tick from 'from' (a tick; by default the first stepped tick) has one of 'event_types', unless it has one of
//! 'unless'. Its report names the ticks it read ('ticks') and those without ('ticks_without').
//!
//! A failed expectation names its evidence: a failed 'intent_count' or 'outcome_count' result carries 'evidence'
//! beside 'observed', the ticks it counted at, and each intent it counted with its actor, the tick it is reported
//! at and the world events that carry it: those whose correlation is the intent, or a command the stand-in host
//! submitted for it. A passing expectation's result is as it was.
//!
//! Each tick:
//! 1. The run's steps for that tick are submitted to the world.
//! 2. The session steps one tick (B0 to B7): the narrative routes its requests, the actors decide, the world answers
//!    and ticks, and the actors are shown what happened.
//! 3. The host's intents and requests are answered by policy.
//!
//! The report lists each tick's events, intents (with their basis), outcomes and narrative requests, then each
//! expectation with pass or fail.

use crate::workspace::{list, text, uses};
use crate::Build;
use blackaxiom_host::{Session, DEFAULT_BUDGET, HOST_ISSUER};
use edict::rules::Expr;
use nexus::json;
use nexus::{ErrorCode, NexusError, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

fn count_ok(e: &Value, n: i64) -> bool {
    e.get("min").and_then(Value::as_int).map_or(true, |m| n >= m) && e.get("max").and_then(Value::as_int).map_or(true, |m| n <= m)
}

fn bad(message: impl Into<String>) -> NexusError {
    NexusError::new(ErrorCode::InvalidSchema, message)
}

/// Runs one living run: the project exported as 'scribe export' writes it (with the run's graphs) and opened in
/// the host session, with the studio as the host.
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

/// A value with "$actor" and "{name}" filled in from an intent.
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

/// Which promotion declaration made each actor the session has created so far: the declaration its question
/// names, when the question names one.
fn promoted_rules(s: &Session) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for q in s.promotions().as_list().unwrap_or(&[]) {
        let rules = list(q, "rules");
        let rule = if rules.len() == 1 { rules[0].clone() } else { Value::Null };
        for actor in list(q, "created").iter().filter_map(Value::as_str) {
            out.insert(actor.to_string(), rule.clone());
        }
    }
    out
}

/// An actor's level of detail as the kernel holds it: {profile, executor, epoch, demand, claimed}, or null.
fn fidelity(kernel: Option<&animus::AnimusKernel>, actor: &str) -> Value {
    let (Some(a), Some(l)) = (kernel.and_then(|k| k.agents.get(actor)), kernel.and_then(|k| k.fidelity.leases.current(actor))) else { return Value::Null };
    Value::map([
        ("profile", a.fidelity.as_str().into()),
        ("executor", l.holder.as_str().into()),
        ("epoch", (l.epoch as i64).into()),
        ("demand", kernel.and_then(|k| k.observation_demand.get(actor)).copied().unwrap_or(0).into()),
        ("claimed", kernel.map_or(false, |k| k.fidelity_requests.contains_key(actor)).into()),
    ])
}

/// The host gives an actor back with what it learned ({location?, observations: [{subject, predicate, value,
/// confidence?}]}). Beliefs are the world's (D4-4), so the world is told first, as commands: one core:set_belief per
/// observation and a core:relocate_individual for where the actor is; then the session releases the actor.
fn release(s: &mut Session, actor: &str, report: &Value) -> Result<(), NexusError> {
    let (entity, executor) = {
        let kernel = s.animus_kernel().ok_or_else(|| bad("no agency in this session: nothing to release"))?;
        let entity = kernel.agents.get(actor).map(|a| a.entity_id()).ok_or_else(|| NexusError::new(ErrorCode::UnknownReference, format!("{actor} is not an actor")))?;
        (entity, kernel.fidelity.leases.current(actor).map(|l| l.holder.clone()).unwrap_or_default())
    };
    for (n, o) in report.get("observations").and_then(Value::as_list).unwrap_or(&[]).iter().enumerate() {
        let part = |k: &str| o.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_string).ok_or_else(|| bad(format!("an observation needs a {k}")));
        let subject = part("subject")?;
        let predicate = part("predicate")?;
        let value = o.get("value").cloned().unwrap_or(Value::Bool(true));
        let confidence = o.get("confidence").and_then(Value::as_int).unwrap_or(900);
        let source = format!("host:{executor}");
        s.submit(&Value::map([
            ("id", format!("living:release:{actor}:{n}").as_str().into()),
            ("type", "core:set_belief".into()),
            ("params", Value::map([
                ("holder", entity.as_str().into()),
                ("proposition", Value::map([("subject", subject.as_str().into()), ("predicate", predicate.as_str().into()), ("value", value)])),
                ("confidence", confidence.into()),
                ("source", source.as_str().into()),
                ("channel", "release".into()),
            ])),
        ]))?;
    }
    if let Some(place) = report.get("location").and_then(Value::as_str).filter(|p| !p.is_empty()) {
        let id = format!("living:release:{actor}:place");
        s.submit(&Value::map([("id", id.as_str().into()), ("type", "core:relocate_individual".into()), ("params", Value::map([("individual", entity.as_str().into()), ("place", place.into())]))]))?;
    }
    s.release(actor).map(|_| ())
}

/// A temporary export folder (what scribe export writes, for the run's graphs), removed when the run ends.
struct Export(std::path::PathBuf);

impl Drop for Export {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

static RUNS: AtomicU64 = AtomicU64::new(0);

/// As run, with the project's seed replaced (calibration runs the same run over many seeds).
pub fn run_seeded(build: &Build, doc: &Value, spec: &Value, seed: Option<u64>) -> Result<Value, String> {
    if !uses(doc, "world") {
        return Err("a living run needs the world module".into());
    }
    let until = spec.get("until").and_then(Value::as_int).unwrap_or(1).max(1);
    let graphs: Vec<String> = list(spec, "graphs").iter().filter_map(|g| g.as_str().map(str::to_string)).collect();
    if !graphs.is_empty() && !uses(doc, "narrative") {
        return Err("a living run with graphs needs the narrative module".into());
    }
    let seed = seed.unwrap_or_else(|| doc.get("project").and_then(|p| p.get("seed")).and_then(Value::as_int).unwrap_or(1).max(0) as u64);
    // The project as a host loads it: the export folder, with the run's graphs started when the session opens.
    let world_id = crate::export_name(doc);
    let dir = std::env::temp_dir().join(format!("scribe-living-{}-{}-{}", world_id.replace(':', "-"), std::process::id(), RUNS.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    crate::write_export(build, doc, &dir)?;
    let export = Export(dir);
    let folder = export.0.to_str().ok_or("the temporary export folder is not a valid path")?;
    run_session(doc, spec, folder, &world_id, graphs, seed, until)
}

/// One intent of the agency as the studio reports it: the actor's own action and parameters, with its basis.
fn intent_row(s: &Session, id: &str, route: &str, status: &str) -> Value {
    let v = s.explain(id).unwrap_or(Value::Null);
    Value::map([
        ("intent", id.into()),
        ("actor", v.get("actor").cloned().unwrap_or(Value::Null)),
        ("action", v.get("action").cloned().unwrap_or(Value::Null)),
        ("parameters", v.get("parameters").cloned().unwrap_or(Value::Null)),
        ("route", route.into()),
        ("status", status.into()),
        ("basis", v.get("basis").cloned().unwrap_or(Value::Null)),
    ])
}

fn run_session(doc: &Value, spec: &Value, folder: &str, world_id: &str, graphs: Vec<String>, seed: u64, until: i64) -> Result<Value, String> {
    let rules: Vec<Value> = list(doc, "promotions").to_vec();
    // What the stand-in host does as the game's host does: an actor's action reaches the world as its definition
    // says (performs), and who becomes an actor is answered from the project's declarations (the session's
    // fixed-order default: the individuals the event names, the archetype, the id prefix, the cap with refuse, the
    // needs on agent.create, and what the new actor starts knowing put to the world as its beliefs after the tick).
    let attach = |s: &mut Session| -> Result<(), String> {
        s.set_action_route("performs").map_err(|e| e.message)?;
        if !rules.is_empty() {
            s.set_promotion_rules(&rules).map_err(|e| e.message)?;
        }
        Ok(())
    };
    let mut s = Session::open(folder, world_id, seed, None, &graphs).map_err(|e| e.message)?;
    attach(&mut s)?;
    // The actors see the world's setup (who is where, what is offered) when the project says so. Only here: a
    // loaded session keeps the cursor it saved.
    if doc.get("perceive_setup") == Some(&Value::Bool(true)) {
        s.perceive_setup().map_err(|e| e.message)?;
    }
    let save_load_at = spec.get("save_load_at").and_then(Value::as_int);
    let mut awaiting: Vec<Awaiting> = Vec::new();
    let mut settled: BTreeMap<String, bool> = BTreeMap::new();
    // The commands the stand-in host submitted for an intent: the world's events for them carry the intent.
    let mut host_commands: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut reloaded_at = Value::Null;

    let host = spec.get("host").cloned().unwrap_or(Value::Null);
    let intents_ok = text(&host, "intents") != "fail";
    let requests_ok = matches!(text(&host, "requests"), "" | "completed" | "complete");
    let mut intent_log: Vec<Value> = Vec::new();
    let mut ticks = Vec::new();
    let mut step_no = 0usize;
    // The world has run its setup by now; a step before the first tick the run steps would never happen.
    let first = s.tick() + 1;
    if let Some(early) = list(spec, "steps").iter().find(|x| x.get("tick").and_then(Value::as_int).map_or(true, |t| t < first)) {
        return Err(format!("a step at tick {} is before the run's first tick, {first} (the world's setup runs at tick 1)", early.get("tick").and_then(Value::as_int).unwrap_or(0)));
    }
    // The kernel events the tick reports have covered so far (a lease change is reported once).
    let mut seen_events = s.animus_kernel().map_or(0, |k| k.event_log.len());
    let mut start_events = seen_events;
    for _ in 0..until {
        let tick = s.tick() + 1;
        for st in list(spec, "steps").iter().filter(|x| x.get("tick").and_then(Value::as_int) == Some(tick)) {
            step_no += 1;
            let at = |e: NexusError| format!("step at tick {tick} ({} {}): {}", text(st, "kind"), text(st, "actor"), e.message);
            match text(st, "kind") {
                "claim" => {
                    s.claim(text(st, "actor"), text(st, "executor")).map_err(at)?;
                    continue;
                }
                "release" => {
                    release(&mut s, text(st, "actor"), st.get("report").unwrap_or(&Value::Null)).map_err(at)?;
                    continue;
                }
                "demand" => {
                    // How closely an actor is watched is the actor engine's observation demand (ANIMUS 12), set
                    // through the session as a game's host sets it.
                    s.set_observation_demand(text(st, "actor"), st.get("demand").and_then(Value::as_int).unwrap_or(0)).map_err(at)?;
                    continue;
                }
                "" | "command" => {}
                other => return Err(format!("step at tick {tick}: unknown kind {other:?} (command, claim, release or demand)")),
            }
            let cmd = Value::map([
                ("id", format!("living:step:{step_no}").as_str().into()),
                ("type", text(st, "command").into()),
                ("params", st.get("params").cloned().unwrap_or(Value::map([]))),
            ]);
            let r = s.submit(&cmd).map_err(|e| format!("step at tick {tick}: {}", e.message))?;
            if text(&r, "status") == "rejected" {
                return Err(format!("step at tick {tick} ({}) was rejected: {}", text(st, "command"), text(&r, "message")));
            }
        }
        let first_event = s.edict_world().map_or(0, |w| w.events().len());
        let report = s.step_tick(tick, DEFAULT_BUDGET as usize).map_err(|e| e.message)?;
        // The studio is the host: it answers the actors' and the narrative's requests by the run's policy.
        let mut host_done = Vec::new();
        let identity: BTreeMap<String, String> = s.actors().as_list().unwrap_or(&[]).iter().map(|a| (text(a, "actor").to_string(), text(a, "entity").to_string())).collect();
        // What the world said of every command the host submitted since the last tick.
        let receipts = list(&report, "host_receipts");
        // Actions the host carried out with world commands last tick: the world has answered them now.
        for w in std::mem::take(&mut awaiting) {
            let refusal = receipts.iter().find(|r| w.commands.iter().any(|c| c == text(r, "operation_id")) && text(r, "status") != "completed").cloned();
            let (ok, code) = match (&refusal, w.ok) {
                (Some(r), _) => (false, if text(r, "code").is_empty() { "WORLD_REFUSED".to_string() } else { text(r, "code").to_string() }),
                (None, ok) => (ok, w.code.clone()),
            };
            s.report_outcome_measured(&w.intent, ok, &code, w.measures.clone()).map_err(|e| e.message)?;
            settled.insert(w.intent.clone(), ok);
            host_done.push(Value::from(w.intent.as_str()));
        }
        for i in s.host_intents().as_list().unwrap_or(&[]).to_vec() {
            let id = text(&i, "id").to_string();
            // How the stand-in host carries this action out: the run's rule for the action, else its general policy.
            let how = host.get("actions").and_then(|a| a.get(text(&i, "action"))).cloned().unwrap_or(Value::Null);
            let ok = how.get("ok").and_then(Value::as_bool).unwrap_or(intents_ok);
            let code = match text(&how, "code") {
                "" => if ok { "OK" } else { "HOST_REFUSED" },
                c => c,
            };
            let measures = how.get("measures").cloned().unwrap_or(Value::Null);
            let entity = identity.get(text(&i, "actor")).map(String::as_str).unwrap_or("");
            let mut commands = Vec::new();
            for (n, c) in list(&how, "commands").iter().enumerate() {
                let cid = format!("living:host:{id}:{n}");
                let cmd = Value::map([
                    ("id", cid.as_str().into()),
                    ("type", text(c, "command").into()),
                    ("params", fill(c.get("params").unwrap_or(&Value::map([])), entity, i.get("parameters").unwrap_or(&Value::Null))),
                ]);
                s.submit(&cmd).map_err(|e| format!("host command for {id}: {}", e.message))?;
                commands.push(cid);
            }
            if commands.is_empty() || !ok {
                s.report_outcome_measured(&id, ok, code, measures).map_err(|e| e.message)?;
                settled.insert(id.clone(), ok);
                host_done.push(Value::from(id.as_str()));
            } else {
                host_commands.insert(id.clone(), commands.clone());
                awaiting.push(Awaiting { intent: id, commands, ok, code: code.to_string(), measures });
            }
        }
        let mut host_requests = Vec::new();
        for r in s.host_requests().as_list().unwrap_or(&[]).to_vec() {
            s.report_outcome(text(&r, "request_id"), requests_ok, if requests_ok { "OK" } else { "HOST_REFUSED" }).map_err(|e| e.message)?;
            host_requests.push(Value::map([("request", r.get("request_id").cloned().unwrap_or(Value::Null)), ("type", r.get("action_type").cloned().unwrap_or(Value::Null)), ("adapter", r.get("target_adapter").cloned().unwrap_or(Value::Null))]));
        }
        // The report in the studio's terms: steps with the world's answers; intents with their basis; the events
        // the actors were shown; who changed hands; the news; and what became of the narrative's requests.
        // The run's own commands: what the world said of each (the session's own registrations and promotion beliefs
        // are among the same receipts, under ids of its own).
        let steps: Vec<Value> = receipts
            .iter()
            .filter(|r| text(r, "operation_id").starts_with("living:"))
            .map(|r| Value::map([("step", r.get("operation_id").cloned().unwrap_or(Value::Null)), ("status", r.get("status").cloned().unwrap_or(Value::Null)), ("message", r.get("message").cloned().unwrap_or(Value::Null))]))
            .collect();
        // The actors' actions, as the agency records them (not the kernel's own writes to the world on an actor's
        // behalf, nor the narrative's requests, which the tick reports among the same receipts).
        let is_action = |id: &str| s.explain(id).ok().and_then(|v| v.get("action").and_then(Value::as_str).map(str::to_string)).map_or(false, |a| s.animus_kernel().map_or(false, |k| k.actions.iter().any(|x| x.id == a)));
        let mut intents: Vec<Value> = list(&report, "submitted")
            .iter()
            .filter_map(|x| {
                let receipt = x.get("receipt").cloned().unwrap_or(Value::Null);
                let id = x.get("intent").and_then(|i| i.get("operation_id")).or_else(|| receipt.get("operation_id")).and_then(Value::as_str)?;
                if !is_action(id) {
                    return None;
                }
                let status = match text(&receipt, "status") {
                    "completed" => "committed",
                    "failed" | "rejected" | "cancelled" | "expired" => "failed",
                    _ => "pending",
                };
                Some(intent_row(&s, id, "world", status))
            })
            .collect();
        intents.extend(s.host_intents().as_list().unwrap_or(&[]).iter().map(|i| intent_row(&s, text(i, "id"), "host", "host")));
        intent_log.extend(intents.iter().cloned());
        let kernel = s.animus_kernel();
        let events: Vec<Value> = list(&report, "world_events")
            .iter()
            .map(|e| {
                // The actor's intent that caused it, for explain().
                let intent = e.get("correlation_id").filter(|c| c.as_str().map_or(false, |c| kernel.map_or(false, |k| k.intents.contains_key(c)))).cloned().unwrap_or(Value::Null);
                Value::map([
                    ("type", e.get("type").cloned().unwrap_or(Value::Null)),
                    ("subject", e.get("subject_ids").and_then(Value::as_list).and_then(|l| l.first()).cloned().unwrap_or(Value::Null)),
                    ("payload", e.get("payload").cloned().unwrap_or(Value::Null)),
                    ("actor", e.get("actor_id").cloned().unwrap_or(Value::Null)),
                    ("intent", intent),
                ])
            })
            .collect();
        // Who changed profile or executor since the last report (a claim or release between ticks included), with
        // the reason the actor engine recorded.
        let mut fidelity_changes = Vec::new();
        if let Some(k) = kernel {
            let start = seen_events.min(k.event_log.len());
            start_events = start;
            for e in k.event_log.iter().skip(start).filter(|e| e.event_type == "fidelity.changed") {
                let profile = k.agents.get(&e.entity).map_or(Value::from(""), |a| Value::from(a.fidelity.as_str()));
                let executor = k.fidelity.leases.current(&e.entity).map_or(Value::from(""), |l| Value::from(l.holder.as_str()));
                fidelity_changes.push(Value::map([("actor", e.entity.as_str().into()), ("profile", profile), ("executor", executor), ("reason", e.reason_code.as_str().into())]));
            }
            seen_events = k.event_log.len();
        }
        let narrative_results: Vec<Value> = list(&report, "routed_requests")
            .iter()
            .map(|r| {
                // What became of the request: as the tick reported it, else what the world says now.
                let completed = match r.get("status").and_then(Value::as_str) {
                    Some(status) => status == "completed",
                    None => {
                        let op = text(r, "operation_id").to_string();
                        s.edict_world().and_then(|w| w.command_status(&op).ok()).map_or(false, |rec| rec.status == nexus::Status::Completed)
                    }
                };
                Value::map([("request", r.get("request_id").cloned().unwrap_or(Value::Null)), ("completed", completed.into())])
            })
            .collect();
        let (projections, news) = match s.edict_world() {
            Some(w) => (
                Value::Map(w.content().projections.iter().map(|p| (p.id.clone(), w.projection(&p.id))).collect()),
                Value::List(edict::diagnostics::content_reports(w, first_event as u64, &nexus::Observer::unrestricted(HOST_ISSUER)).iter().map(edict::Report::to_value).collect()),
            ),
            None => (Value::Null, Value::List(vec![])),
        };
        let rules_of = promoted_rules(&s);
        let promoted: Vec<Value> = list(&report, "promoted")
            .iter()
            .map(|p| {
                Value::map([
                    ("rule", rules_of.get(text(p, "actor")).cloned().unwrap_or(Value::Null)),
                    ("actor", p.get("actor").cloned().unwrap_or(Value::Null)),
                    ("individual", p.get("individual").cloned().unwrap_or(Value::Null)),
                    ("event_id", p.get("event_id").cloned().unwrap_or(Value::Null)),
                ])
            })
            .collect();
        ticks.push(Value::map([
            ("tick", tick.into()),
            ("steps", Value::List(steps)),
            ("events", Value::List(events)),
            ("intents", Value::List(intents)),
            ("host_intents", Value::List(host_done)),
            ("narrative_results", Value::List(narrative_results)),
            ("host_requests", Value::List(host_requests)),
            ("projections", projections),
            ("promoted", Value::List(promoted)),
            // The session retires nobody: that was the link's rule's other half.
            ("retired", Value::List(vec![])),
            ("fidelity", Value::List(fidelity_changes)),
            ("reports", news),
        ]));
        let mut tick_row = ticks.pop().expect("the tick just pushed");
        if let (Value::Map(m), Some(k)) = (&mut tick_row, kernel.filter(|_| std::env::var_os("SCRIBE_LIVING_DEBUG").is_some())) {
            m.insert("submitted".into(), report.get("submitted").cloned().unwrap_or(Value::List(vec![])));
            m.insert("world_events".into(), report.get("world_events").cloned().unwrap_or(Value::List(vec![])));
            m.insert("routed_requests".into(), report.get("routed_requests").cloned().unwrap_or(Value::List(vec![])));
            m.insert("kernel_events".into(), Value::List(k.event_log.iter().skip(start_events).map(|x| Value::map([("tick", x.tick.into()), ("entity", x.entity.as_str().into()), ("type", x.event_type.as_str().into()), ("why", x.reason_code.as_str().into())])).collect()));
            let beliefs: Vec<Value> = k.beliefs.iter().map(|(actor, bs)| Value::map([("actor", actor.as_str().into()), ("beliefs", Value::Map(bs.beliefs.iter().map(|((s, p), b)| (format!("{s}.{p}"), json::encode(&(b.value.clone())).into())).collect()))])).collect();
            m.insert("beliefs".into(), Value::List(beliefs));
        }
        ticks.push(tick_row);
        if save_load_at == Some(tick) {
            // The run carries on from a session loaded from its own save.
            let before = (s.world_hash(), s.actors(), s.telemetry());
            let block = s.save().map_err(|e| format!("saving after tick {tick}: {}", e.message))?;
            let (loaded, _) = Session::load(folder, world_id, &block, None, false).map_err(|e| format!("loading the save made after tick {tick}: {}", e.message))?;
            if (loaded.world_hash(), loaded.actors(), loaded.telemetry()) != before {
                return Err(format!("the save made after tick {tick} does not load to the same world, actors and outcomes"));
            }
            s = loaded;
            attach(&mut s)?;
            seen_events = s.animus_kernel().map_or(0, |k| k.event_log.len());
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
    let telemetry = s.telemetry();
    let kernel = s.animus_kernel();
    let (identity, assignments) = (s.actors(), kernel.map(animus::AnimusKernel::assignments_value).unwrap_or(Value::Null));
    let world = s.edict_world().ok_or("the session has no EDICT world: a living run reads the world's events, records and reports directly")?;

    // Expectations.
    let mut state = world.state().clone();
    let all_events = world.events();
    // The tick each intent is reported at, for the evidence of a failed expectation.
    let intent_tick: BTreeMap<&str, i64> = ticks.iter().flat_map(|t| list(t, "intents").iter().filter_map(|i| Some((text(i, "intent"), t.get("tick").and_then(Value::as_int)?)))).collect();
    // The evidence of a failed expectation about intents or outcomes: the ticks, each intent counted with its actor and
    // the tick it is reported at, and the world events that carry it: those whose correlation is the intent, or a
    // command the stand-in host submitted for it.
    let evidence_of = |counted: &[&Value]| {
        let intents: Vec<Value> = counted
            .iter()
            .map(|i| {
                let id = text(i, "intent");
                let carries = |x: &nexus::Event| x.correlation_id.as_deref() == Some(id) || host_commands.get(id).is_some_and(|cs| cs.iter().any(|c| x.correlation_id.as_deref() == Some(c.as_str())));
                let events: Vec<Value> = all_events.iter().filter(|x| carries(x)).map(|x| x.event_id.as_str().into()).collect();
                Value::map([("intent", id.into()), ("actor", i.get("actor").cloned().unwrap_or(Value::Null)), ("tick", intent_tick.get(id).map_or(Value::Null, |t| (*t).into())), ("events", Value::List(events))])
            })
            .collect();
        let mut at: Vec<i64> = intents.iter().filter_map(|i| i.get("tick").and_then(Value::as_int)).collect();
        at.sort_unstable();
        at.dedup();
        Value::map([("ticks", Value::List(at.into_iter().map(Value::from).collect())), ("intents", Value::List(intents))])
    };
    let mut results = Vec::new();
    for e in list(spec, "expect") {
        // What the expectation counted, when it counts intents or outcomes: the evidence if it fails.
        let mut counted: Option<Vec<&Value>> = None;
        let (passed, observed) = match text(e, "kind") {
            "event_count" => {
                // One event type, or several in event_types counted together.
                let types: Vec<&str> = match e.get("event_types").and_then(Value::as_list) {
                    Some(l) => l.iter().filter_map(Value::as_str).collect(),
                    None => vec![text(e, "event_type")],
                };
                let n = all_events.iter().filter(|x| types.contains(&x.event_type.as_str())).count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "intent_count" => {
                let hits: Vec<&Value> = intent_log
                    .iter()
                    .filter(|i| (text(e, "action").is_empty() || text(i, "action") == text(e, "action")) && (text(e, "status").is_empty() || text(i, "status") == text(e, "status")))
                    .filter(|i| (text(e, "actor").is_empty() || text(i, "actor") == text(e, "actor")) && (text(e, "route").is_empty() || text(i, "route") == text(e, "route")))
                    .collect();
                let n = hits.len() as i64;
                counted = Some(hits);
                (count_ok(e, n), Value::from(n))
            }
            "each_tick" => {
                // Every stepped tick from 'from' (by default the first stepped tick) has one of event_types, unless
                // it has one of unless (an excused week). The report names the ticks it read.
                let types: Vec<&str> = list(e, "event_types").iter().filter_map(Value::as_str).collect();
                let unless: Vec<&str> = list(e, "unless").iter().filter_map(Value::as_str).collect();
                let from = e.get("from").and_then(Value::as_int);
                let read: Vec<&Value> = ticks.iter().filter(|t| from.map_or(true, |f| t.get("tick").and_then(Value::as_int).map_or(true, |n| n >= f))).collect();
                let missing: Vec<Value> = read
                    .iter()
                    .filter(|t| {
                        let evs = list(t, "events");
                        let has = |ts: &[&str]| evs.iter().any(|x| ts.contains(&text(x, "type")));
                        !has(&types) && !has(&unless)
                    })
                    .map(|t| t.get("tick").cloned().unwrap_or(Value::Null))
                    .collect();
                let read: Vec<Value> = read.iter().map(|t| t.get("tick").cloned().unwrap_or(Value::Null)).collect();
                (missing.is_empty(), Value::map([("ticks", Value::List(read)), ("ticks_without", Value::List(missing))]))
            }
            "basis_cites" => {
                // Every intent for action (with status, if given) cites a belief with this predicate in its basis.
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
                // What an actor believes about fact (subject.predicate) at the end of the run.
                let held = animus::content::split_fact(text(e, "fact"))
                    .and_then(|(s, p)| kernel.and_then(|k| k.beliefs.get(text(e, "actor"))).and_then(|b| b.beliefs.get(&(s.to_string(), p.to_string()))))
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
                    .filter(|a| text(e, "archetype").is_empty() || kernel.and_then(|k| k.agents.get(text(a, "actor"))).map_or(false, |r| r.archetype == text(e, "archetype")))
                    .filter(|a| text(e, "entity").is_empty() || text(a, "entity") == text(e, "entity"))
                    .count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "fidelity" => {
                let f = fidelity(kernel, text(e, "actor"));
                (f != Value::Null && matches(&f, e, &["profile", "executor", "claimed"]), f)
            }
            "report_count" => {
                // News worded by the world's report templates; with individual, only what that individual could tell.
                let who = Some(text(e, "individual")).filter(|i| !i.is_empty());
                let observer = match who {
                    Some(i) => nexus::Observer::scoped(i, &[]),
                    None => nexus::Observer::unrestricted(HOST_ISSUER),
                };
                let n = edict::diagnostics::content_reports(world, 0, &observer).iter().map(edict::Report::to_value).filter(|r| text(e, "report").is_empty() || text(r, "template_id") == text(e, "report")).count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "assignment_count" => {
                let n = assignments.as_list().unwrap_or(&[]).iter().filter(|a| matches(a, e, &["status", "recipient", "target", "issuer"])).count() as i64;
                (count_ok(e, n), Value::from(n))
            }
            "outcome_count" => {
                let hits: Vec<&Value> = list(&telemetry, "records").iter().filter(|r| matches(r, e, &["action", "actor", "executor", "ok", "code"])).collect();
                let n = hits.len() as i64;
                counted = Some(hits);
                (count_ok(e, n), Value::from(n))
            }
            "record_count" => {
                // Records in one of the world's tables whose fields equal those in where.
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
        let mut row = Value::map([("id", text(e, "id").into()), ("label", e.get("label").cloned().unwrap_or(Value::Null)), ("passed", passed.into()), ("observed", observed)]);
        // A failed expectation about intents or outcomes names its evidence; a passing one's result is as it was.
        if let (false, Some(counted), Value::Map(m)) = (passed, counted, &mut row) {
            m.insert("evidence".into(), evidence_of(&counted));
        }
        results.push(row);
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
