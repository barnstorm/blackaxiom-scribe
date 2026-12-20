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
//! What the world holds at the end of the run, read through the contract ('Session::query'): 'attribute' ('entity',
//! 'key'), 'fact' ('subject', 'predicate') and 'balance' ('entity' or 'account', 'resource'); each 'equals' a value
//! or is 'absent', and a balance may state 'min' and 'max' instead.
//! What the actors decided: 'goal' (the goal 'actor' pursues 'equals' a goal, or is 'absent'), 'plan' (the plan
//! 'actor' holds is for 'goal' and has 'steps', or is 'absent'), 'decision_count' (entries of the agency's own
//! journal of type 'decision', such as goal.selected or plan.rejected, for 'actor', 'about' a goal or an action,
//! with 'reason'), and 'intent_count' with 'goal' (the goal the intent's basis names).
//! What was confirmed: 'outcome_count' with 'ok' true for a success and 'ok' false (and the world's 'code') for a
//! rejection.
//! The state of the conditional developments, read from the narrative through the contract: 'development'
//! (instances of 'graph' with 'status' and terminal 'outcome'), 'occurrence_count' ('graph', 'node', 'status' such
//! as active or resolved, 'outcome'), 'obligation_count' ('graph', 'obligation', 'status', 'disposition') and
//! 'disclosure_count' ('graph', 'audience', 'content', 'acknowledged').
//!
//! A failed expectation says why, under 'failure': the 'component' whose state it reads (world, agency, narrative,
//! host), the 'condition' in words, what was 'expected' and what was 'observed', the 'frontier' it was read at, and
//! a 'trace' of causal references, each naming a 'tick', the actor's 'intent', the 'world_event' and the narrative's
//! 'occurrence' (null where the reference has none). A world event names the intent whose correlation it carries
//! (or a command the stand-in host submitted for it) and the occurrence whose request the world answered with it. A
//! reference to an entry of the agency's or the narrative's own journal names it under 'journal'. A failed
//! 'intent_count' or 'outcome_count' result also carries 'evidence' beside 'observed': the ticks it counted at, and
//! each intent it counted with its actor, the tick it is reported at and the world events that carry it. A passing
//! expectation's result is as it was.
//!
//! Every report carries a 'manifest' of what ran: the project, its version and the run, the 'seed', the
//! 'package_hashes' (each exported file's hash, as the export's manifest lists them), the 'content_hash', the
//! 'lock_hash' of the imports, the 'export_hash' the session opened, and the 'runtime_versions' of the engines in
//! the session, of NEXUS and of SCRIBE. It also carries the 'decisions' (the agency's journal) and the 'narrative'
//! (each instance with its occurrences, obligations and disclosures), so every reference a failure makes resolves
//! in the report.
//!
//! Each tick:
//! 1. The run's steps for that tick are submitted to the world.
//! 2. The session steps one tick (B0 to B7): the narrative routes its requests, the actors decide, the world answers
//!    and ticks, and the actors are shown what happened.
//! 3. The host's intents and requests are answered by policy.
//!
//! The report lists each tick's events (with the world's id of each), intents (with their basis), outcomes and
//! narrative requests, then each expectation with pass or fail.
//!
//! A run can be recorded ('record'): the run is the same, and the record ('scribe.run_record') keeps beside its
//! report what an inspector reads ('crate::inspect'):
//! - 'export': the exported packages the run opened, so a checkpoint loads without the project;
//! - 'events': the history. Every entry of the world's, the agency's and the narrative's journals and every call
//!   the stand-in host made, each {seq, tick, component, id, type, actor, entities, correlation, causes, intent,
//!   occurrence, payload}: the actor's intent and the narrative's occurrence it belongs to are named on it. A host
//!   row says 'when' it was made: before the tick's step (a step of the run) or after it (an answer);
//! - 'frontiers': where the run stood at its start and after every tick, {tick, world, hashes}: the world's
//!   frontier and each component's canonical state hash;
//! - 'checkpoints': the session's save at the start, after every 'checkpoint_every' ticks (1 unless stated) and at
//!   the end, {tick, hashes, block, stand}; 'stand' is what the stand-in host itself was in the middle of;
//! - 'recording': the session's own recording ('Session::export_recording'), which two runs are compared by.
//! A recorded run can be carried on from one of its checkpoints in a session of its own ('resume'); the record it
//! was carried on from is only read.

use crate::workspace::{list, text, uses};
use crate::Build;
use blackaxiom_host::{Session, DEFAULT_BUDGET, HOST_ISSUER};
use edict::rules::Expr;
use nexus::json;
use nexus::{ErrorCode, NexusError, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// The fields of a value that is an object, to change them.
fn map_mut(v: &mut Value) -> Option<&mut BTreeMap<nexus::Text, Value>> {
    match v {
        Value::Map(m) => Some(m),
        _ => None,
    }
}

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

impl Awaiting {
    fn to_value(&self) -> Value {
        Value::map([
            ("intent", self.intent.as_str().into()),
            ("commands", Value::List(self.commands.iter().map(|c| c.as_str().into()).collect())),
            ("ok", self.ok.into()),
            ("code", self.code.as_str().into()),
            ("measures", self.measures.clone()),
        ])
    }

    fn from_value(v: &Value) -> Awaiting {
        Awaiting {
            intent: text(v, "intent").to_string(),
            commands: list(v, "commands").iter().filter_map(Value::as_str).map(str::to_string).collect(),
            ok: v.get("ok").and_then(Value::as_bool).unwrap_or(false),
            code: text(v, "code").to_string(),
            measures: v.get("measures").cloned().unwrap_or(Value::Null),
        }
    }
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
fn promoted_rules(s: &Session) -> BTreeMap<nexus::Text, Value> {
    let mut out = BTreeMap::new();
    for q in s.promotions().as_list().unwrap_or(&[]) {
        let rules = list(q, "rules");
        let rule = if rules.len() == 1 { rules[0].clone() } else { Value::Null };
        for actor in list(q, "created").iter().filter_map(Value::as_str) {
            out.insert(actor.into(), rule.clone());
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
pub(crate) struct Export(pub(crate) std::path::PathBuf);

impl Drop for Export {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

static RUNS: AtomicU64 = AtomicU64::new(0);

/// A living run made ready: the project exported as a host loads it, in a folder of its own, and what the report
/// says ran.
struct Prepared {
    export: Export,
    world_id: String,
    graphs: Vec<String>,
    seed: u64,
    until: i64,
    packages: Value,
}

impl Prepared {
    fn folder(&self) -> Result<&str, String> {
        self.export.0.to_str().ok_or_else(|| "the temporary export folder is not a valid path".to_string())
    }
}

/// As run, with the project's seed replaced (calibration runs the same run over many seeds).
pub fn run_seeded(build: &Build, doc: &Value, spec: &Value, seed: Option<u64>) -> Result<Value, String> {
    let p = prepare(build, doc, spec, seed)?;
    run_session(doc, spec, p.folder()?, &p.world_id, p.graphs.clone(), p.seed, p.until, p.packages.clone(), Plan::default()).map(|(report, _)| report)
}

/// The format of a recorded living run.
pub const RECORD_FORMAT: &str = "scribe.run_record";
pub const RECORD_FORMAT_VERSION: i64 = 1;

/// Runs one living run as `run` does and returns the record of it (the module's header gives its parts): the report
/// is the one `run` gives. `options`: `seed` (the project's unless stated) and `checkpoint_every` (a checkpoint
/// after every so many ticks; 1 unless stated).
pub fn record(build: &Build, doc: &Value, spec: &Value, options: &Value) -> Result<Value, String> {
    let seed = options.get("seed").and_then(Value::as_int).map(|s| s.max(0) as u64);
    let every = match options.get("checkpoint_every") {
        None | Some(Value::Null) => 1,
        Some(Value::Int(n)) if *n >= 1 => *n,
        Some(other) => return Err(format!("checkpoint_every is a number of ticks, 1 or more, not {}", json::encode(other))),
    };
    let p = prepare(build, doc, spec, seed)?;
    let files = Value::Map(crate::imports::export_documents(build, doc)?.into_iter().map(|(name, file)| (name.into(), file)).collect());
    let (report, kept) = run_session(doc, spec, p.folder()?, &p.world_id, p.graphs.clone(), p.seed, p.until, p.packages.clone(), Plan { keep: Some(every), ..Plan::default() })?;
    // What the stand-in host answers from: the project's declarations of who becomes an actor, and whether actors
    // perceive the world's setup before tick 1.
    let host = Value::map([
        ("promotions", Value::List(list(doc, "promotions").to_vec())),
        ("perceive_setup", Value::Bool(doc.get("perceive_setup") == Some(&Value::Bool(true)))),
    ]);
    Ok(record_value(&p.world_id, &p.graphs, spec, host, files, report, kept.ok_or("the run kept no record")?, Value::Null))
}

/// A record as data. Its `id` names the course of the run: what ran, the run as stated, and every frontier it
/// stood at.
pub(crate) fn record_value(world_id: &str, graphs: &[String], spec: &Value, host: Value, files: Value, report: Value, kept: Kept, branched_from: Value) -> Value {
    let manifest = report.get("manifest").cloned().unwrap_or(Value::Null);
    let frontiers = Value::List(kept.frontiers);
    let id = json::hash(&Value::map([("manifest", manifest.clone()), ("spec", spec.clone()), ("frontiers", frontiers.clone()), ("branched_from", branched_from.clone())]));
    Value::map([
        ("format", RECORD_FORMAT.into()),
        ("format_version", RECORD_FORMAT_VERSION.into()),
        ("id", id.into()),
        ("manifest", manifest),
        ("world_id", world_id.into()),
        ("graphs", Value::List(graphs.iter().map(|g| g.as_str().into()).collect())),
        ("spec", spec.clone()),
        ("host", host),
        ("export", Value::map([("files", files)])),
        ("report", report),
        ("events", Value::List(kept.events)),
        ("frontiers", frontiers),
        ("checkpoint_every", kept.every.into()),
        ("checkpoints", Value::List(kept.checkpoints)),
        ("recording", kept.recording),
        ("branched_from", branched_from),
    ])
}

/// What a recorded run keeps beside its report.
pub(crate) struct Kept {
    /// A checkpoint was made after every so many ticks.
    pub every: i64,
    pub events: Vec<Value>,
    pub frontiers: Vec<Value>,
    pub checkpoints: Vec<Value>,
    /// The session's own recording (`Session::export_recording`).
    pub recording: Value,
}

/// How the session of a living run starts and what is kept of it.
#[derive(Default)]
pub(crate) struct Plan<'a> {
    /// Record the run, with a checkpoint after every so many ticks.
    pub keep: Option<i64>,
    /// Start from a checkpoint of a recorded run, not from the export's beginning.
    pub from: Option<From>,
    /// Given the session when the run has stopped: the state at that frontier is read through it.
    pub read: Option<&'a mut dyn FnMut(&Session)>,
}

/// A checkpoint of a recorded run to carry on from, with what the record holds of the run up to it.
pub(crate) struct From {
    /// The tick the recorded run started at.
    start: i64,
    tick: i64,
    block: Value,
    /// The component hashes the record holds for that frontier: the loaded session must stand there.
    hashes: Value,
    stand: Value,
    /// The report's ticks and the history's agency, narrative and host rows up to the checkpoint.
    ticks: Vec<Value>,
    agency: Vec<Value>,
    narrative: Vec<Value>,
    host: Vec<Value>,
    frontiers: Vec<Value>,
    checkpoints: Vec<Value>,
}

static RESUMES: AtomicU64 = AtomicU64::new(0);

/// The record's own export, written to a folder of its own (removed when the value is dropped): what a session of
/// that run opens.
pub(crate) fn materialise(record: &Value) -> Result<Export, String> {
    let files = record.get("export").and_then(|e| e.get("files")).and_then(Value::as_map).filter(|m| !m.is_empty()).ok_or("the record holds no exported packages")?;
    let dir = std::env::temp_dir().join(format!("scribe-record-{}-{}", std::process::id(), RESUMES.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let export = Export(dir);
    for (name, value) in files {
        if name.contains(['/', '\\']) || name.contains("..") {
            return Err(format!("the record's exported file {name:?} is not a file name"));
        }
        std::fs::write(export.0.join(name.as_str()), json::encode(value)).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(export)
}

/// Carries a recorded run on from `checkpoint` (one of the record's own) in a session of its own, as `spec` says
/// (the record's run, or that run changed after the checkpoint): the record's export is written to `folder`'s
/// place by `materialise`, the checkpoint's save is loaded into a fresh session there, and the stand-in host goes on
/// from what it was in the middle of. The loaded session must stand where the record says that frontier stood
/// (`CHECKPOINT_INVALID` otherwise, and nothing runs). The record is only read. With `keep`, the run from the
/// checkpoint on is recorded: its history, frontiers and checkpoints begin with the record's own up to the
/// checkpoint, and its session recording starts at the checkpoint.
pub(crate) fn resume(record: &Value, folder: &str, checkpoint: &Value, spec: &Value, keep: Option<i64>, read: Option<&mut dyn FnMut(&Session)>) -> Result<(Value, Option<Kept>), String> {
    let tick = checkpoint.get("tick").and_then(Value::as_int).ok_or("the checkpoint names no tick")?;
    let start = list(record, "frontiers").first().and_then(|f| f.get("tick")).and_then(Value::as_int).ok_or("the record holds no frontier")?;
    let stand = checkpoint.get("stand").cloned().unwrap_or(Value::Null);
    let upto = |key: &str| -> Vec<Value> { list(record, key).iter().filter(|x| x.get("tick").and_then(Value::as_int).map_or(false, |t| t <= tick)).cloned().collect() };
    // The history rows of one component that were there when the checkpoint was made.
    let rows = |component: &str| -> Vec<Value> {
        let n = stand.get("journal").and_then(|j| j.get(component)).and_then(Value::as_int).unwrap_or(0).max(0) as usize;
        list(record, "events").iter().filter(|r| text(r, "component") == component).take(n).cloned().collect()
    };
    // The report's ticks up to the checkpoint. What became of an intent the host carried out is the carried-on
    // run's to say: the record's report says what became of it by the record's own end.
    let mut ticks: Vec<Value> = record.get("report").map(|r| list(r, "ticks").iter().filter(|t| t.get("tick").and_then(Value::as_int).map_or(false, |n| n <= tick)).cloned().collect()).unwrap_or_default();
    for t in ticks.iter_mut() {
        if let Some(Value::List(intents)) = map_mut(t).and_then(|m| m.get_mut("intents")) {
            for i in intents.iter_mut().filter(|i| text(i, "route") == "host") {
                if let Some(m) = map_mut(i) {
                    m.insert("status".into(), "host".into());
                }
            }
        }
    }
    let from = From {
        start,
        tick,
        block: checkpoint.get("block").cloned().unwrap_or(Value::Null),
        hashes: checkpoint.get("hashes").cloned().unwrap_or(Value::Null),
        ticks,
        agency: rows("agency"),
        narrative: rows("narrative"),
        host: rows("host"),
        frontiers: upto("frontiers"),
        checkpoints: upto("checkpoints"),
        stand,
    };
    let manifest = record.get("manifest").cloned().unwrap_or(Value::Null);
    let seed = manifest.get("seed").and_then(Value::as_int).unwrap_or(1).max(0) as u64;
    let graphs = graph_ids(record).map_err(|d| format!("{}: {}", d.path, d.message))?;
    // A run carried on may stop where it starts: the state at the checkpoint itself is read that way.
    let until = spec.get("until").and_then(Value::as_int).unwrap_or(1).max(0);
    let host = record.get("host").cloned().unwrap_or(Value::Null);
    run_session(&host, spec, folder, text(record, "world_id"), graphs, seed, until, manifest, Plan { keep, from: Some(from), read })
}

/// Runs a recorded run again from the export's beginning, in a session of its own (`folder` holds the record's
/// export, as `materialise` writes it), as `spec` says, and lets `read` read the session where it stops. A world
/// opened from the export, never loaded, can give the frontier of every tick it ran.
pub(crate) fn rerun(record: &Value, folder: &str, spec: &Value, read: &mut dyn FnMut(&Session)) -> Result<Value, String> {
    let manifest = record.get("manifest").cloned().unwrap_or(Value::Null);
    let seed = manifest.get("seed").and_then(Value::as_int).unwrap_or(1).max(0) as u64;
    let graphs = graph_ids(record).map_err(|d| format!("{}: {}", d.path, d.message))?;
    let until = spec.get("until").and_then(Value::as_int).unwrap_or(1).max(0);
    let host = record.get("host").cloned().unwrap_or(Value::Null);
    run_session(&host, spec, folder, text(record, "world_id"), graphs, seed, until, manifest, Plan { keep: None, from: None, read: Some(read) }).map(|(report, _)| report)
}

/// One slot's journal over the whole run, as history rows. A loaded session's journal may start afresh (the
/// agency's is not in its checkpoint), so what was read before a load is kept, and a loaded session's journal is
/// read from where it stood at the load.
#[derive(Default)]
struct Log {
    rows: Vec<Value>,
    cursor: u64,
}

impl Log {
    /// The entries the slot's journal gained since it was last read, through the contract as a host reads them.
    fn gained(&mut self, s: &Session, slot: &str) -> Vec<Value> {
        let mut out = Vec::new();
        while let Ok(page) = s.provider_events(slot, self.cursor, 4096) {
            let events = list(&page, "events");
            let next = page.get("next_cursor").and_then(Value::as_int).unwrap_or(0).max(0) as u64;
            out.extend(events.iter().cloned());
            if events.is_empty() || next <= self.cursor {
                break;
            }
            self.cursor = next;
        }
        out
    }

    fn read(&mut self, s: &Session, slot: &str) {
        let gained = self.gained(s, slot);
        self.rows.extend(gained.iter().map(|e| journal_row(slot, e)));
    }

    /// After a load: what the loaded session's journal holds is in the rows already.
    fn skip(&mut self, s: &Session, slot: &str) {
        self.cursor = 0;
        let _ = self.gained(s, slot);
    }
}

/// A journal entry as a row of the history.
fn journal_row(component: &str, e: &Value) -> Value {
    let field = |k: &str| e.get(k).cloned().unwrap_or(Value::Null);
    let ids = |k: &str| e.get(k).filter(|v| v.as_list().is_some()).cloned().unwrap_or(Value::List(Vec::new()));
    Value::map([
        ("component", component.into()),
        ("tick", field("tick")),
        ("id", field("event_id")),
        ("type", field("type")),
        ("actor", field("actor_id")),
        ("entities", ids("subject_ids")),
        ("correlation", field("correlation_id")),
        ("causes", ids("cause_event_ids")),
        ("intent", Value::Null),
        ("occurrence", Value::Null),
        ("payload", field("payload")),
    ])
}

/// A call the stand-in host made, as a row of the history: `when` is "before" the tick's step (a step of the run)
/// or "after" it (an answer to what the tick asked of the host).
fn host_row(tick: i64, when: &str, call: &str, id: &str, actor: &str, intent: Option<&str>, payload: Value) -> Value {
    let s = |x: &str| if x.is_empty() { Value::Null } else { x.into() };
    Value::map([
        ("component", "host".into()),
        ("tick", tick.into()),
        ("when", when.into()),
        ("id", s(id)),
        ("type", call.into()),
        ("actor", s(actor)),
        ("entities", Value::List(Vec::new())),
        ("correlation", Value::Null),
        ("causes", Value::List(Vec::new())),
        ("intent", intent.map_or(Value::Null, Value::from)),
        ("occurrence", Value::Null),
        ("payload", payload),
    ])
}

/// Where a session stands: {tick, world, hashes}: the world's frontier and each component's canonical state hash.
fn frontier_row(s: &Session) -> Result<Value, String> {
    Ok(Value::map([("tick", s.tick().into()), ("world", s.world_frontier().map_err(|e| e.message)?.to_value()), ("hashes", s.state_hashes())]))
}

/// One value of a world's authoritative state, asked through the contract as a host asks.
fn world_value(s: &Session, q: nexus::SharedQuery) -> Option<Value> {
    s.query("world", &q.to_value()).ok().and_then(|p| list(&p, "items").first().and_then(|i| i.get("value")).cloned())
}

/// The accounts an entity holds (or the one account named).
fn accounts_of<'a>(world: &'a edict::World, who: &str) -> Vec<&'a edict::state::Account> {
    let Some(who) = world.state().label(who) else { return Vec::new() };
    world.state().accounts.iter().filter(|a| a.id == who || a.owner == who).collect()
}

/// What those accounts hold of a resource together: nothing of one the world has never met.
fn held_of(world: &edict::World, accounts: &[&edict::state::Account], resource: &str) -> i64 {
    world.state().label(resource).map_or(0, |r| accounts.iter().map(|a| a.balance(r)).sum())
}

/// The goal each actor pursues, as the agency answers its state query.
fn goals_of(s: &Session) -> BTreeMap<nexus::Text, Value> {
    s.query("agency", &Value::map([])).ok().map(|p| list(&p, "items").iter().map(|a| (text(a, "agent_id").into(), a.get("current_goal").cloned().unwrap_or(Value::Null))).collect()).unwrap_or_default()
}

/// A plan an actor holds, as the report shows it.
fn plan_value(p: &animus::motivation::ActivePlan) -> Value {
    Value::map([("goal", p.goal_id.as_str().into()), ("steps", Value::List(p.steps.iter().map(|x| x.as_str().into()).collect())), ("next_step", (p.next_step as i64).into()), ("valid", p.valid.into())])
}

/// One value of a session's state, asked as an expectation names it: `attribute` (`entity`, `key`), `fact`
/// (`subject`, `predicate`), `balance` (`entity` or `account`, `resource`), `goal` (`actor`), `plan` (`actor`),
/// `belief` (`actor`, `fact`) and `development` (the instances of `graph`, or of every graph). Null where the state
/// holds none.
pub(crate) fn read_state(s: &Session, q: &Value) -> Result<Value, String> {
    let need = |k: &str| -> Result<&str, String> { Some(text(q, k)).filter(|v| !v.is_empty()).ok_or_else(|| format!("UNSUPPORTED_QUERY: a {} query names its {k}", text(q, "kind"))) };
    Ok(match text(q, "kind") {
        "attribute" => world_value(s, nexus::SharedQuery::EntityAttr { entity_id: need("entity")?.into(), key: need("key")?.into() }).unwrap_or(Value::Null),
        "fact" => world_value(s, nexus::SharedQuery::WorldFact { predicate: need("predicate")?.into(), subject: Some(need("subject")?.into()) }).unwrap_or(Value::Null),
        "balance" => {
            let who = if text(q, "account").is_empty() { need("entity")? } else { text(q, "account") };
            let resource = need("resource")?;
            let world = s.edict_world().ok_or("the session has no EDICT world to read a balance from")?;
            held_of(world, &accounts_of(world, who), resource).into()
        }
        "goal" => goals_of(s).remove(need("actor")?).unwrap_or(Value::Null),
        "plan" => {
            let actor = need("actor")?;
            s.animus_kernel().and_then(|k| k.plans.get(actor)).map_or(Value::Null, plan_value)
        }
        "belief" => {
            let actor = need("actor")?;
            let split = animus::content::split_fact(need("fact")?);
            split.and_then(|(subject, predicate)| s.animus_kernel().and_then(|k| k.beliefs.get(actor)).and_then(|b| b.belief(subject, predicate))).map_or(Value::Null, |b| b.value)
        }
        "development" => Value::List(developments(s).0.into_iter().filter(|i| text(q, "graph").is_empty() || text(i, "graph") == text(q, "graph")).collect()),
        other => return Err(format!("UNSUPPORTED_QUERY: {other:?} is not a state query (attribute, fact, balance, goal, plan, belief, development)")),
    })
}

/// The world's own causal lineage of a value it holds (EDICT 20): the events about what an `attribute`, `fact` or
/// `balance` query names, as the world's historical query gives them at the session's frontier. Empty for a query
/// of another kind.
/// The world's own causal lineage of the value a query reads, at the session's frontier: what the world names as
/// the events about what holds the value. A query the world does not hold, or a session with no world, names none.
/// The world may refuse the frontier (EDICT: a world loaded from a checkpoint saved after inputs were accepted at its
/// tick cannot reconstruct that tick's frontier); the refusal is returned, not taken for an empty lineage.
pub(crate) fn world_lineage(s: &Session, q: &Value) -> Result<Vec<Value>, String> {
    // The world's own query for what the value is held in: the entity, the fact records of the subject and
    // predicate, the accounts of the holder.
    let query = match text(q, "kind") {
        "attribute" => Value::map([("kind", "entity".into()), ("id", text(q, "entity").into())]),
        "fact" => Value::map([("kind", "records".into()), ("collection", "facts".into()), ("field", "subject".into()), ("equals", text(q, "subject").into())]),
        "balance" if text(q, "account").is_empty() => Value::map([("kind", "accounts".into()), ("owner", text(q, "entity").into())]),
        "balance" => Value::map([("kind", "account".into()), ("id", text(q, "account").into())]),
        _ => return Ok(Vec::new()),
    };
    let Some(world) = s.edict_world() else { return Ok(Vec::new()) };
    let mut found = world.query_at_frontier(s.tick(), &query, &nexus::Observer::unrestricted(HOST_ISSUER)).map_err(|e| format!("{:?}: {}", e.code, e.message))?;
    if text(q, "kind") == "fact" {
        // Of the subject's fact records, those of the predicate asked about.
        found.page.items.retain(|f| text(f, "predicate") == text(q, "predicate"));
        let ids: BTreeSet<&str> = found.page.items.iter().map(|f| text(f, "id")).filter(|i| !i.is_empty()).collect();
        found.lineage.retain(|l| world.events().iter().any(|e| e.event_id == l.event_id && e.subject_ids.iter().any(|x| ids.contains(x.as_str()))));
    }
    // The world names the events about what the query found; a query that found nothing names none.
    if query.get("id").is_none() && !found.page.items.iter().any(|i| !text(i, "id").is_empty()) {
        return Ok(Vec::new());
    }
    Ok(found.lineage.iter().map(|l| Value::map([("event", l.event_id.as_str().into()), ("tick", l.tick.into()), ("type", l.event_type.as_str().into()), ("correlation", l.correlation_id.as_deref().map_or(Value::Null, Value::from))])).collect())
}

/// The actors of a session with the goal each pursues: {actor, entity, goal}.
pub(crate) fn actors_state(s: &Session) -> Value {
    let goals = goals_of(s);
    Value::List(s.actors().as_list().unwrap_or(&[]).iter().map(|a| Value::map([("actor", a.get("actor").cloned().unwrap_or(Value::Null)), ("entity", a.get("entity").cloned().unwrap_or(Value::Null)), ("goal", goals.get(text(a, "actor")).cloned().unwrap_or(Value::Null))])).collect())
}

/// The developments of a session as the report shows them.
pub(crate) fn developments_state(s: &Session) -> Value {
    Value::List(developments(s).0)
}

/// A command pasted among graph IDs used to disappear before execution. Validate
/// the list and each ID at the same boundary for projects and recorded runs.
fn graph_ids(spec: &Value) -> Result<Vec<String>, crate::world::Diagnostic> {
    use crate::world::{Diagnostic, Severity};
    let Some(graphs) = spec.get("graphs") else { return Ok(Vec::new()) };
    let path = match text(spec, "id") {
        "" => "graphs".to_string(),
        id => format!("living_runs/{id}/graphs"),
    };
    let Value::List(graphs) = graphs else {
        return Err(Diagnostic::new(Severity::Error, "editor", "INVALID_FIELD", path, "graphs must be a list of graph IDs"));
    };
    graphs.iter().enumerate().map(|(i, g)| {
        g.as_str().filter(|id| !id.trim().is_empty()).map(str::to_owned).ok_or_else(|| Diagnostic {
            repair: Some("put commands in steps and only graph IDs in graphs".into()),
            ..Diagnostic::new(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/#{i}"), "expected a nonempty graph ID")
        })
    }).collect()
}

pub(crate) fn check_lists(doc: &Value) -> Vec<crate::world::Diagnostic> {
    use crate::world::{Diagnostic, Severity};
    let mut out = Vec::new();
    if doc.get("living_runs").is_some_and(|v| v.as_list().is_none()) {
        return vec![Diagnostic::new(Severity::Error, "editor", "INVALID_FIELD", "living_runs", "living_runs must be a list of runs")];
    }
    for (i, run) in list(doc, "living_runs").iter().enumerate() {
        if run.as_map().is_none() {
            out.push(Diagnostic::new(Severity::Error, "editor", "INVALID_FIELD", format!("living_runs/#{i}"), "expected a living run object"));
            continue;
        }
        if let Err(error) = graph_ids(run) {
            out.push(error);
        }
        for field in ["steps", "expect"] {
            if run.get(field).is_some_and(|v| v.as_list().is_none()) {
                out.push(Diagnostic::new(Severity::Error, "editor", "INVALID_FIELD",
                    format!("living_runs/{}/{field}", text(run, "id")), format!("{field} must be a list of objects")));
            }
        }
    }
    out
}

/// The project as a host loads it, exported to a folder of its own for the length of a run.
fn prepare(build: &Build, doc: &Value, spec: &Value, seed: Option<u64>) -> Result<Prepared, String> {
    if !uses(doc, "world") {
        return Err("a living run needs the world module".into());
    }
    let until = spec.get("until").and_then(Value::as_int).unwrap_or(1).max(1);
    let graphs = graph_ids(spec).map_err(|d| format!("{}: {}", d.path, d.message))?;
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
    // What ran, for the report: the hashes the export's own manifest and lock carry (SCRIBE 20, 25).
    let content = crate::imports::manifest(build, doc)?;
    let lock = build.imports.lock(&content.pack_id);
    let project = doc.get("project").cloned().unwrap_or(Value::Null);
    let packages = Value::map([
        ("project", text(&project, "id").into()),
        ("version", text(&project, "version").into()),
        ("run", text(spec, "id").into()),
        ("seed", (seed as i64).into()),
        ("package_hashes", Value::Map(content.definitions.iter().map(|(file, hash)| (file.into(), hash.as_str().into())).collect())),
        ("content_hash", content.content_hash.as_str().into()),
        ("lock_hash", lock.get("lockfile_hash").cloned().unwrap_or(Value::Null)),
    ]);
    Ok(Prepared { export, world_id, graphs, seed, until, packages })
}

/// The bounds a counting expectation states, as data and in words.
fn bounds(e: &Value) -> (Value, String) {
    let (min, max) = (e.get("min").and_then(Value::as_int), e.get("max").and_then(Value::as_int));
    let words = match (min, max) {
        (Some(a), Some(b)) if a == b => format!("exactly {a}"),
        (Some(a), Some(b)) => format!("between {a} and {b}"),
        (Some(a), None) => format!("at least {a}"),
        (None, Some(b)) => format!("at most {b}"),
        (None, None) => "any number".to_string(),
    };
    let mut m = BTreeMap::new();
    if let Some(a) = min {
        m.insert("min".into(), a.into());
    }
    if let Some(b) = max {
        m.insert("max".into(), b.into());
    }
    (Value::Map(m.into()), words)
}

/// The filters an expectation states among `keys`, in words: " with action action:seize, ok true".
fn with(e: &Value, keys: &[&str]) -> String {
    let said: Vec<String> = keys.iter().filter_map(|k| e.get(k).map(|v| format!("{k} {}", v.as_str().map_or_else(|| json::encode(v), str::to_string)))).collect();
    if said.is_empty() {
        String::new()
    } else {
        format!(" with {}", said.join(", "))
    }
}

/// What an expectation about one value wants of it, as data and in words: that it equals a value, is absent, or is
/// there at all.
fn wanted(e: &Value) -> (Value, String) {
    if e.get("absent") == Some(&Value::Bool(true)) {
        return (Value::map([("absent", true.into())]), "is absent".into());
    }
    match e.get("equals") {
        Some(v) => (v.clone(), format!("equals {}", json::encode(v))),
        None => (Value::map([("present", true.into())]), "is present".into()),
    }
}

/// Whether the value an expectation reads is as it wants: absent, equal to `equals`, or there at all.
fn holds(e: &Value, held: Option<&Value>) -> bool {
    match (e.get("absent") == Some(&Value::Bool(true)), held) {
        (true, h) => h.is_none(),
        (false, Some(v)) => e.get("equals").map_or(true, |w| w == v),
        (false, None) => false,
    }
}

/// The state of the conditional developments as the narrative holds it, read through the contract: each instance
/// with its occurrences, obligations and disclosures, in the report's terms; and which occurrence made each request.
fn developments(s: &Session) -> (Vec<Value>, BTreeMap<String, String>) {
    let state = s.query("narrative", &Value::map([])).ok().and_then(|p| list(&p, "items").first().cloned()).unwrap_or(Value::Null);
    let made_by: BTreeMap<String, String> = state.get("outbox").and_then(Value::as_map).into_iter().flatten().map(|(id, r)| (id.into(), text(r, "occurrence_id").to_string())).collect();
    let field = |v: &Value, k: &str| v.get(k).cloned().unwrap_or(Value::Null);
    let instances = state
        .get("instances")
        .and_then(Value::as_map)
        .into_iter()
        .flatten()
        .map(|(id, i)| {
            let occurrences = list(i, "occurrences")
                .iter()
                .map(|o| Value::map([("id", field(o, "id")), ("node", field(o, "node_id")), ("status", field(o, "status")), ("outcome", field(o, "outcome")), ("tick", field(o, "selected_tick")), ("requests", field(o, "request_ids"))]))
                .collect();
            let obligations = list(i, "obligations")
                .iter()
                .map(|o| {
                    Value::map([
                        ("id", field(o, "id")),
                        ("obligation", field(o, "definition_id")),
                        ("status", field(o, "status")),
                        ("disposition", field(o, "disposition")),
                        ("opened_by", field(o, "opening_occurrence_id")),
                        ("tick", field(o, "created_tick")),
                        ("deadline_tick", field(o, "deadline_tick")),
                    ])
                })
                .collect();
            let disclosures = list(i, "disclosures")
                .iter()
                .map(|x| {
                    Value::map([
                        ("id", field(x, "id")),
                        ("audience", field(x, "audience_id")),
                        ("content", field(x, "content_ref")),
                        ("request", field(x, "request_id")),
                        ("occurrence", made_by.get(text(x, "request_id")).map_or(Value::Null, |o| o.as_str().into())),
                        ("acknowledged", field(x, "acknowledged")),
                        ("tick", field(x, "ack_tick")),
                    ])
                })
                .collect();
            Value::map([
                ("instance", id.as_str().into()),
                ("graph", field(i, "graph_id")),
                ("status", field(i, "status")),
                ("outcome", field(i, "terminal_outcome")),
                ("occurrences", Value::List(occurrences)),
                ("obligations", Value::List(obligations)),
                ("disclosures", Value::List(disclosures)),
            ])
        })
        .collect();
    (instances, made_by)
}

/// One causal reference of a failed expectation: the tick, the actor's intent, the world's event and the
/// narrative's occurrence, null where the reference has none.
fn reference(tick: i64, intent: Option<&str>, world_event: Option<&str>, occurrence: Option<&str>) -> Value {
    let s = |x: Option<&str>| x.map_or(Value::Null, Value::from);
    Value::map([("tick", tick.into()), ("intent", s(intent)), ("world_event", s(world_event)), ("occurrence", s(occurrence))])
}

/// A reference to an entry of the agency's or the narrative's own journal (`{tick, event, type}`).
fn journal_reference(component: &str, entry: &Value, occurrence: Option<&str>) -> Value {
    let mut row = reference(entry.get("tick").and_then(Value::as_int).unwrap_or(0), None, None, occurrence);
    if let Value::Map(m) = &mut row {
        m.insert("journal".into(), Value::map([("component", component.into()), ("event", entry.get("event").cloned().unwrap_or(Value::Null)), ("type", entry.get("type").cloned().unwrap_or(Value::Null))]));
    }
    row
}

/// What ties the three journals together, for the causal references of a failed expectation: a world event names
/// the actor's intent whose correlation it carries (or a command the stand-in host submitted for that intent), and
/// the narrative occurrence whose request the world answered with it.
struct Causes<'a> {
    events: &'a [nexus::Shared<nexus::Event>],
    /// The intents the agency knows.
    intents: BTreeSet<String>,
    /// The commands the stand-in host submitted for an intent.
    host_commands: &'a BTreeMap<String, Vec<String>>,
    /// The tick each intent is reported at.
    intent_tick: BTreeMap<String, i64>,
    /// The world operation each narrative request was routed as.
    routed: &'a BTreeMap<String, String>,
    /// The occurrence that made each narrative request.
    made_by: &'a BTreeMap<String, String>,
    last_tick: i64,
}

impl Causes<'_> {
    fn intent_of(&self, x: &nexus::Event) -> Option<&str> {
        let c = x.correlation_id.as_deref()?;
        self.intents.get(c).map(String::as_str).or_else(|| self.host_commands.iter().find(|(_, cs)| cs.iter().any(|k| k == c)).map(|(i, _)| i.as_str()))
    }

    fn occurrence_of(&self, x: &nexus::Event) -> Option<&str> {
        self.routed.get(x.correlation_id.as_deref()?).and_then(|request| self.made_by.get(request)).map(String::as_str)
    }

    fn event(&self, x: &nexus::Event) -> Value {
        reference(x.tick, self.intent_of(x), Some(&x.event_id), self.occurrence_of(x))
    }

    fn events_where(&self, keep: impl Fn(&nexus::Event) -> bool) -> Vec<Value> {
        self.events.iter().filter(|x| keep(x)).map(|x| self.event(x)).collect()
    }

    /// The world events that carry an intent; an intent no event carries (the world refused it) is named alone.
    fn intent(&self, id: &str) -> Vec<Value> {
        let rows = self.events_where(|x| self.intent_of(x) == Some(id));
        if rows.is_empty() {
            vec![reference(self.intent_tick.get(id).copied().unwrap_or(self.last_tick), Some(id), None, None)]
        } else {
            rows
        }
    }

    /// The world events an occurrence's requests caused; an occurrence that caused none is named alone, at the
    /// tick it was selected.
    fn occurrence(&self, id: &str, tick: i64) -> Vec<Value> {
        let rows = self.events_where(|x| self.occurrence_of(x) == Some(id));
        if rows.is_empty() {
            vec![reference(tick, None, None, Some(id))]
        } else {
            rows
        }
    }

    /// Whether a world event is about an entity or a record: it is among its subjects, or its payload names it.
    fn about(x: &nexus::Event, id: &str) -> bool {
        x.subject_ids.iter().any(|s| s == id) || ["entity", "id", "individual"].iter().any(|k| x.payload.get(k).and_then(Value::as_str) == Some(id))
    }
}

/// The entities an expression names outright (`{"entity": "store:1"}`), for the references of a failed check.
fn named_entities(expr: &Value, out: &mut BTreeSet<String>) {
    match expr {
        Value::Map(m) => {
            for (k, v) in m {
                match v {
                    Value::Str(s) if k == "entity" => {
                        out.insert(s.to_string());
                    }
                    other => named_entities(other, out),
                }
            }
        }
        Value::List(l) => l.iter().for_each(|x| named_entities(x, out)),
        _ => {}
    }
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

#[allow(clippy::too_many_arguments)]
fn run_session(doc: &Value, spec: &Value, folder: &str, world_id: &str, graphs: Vec<String>, seed: u64, until: i64, packages: Value, mut plan: Plan) -> Result<(Value, Option<Kept>), String> {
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
    let save_load_at = spec.get("save_load_at").and_then(Value::as_int);
    let mut awaiting: Vec<Awaiting> = Vec::new();
    let mut settled: BTreeMap<String, bool> = BTreeMap::new();
    // The commands the stand-in host submitted for an intent: the world's events for them carry the intent.
    let mut host_commands: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // The world operation each narrative request was routed as: the world's events for it carry that operation.
    let mut routed: BTreeMap<String, String> = BTreeMap::new();
    let mut reloaded_at = Value::Null;
    let mut intent_log: Vec<Value> = Vec::new();
    let mut ticks = Vec::new();
    let mut step_no = 0usize;
    // The agency's and the narrative's journals over the whole run, the calls the stand-in host made, and (a recorded
    // run) where the run stood after each tick and the checkpoints made.
    let (mut agency_log, mut narrative_log) = (Log::default(), Log::default());
    let mut host_rows: Vec<Value> = Vec::new();
    let (mut frontiers, mut checkpoints): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    let from = plan.from.take();
    let resumed_at = from.as_ref().map(|f| f.tick);
    let (mut s, start) = match from {
        None => {
            let mut s = Session::open(folder, world_id, seed, None, &graphs).map_err(|e| e.message)?;
            attach(&mut s)?;
            // The actors see the world's setup (who is where, what is offered) when the project says so. Only here: a
            // loaded session keeps the cursor it saved.
            if doc.get("perceive_setup") == Some(&Value::Bool(true)) {
                s.perceive_setup().map_err(|e| e.message)?;
            }
            let start = s.tick();
            (s, start)
        }
        Some(from) => {
            // A session of its own, from the checkpoint's save: it must stand where the record says that frontier
            // stood, or nothing runs.
            let (mut s, _) = Session::load(folder, world_id, &from.block, None, false).map_err(|e| format!("CHECKPOINT_INVALID: the checkpoint at tick {} does not load: {}", from.tick, e.message))?;
            if s.tick() != from.tick || s.state_hashes() != from.hashes {
                return Err(format!("CHECKPOINT_INVALID: the checkpoint at tick {} loads to another state than the record holds for that frontier", from.tick));
            }
            // A save carries the action route; who becomes an actor is the host's to say again.
            if !rules.is_empty() {
                s.set_promotion_rules(&rules).map_err(|e| e.message)?;
            }
            // What the stand-in host was in the middle of, and what the record holds of the run so far.
            awaiting = list(&from.stand, "awaiting").iter().map(Awaiting::from_value).collect();
            settled = from.stand.get("settled").and_then(Value::as_map).map(|m| m.iter().filter_map(|(k, v)| Some((k.into(), v.as_bool()?))).collect()).unwrap_or_default();
            host_commands = from.stand.get("host_commands").and_then(Value::as_map).map(|m| m.iter().map(|(k, v)| (k.into(), v.as_list().unwrap_or(&[]).iter().filter_map(Value::as_str).map(str::to_string).collect())).collect()).unwrap_or_default();
            routed = from.stand.get("routed").and_then(Value::as_map).map(|m| m.iter().filter_map(|(k, v)| Some((k.into(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
            step_no = from.stand.get("step_no").and_then(Value::as_int).unwrap_or(0).max(0) as usize;
            intent_log = from.ticks.iter().flat_map(|t| list(t, "intents").iter().cloned()).collect();
            ticks = from.ticks;
            agency_log.rows = from.agency;
            narrative_log.rows = from.narrative;
            agency_log.skip(&s, "agency");
            narrative_log.skip(&s, "narrative");
            host_rows = from.host;
            frontiers = from.frontiers;
            checkpoints = from.checkpoints;
            (s, from.start)
        }
    };
    // What the stand-in host is in the middle of, as a checkpoint keeps it.
    fn stand(awaiting: &[Awaiting], settled: &BTreeMap<String, bool>, host_commands: &BTreeMap<String, Vec<String>>, routed: &BTreeMap<String, String>, step_no: usize, journal: (usize, usize, usize)) -> Value {
        Value::map([
            ("awaiting", Value::List(awaiting.iter().map(Awaiting::to_value).collect())),
            ("settled", Value::Map(settled.iter().map(|(k, v)| (k.into(), (*v).into())).collect())),
            ("host_commands", Value::Map(host_commands.iter().map(|(k, l)| (k.into(), Value::List(l.iter().map(|c| c.as_str().into()).collect()))).collect())),
            ("routed", Value::Map(routed.iter().map(|(k, v)| (k.into(), v.as_str().into())).collect())),
            ("step_no", (step_no as i64).into()),
            ("journal", Value::map([("agency", (journal.0 as i64).into()), ("narrative", (journal.1 as i64).into()), ("host", (journal.2 as i64).into())])),
        ])
    }
    // The session's save as a checkpoint of the record. The record keeps the session's recording once: a checkpoint
    // is the save without its copy of the record so far.
    fn checkpoint(s: &Session, stand: Value) -> Result<Value, String> {
        let mut block = s.save().map_err(|e| format!("saving the checkpoint at tick {}: {}", s.tick(), e.message))?;
        if let Some(m) = map_mut(&mut block) {
            m.insert("recording".into(), Value::Null);
        }
        Ok(Value::map([("tick", s.tick().into()), ("hashes", s.state_hashes()), ("block", block), ("stand", stand)]))
    }
    if plan.keep.is_some() {
        // The recording starts where this session starts: at the export's beginning, or at the checkpoint.
        s.start_recording().map_err(|e| e.message)?;
        if resumed_at.is_none() {
            agency_log.read(&s, "agency");
            narrative_log.read(&s, "narrative");
            frontiers.push(frontier_row(&s)?);
            checkpoints.push(checkpoint(&s, stand(&awaiting, &settled, &host_commands, &routed, step_no, (agency_log.rows.len(), narrative_log.rows.len(), host_rows.len())))?);
        }
    }
    let last = start + until;
    if s.tick() > last {
        return Err(format!("the run stops at tick {last}, before the checkpoint at tick {}", s.tick()));
    }

    let host = spec.get("host").cloned().unwrap_or(Value::Null);
    let intents_ok = text(&host, "intents") != "fail";
    let requests_ok = matches!(text(&host, "requests"), "" | "completed" | "complete");
    // The world has run its setup by now; a step before the first tick the run steps would never happen.
    let first = start + 1;
    if let Some(early) = list(spec, "steps").iter().find(|x| x.get("tick").and_then(Value::as_int).map_or(true, |t| t < first)) {
        return Err(format!("a step at tick {} is before the run's first tick, {first} (the world's setup runs at tick 1)", early.get("tick").and_then(Value::as_int).unwrap_or(0)));
    }
    // The kernel events the tick reports have covered so far (a lease change is reported once).
    let mut seen_events = s.animus_kernel().map_or(0, |k| k.event_log.len());
    let mut start_events = seen_events;
    while s.tick() < last {
        let tick = s.tick() + 1;
        for st in list(spec, "steps").iter().filter(|x| x.get("tick").and_then(Value::as_int) == Some(tick)) {
            step_no += 1;
            let at = |e: NexusError| format!("step at tick {tick} ({} {}): {}", text(st, "kind"), text(st, "actor"), e.message);
            match text(st, "kind") {
                "claim" => {
                    s.claim(text(st, "actor"), text(st, "executor")).map_err(at)?;
                    host_rows.push(host_row(tick, "before", "claim", "", text(st, "actor"), None, Value::map([("executor", text(st, "executor").into())])));
                    continue;
                }
                "release" => {
                    release(&mut s, text(st, "actor"), st.get("report").unwrap_or(&Value::Null)).map_err(at)?;
                    host_rows.push(host_row(tick, "before", "release", "", text(st, "actor"), None, Value::map([("report", st.get("report").cloned().unwrap_or(Value::Null))])));
                    continue;
                }
                "demand" => {
                    // How closely an actor is watched is the actor engine's observation demand (ANIMUS 12), set
                    // through the session as a game's host sets it.
                    s.set_observation_demand(text(st, "actor"), st.get("demand").and_then(Value::as_int).unwrap_or(0)).map_err(at)?;
                    host_rows.push(host_row(tick, "before", "demand", "", text(st, "actor"), None, Value::map([("demand", st.get("demand").cloned().unwrap_or(Value::Int(0)))])));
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
            host_rows.push(host_row(tick, "before", "submit", text(&cmd, "id"), "", None, Value::map([("command", text(st, "command").into()), ("params", cmd.get("params").cloned().unwrap_or(Value::Null))])));
        }
        let first_event = s.edict_world().map_or(0, |w| w.events().len());
        let report = s.step_tick(tick, DEFAULT_BUDGET as usize).map_err(|e| e.message)?;
        for r in list(&report, "routed_requests") {
            routed.insert(text(r, "operation_id").to_string(), text(r, "request_id").to_string());
        }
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
            let actor = s.explain(&w.intent).ok().and_then(|v| v.get("actor").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
            host_rows.push(host_row(tick, "after", "outcome", &w.intent, &actor, Some(&w.intent), Value::map([("ok", ok.into()), ("code", code.as_str().into()), ("measures", w.measures.clone())])));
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
                host_rows.push(host_row(tick, "after", "submit", &cid, text(&i, "actor"), Some(&id), Value::map([("command", text(c, "command").into()), ("params", cmd.get("params").cloned().unwrap_or(Value::Null))])));
                commands.push(cid);
            }
            if commands.is_empty() || !ok {
                host_rows.push(host_row(tick, "after", "outcome", &id, text(&i, "actor"), Some(&id), Value::map([("ok", ok.into()), ("code", code.into()), ("measures", measures.clone())])));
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
            host_rows.push(host_row(tick, "after", "outcome", text(&r, "request_id"), "", None, Value::map([("ok", requests_ok.into()), ("code", (if requests_ok { "OK" } else { "HOST_REFUSED" }).into()), ("request", r.get("action_type").cloned().unwrap_or(Value::Null))])));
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
                    ("id", e.get("event_id").cloned().unwrap_or(Value::Null)),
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
                // How the composition routed it, where it says (NEXUS 14): a request put to an actor's decision
                // authority and refused is `refused:<reason>`, so a run says why nothing reached the world.
                Value::map([("request", r.get("request_id").cloned().unwrap_or(Value::Null)), ("completed", completed.into()), ("outcome", r.get("outcome").cloned().unwrap_or(Value::Null))])
            })
            .collect();
        let (projections, news) = match s.edict_world() {
            Some(w) => (
                Value::Map(w.content().projections.iter().map(|p| (p.id.as_str().into(), w.projection(&p.id))).collect()),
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
            let beliefs: Vec<Value> = k.beliefs.iter().map(|(actor, bs)| Value::map([("actor", actor.as_str().into()), ("beliefs", Value::Map(bs.beliefs().iter().map(|b| (format!("{}.{}", b.subject, b.predicate).into(), json::encode(&b.value).into())).collect()))])).collect();
            m.insert("beliefs".into(), Value::List(beliefs));
        }
        ticks.push(tick_row);
        if save_load_at == Some(tick) {
            // The run carries on from a session loaded from its own save.
            let before = (s.world_hash(), s.actors(), s.telemetry());
            agency_log.read(&s, "agency");
            narrative_log.read(&s, "narrative");
            let block = s.save().map_err(|e| format!("saving after tick {tick}: {}", e.message))?;
            let (loaded, _) = Session::load(folder, world_id, &block, None, false).map_err(|e| format!("loading the save made after tick {tick}: {}", e.message))?;
            if (loaded.world_hash(), loaded.actors(), loaded.telemetry()) != before {
                return Err(format!("the save made after tick {tick} does not load to the same world, actors and outcomes"));
            }
            s = loaded;
            attach(&mut s)?;
            agency_log.skip(&s, "agency");
            narrative_log.skip(&s, "narrative");
            seen_events = s.animus_kernel().map_or(0, |k| k.event_log.len());
            reloaded_at = tick.into();
        }
        if let Some(every) = plan.keep {
            frontiers.push(frontier_row(&s)?);
            if (tick - start) % every == 0 || tick >= last {
                agency_log.read(&s, "agency");
                narrative_log.read(&s, "narrative");
                checkpoints.push(checkpoint(&s, stand(&awaiting, &settled, &host_commands, &routed, step_no, (agency_log.rows.len(), narrative_log.rows.len(), host_rows.len())))?);
            }
        }
    }
    agency_log.read(&s, "agency");
    narrative_log.read(&s, "narrative");
    if let Some(read) = plan.read.as_mut() {
        read(&s);
    }
    let recording = match plan.keep {
        Some(_) => Some(s.export_recording().map_err(|e| e.message)?),
        None => None,
    };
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
    let field = |v: &Value, k: &str| v.get(k).cloned().unwrap_or(Value::Null);
    // The agency's own record of what its actors chose and the narrative's own journal, read through the contract.
    let decisions: Vec<Value> = agency_log
        .rows
        .iter()
        .map(|e| {
            Value::map([
                ("tick", field(e, "tick")),
                ("event", field(e, "id")),
                ("type", field(e, "type")),
                ("actor", field(e, "actor")),
                ("about", field(e, "correlation")),
                ("reason", e.get("payload").and_then(|p| p.get("reason")).cloned().unwrap_or(Value::Null)),
            ])
        })
        .collect();
    let narrative_journal: Vec<Value> = narrative_log
        .rows
        .iter()
        .map(|e| {
            Value::map([
                ("tick", field(e, "tick")),
                ("event", field(e, "id")),
                ("type", field(e, "type")),
                ("instance", list(e, "entities").first().cloned().unwrap_or(Value::Null)),
                ("occurrence", field(e, "correlation")),
            ])
        })
        .collect();
    // The developments as the narrative holds them, and the goal each actor pursues as the agency says.
    let (instances, made_by) = developments(&s);
    let goals = goals_of(&s);
    // One value of the world's authoritative state, asked through the contract as a host asks.
    let ask = |q: nexus::SharedQuery| -> Option<Value> { world_value(&s, q) };

    // Expectations.
    struct Verdict {
        passed: bool,
        observed: Value,
        /// The component whose state the expectation reads.
        component: &'static str,
        condition: String,
        expected: Value,
        /// The causal references, used only if the expectation failed.
        trace: Vec<Value>,
    }
    fn strings(v: &Value, out: &mut BTreeSet<String>) {
        match v {
            Value::Str(s) => {
                out.insert(s.to_string());
            }
            Value::List(l) => l.iter().for_each(|x| strings(x, out)),
            Value::Map(m) => m.values().for_each(|x| strings(x, out)),
            _ => {}
        }
    }
    let mut state = world.state().clone();
    let all_events = world.events();
    let causes = Causes {
        events: all_events,
        intents: kernel.map(|k| k.intents.keys().cloned().collect()).unwrap_or_default(),
        host_commands: &host_commands,
        // The tick each intent is reported at.
        intent_tick: ticks.iter().flat_map(|t| list(t, "intents").iter().filter_map(|i| Some((text(i, "intent").to_string(), t.get("tick").and_then(Value::as_int)?)))).collect(),
        routed: &routed,
        made_by: &made_by,
        last_tick: s.tick(),
    };
    let frontier = Value::map([("tick", s.tick().into()), ("world_events", (all_events.len() as i64).into())]);
    let pay = |x: &nexus::Event, k: &str| -> Option<String> { x.payload.get(k).and_then(Value::as_str).map(str::to_string) };
    // The references to whatever names one of these ids: a world event whose id it is.
    let named_events = |values: &[&Value]| -> Vec<Value> {
        let mut ids = BTreeSet::new();
        values.iter().for_each(|v| strings(v, &mut ids));
        causes.events_where(|x| ids.contains(&x.event_id))
    };
    let of_graph = |e: &Value| -> Vec<&Value> { instances.iter().filter(|i| text(e, "graph").is_empty() || text(i, "graph") == text(e, "graph")).collect() };
    let occurrence_rows = |o: &Value| causes.occurrence(text(o, "id"), o.get("tick").and_then(Value::as_int).unwrap_or(causes.last_tick));
    let occurrence_by_id = |id: &str| instances.iter().flat_map(|i| list(i, "occurrences").iter()).find(|o| text(o, "id") == id);
    // The agency's journal entries for an actor of one family (goal. or plan.), as references.
    let decision_rows = |actor: &str, family: &str| -> Vec<Value> { decisions.iter().filter(|d| text(d, "actor") == actor && text(d, "type").starts_with(family)).map(|d| journal_reference("agency", d, None)).collect() };
    // The evidence of a failed expectation about intents or outcomes: the ticks, each intent counted with its actor and
    // the tick it is reported at, and the world events that carry it: those whose correlation is the intent, or a
    // command the stand-in host submitted for it.
    let evidence_of = |counted: &[&Value]| {
        let intents: Vec<Value> = counted
            .iter()
            .map(|i| {
                let id = text(i, "intent");
                let events: Vec<Value> = all_events.iter().filter(|x| causes.intent_of(x) == Some(id)).map(|x| x.event_id.as_str().into()).collect();
                Value::map([("intent", id.into()), ("actor", i.get("actor").cloned().unwrap_or(Value::Null)), ("tick", causes.intent_tick.get(id).map_or(Value::Null, |t| (*t).into())), ("events", Value::List(events))])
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
        let (count, count_words) = bounds(e);
        let verdict = match text(e, "kind") {
            "event_count" => {
                // One event type, or several in event_types counted together.
                let types: Vec<&str> = match e.get("event_types").and_then(Value::as_list) {
                    Some(l) => l.iter().filter_map(Value::as_str).collect(),
                    None => vec![text(e, "event_type")],
                };
                let hits: Vec<&nexus::Event> = all_events.iter().filter(|x| types.contains(&x.event_type.as_str())).map(|e| &**e).collect();
                let n = hits.len() as i64;
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "world", condition: format!("count of events of type {} is {count_words}", types.join(" or ")), expected: count, trace: hits.iter().map(|x| causes.event(x)).collect() }
            }
            "intent_count" => {
                // The intents for the action, the actor and the goal named; among them, those with the status and
                // the route.
                let named: Vec<&Value> = intent_log
                    .iter()
                    .filter(|i| (text(e, "action").is_empty() || text(i, "action") == text(e, "action")) && (text(e, "actor").is_empty() || text(i, "actor") == text(e, "actor")))
                    .filter(|i| text(e, "goal").is_empty() || i.get("basis").map(|b| text(b, "goal")) == Some(text(e, "goal")))
                    .collect();
                let hits: Vec<&Value> = named.iter().copied().filter(|i| (text(e, "status").is_empty() || text(i, "status") == text(e, "status")) && (text(e, "route").is_empty() || text(i, "route") == text(e, "route"))).collect();
                let n = hits.len() as i64;
                // What it counted; when it counted nothing, the intents there were for that action, actor and goal.
                let trace = (if hits.is_empty() { &named } else { &hits }).iter().flat_map(|i| causes.intent(text(i, "intent"))).collect();
                counted = Some(hits);
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "agency", condition: format!("count of intents{} is {count_words}", with(e, &["action", "actor", "goal", "status", "route"])), expected: count, trace }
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
                let condition = format!(
                    "every tick{} has an event of type {}{}",
                    from.map_or(String::new(), |f| format!(" from {f}")),
                    types.join(" or "),
                    if unless.is_empty() { String::new() } else { format!(", unless it has {}", unless.join(" or ")) }
                );
                // The ticks without one.
                let trace = missing.iter().filter_map(Value::as_int).map(|t| reference(t, None, None, None)).collect();
                Verdict { passed: missing.is_empty(), observed: Value::map([("ticks", Value::List(read)), ("ticks_without", Value::List(missing))]), component: "world", condition, expected: Value::map([("ticks_without", Value::List(vec![]))]), trace }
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
                let citing = wanted.iter().filter(|i| cites(i)).count() as i64;
                Verdict {
                    passed: ok,
                    observed: Value::map([("intents", Value::from(wanted.len() as i64)), ("citing", Value::from(citing))]),
                    component: "agency",
                    condition: format!("every intent{} cites a belief about {}", with(e, &["action", "status"]), text(e, "predicate")),
                    expected: Value::map([("intents", Value::map([("min", 1.into())])), ("citing", "every intent".into())]),
                    // The intents that do not cite it.
                    trace: wanted.iter().filter(|i| !cites(i)).flat_map(|i| causes.intent(text(i, "intent"))).collect(),
                }
            }
            "condition_met" => {
                // How many times the condition started holding during the run.
                let hits: Vec<&nexus::Event> = all_events.iter().filter(|x| x.event_type == "world.condition_met" && x.payload.get("condition") == Some(&Value::from(text(e, "condition")))).map(|e| &**e).collect();
                let n = hits.len() as i64;
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "world", condition: format!("count of times condition {} started holding is {count_words}", text(e, "condition")), expected: count, trace: hits.iter().map(|x| causes.event(x)).collect() }
            }
            "belief" => {
                // What an actor believes about fact (subject.predicate) at the end of the run.
                let split = animus::content::split_fact(text(e, "fact"));
                let belief = split.and_then(|(s, p)| kernel.and_then(|k| k.beliefs.get(text(e, "actor"))).and_then(|b| b.belief(s, p)));
                let held = belief.as_ref().map(|b| b.value.clone());
                let (expected, words) = wanted(e);
                // What the belief was learned from: the world events its evidence names, else the world's changes of
                // that attribute, else the tick the belief was last set.
                let mut trace = belief.as_ref().map(|b| named_events(&[&b.evidence])).unwrap_or_default();
                if let (true, Some((subject, predicate))) = (trace.is_empty(), split) {
                    trace = causes.events_where(|x| x.event_type == "entity.attribute_set" && pay(x, "entity").as_deref() == Some(subject) && pay(x, "key").as_deref() == Some(predicate));
                }
                if let (true, Some(b)) = (trace.is_empty(), &belief) {
                    trace.push(reference(b.updated_tick, None, None, None));
                }
                Verdict { passed: holds(e, held.as_ref()), observed: held.unwrap_or(Value::Null), component: "agency", condition: format!("belief of {} about {} {words}", text(e, "actor"), text(e, "fact")), expected, trace }
            }
            "actor_count" => {
                // Actors bound to a world individual at the end of the run, optionally of one archetype.
                let n = list(&Value::map([("a", identity.clone())]), "a")
                    .iter()
                    .filter(|a| text(e, "archetype").is_empty() || kernel.and_then(|k| k.agents.get(text(a, "actor"))).map_or(false, |r| r.archetype == text(e, "archetype")))
                    .filter(|a| text(e, "entity").is_empty() || text(a, "entity") == text(e, "entity"))
                    .count() as i64;
                // The world events that made someone an actor during the run.
                let made: Vec<String> = ticks.iter().flat_map(|t| list(t, "promoted").iter().map(|p| text(p, "event_id").to_string())).collect();
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "agency", condition: format!("count of actors{} is {count_words}", with(e, &["archetype", "entity"])), expected: count, trace: causes.events_where(|x| made.contains(&x.event_id)) }
            }
            "fidelity" => {
                let f = fidelity(kernel, text(e, "actor"));
                let keys = ["profile", "executor", "claimed"];
                // The times the actor changed hands or profile, as the actor engine recorded them.
                let trace = kernel.map(|k| k.event_log.iter().filter(|x| x.entity == text(e, "actor") && x.event_type == "fidelity.changed").map(|x| reference(x.tick, None, None, None)).collect()).unwrap_or_default();
                Verdict {
                    passed: f != Value::Null && matches(&f, e, &keys),
                    observed: f,
                    component: "agency",
                    condition: format!("level of detail of {}{}", text(e, "actor"), with(e, &keys)),
                    expected: Value::Map(keys.iter().filter_map(|k| e.get(k).map(|v| (k.into(), v.clone()))).collect()),
                    trace,
                }
            }
            "report_count" => {
                // News worded by the world's report templates; with individual, only what that individual could tell.
                let who = Some(text(e, "individual")).filter(|i| !i.is_empty());
                let observer = match who {
                    Some(i) => nexus::Observer::scoped(i, &[]),
                    None => nexus::Observer::unrestricted(HOST_ISSUER),
                };
                let hits: Vec<Value> = edict::diagnostics::content_reports(world, 0, &observer).iter().map(edict::Report::to_value).filter(|r| text(e, "report").is_empty() || text(r, "template_id") == text(e, "report")).collect();
                let n = hits.len() as i64;
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "world", condition: format!("count of reports{} is {count_words}", with(e, &["report", "individual"])), expected: count, trace: named_events(&hits.iter().collect::<Vec<_>>()) }
            }
            "assignment_count" => {
                let keys = ["status", "recipient", "target", "issuer"];
                let hits: Vec<&Value> = assignments.as_list().unwrap_or(&[]).iter().filter(|a| matches(a, e, &keys)).collect();
                let n = hits.len() as i64;
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "agency", condition: format!("count of assignments{} is {count_words}", with(e, &keys)), expected: count, trace: named_events(&hits) }
            }
            "outcome_count" => {
                // The confirmed outcomes of the action, the actor and the executor named; among them, those that ended
                // as stated (ok true: a success; ok false with the code: a rejection).
                let records = list(&telemetry, "records");
                let named: Vec<&Value> = records.iter().filter(|r| matches(r, e, &["action", "actor", "executor"])).collect();
                let hits: Vec<&Value> = named.iter().copied().filter(|r| matches(r, e, &["ok", "code"])).collect();
                let n = hits.len() as i64;
                let trace = (if hits.is_empty() { &named } else { &hits }).iter().flat_map(|r| causes.intent(text(r, "intent"))).collect();
                counted = Some(hits);
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "host", condition: format!("count of outcomes{} is {count_words}", with(e, &["action", "actor", "executor", "ok", "code"])), expected: count, trace }
            }
            "record_count" => {
                // Records in one of the world's tables whose fields equal those in where.
                let wanted = e.get("where").and_then(Value::as_map).cloned().unwrap_or_default();
                let hits: Vec<&str> = world.state().recs(text(e, "table")).filter(|(_, r)| wanted.iter().all(|(k, v)| r.get(k) == Some(v))).map(|(id, _)| id).collect();
                let n = hits.len() as i64;
                let said: Vec<String> = wanted.iter().map(|(k, v)| format!("{k} {}", v.as_str().map_or_else(|| json::encode(v), str::to_string))).collect();
                let condition = format!("count of records in {}{} is {count_words}", text(e, "table"), if said.is_empty() { String::new() } else { format!(" where {}", said.join(", ")) });
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "world", condition, expected: count, trace: causes.events_where(|x| hits.iter().any(|id| Causes::about(x, id))) }
            }
            "check" => {
                let expr = e.get("expr").cloned().unwrap_or(Value::Null);
                let (passed, observed) = match Expr::parse(&expr) {
                    Err(err) => (false, Value::from(err.message.as_str())),
                    Ok(x) => match x.eval(&mut state, None) {
                        Ok(v) => (v == Value::Bool(true), v),
                        Err(err) => (false, Value::from(err.message.as_str())),
                    },
                };
                // The world's events about the entities the expression names.
                let mut names = BTreeSet::new();
                named_entities(&expr, &mut names);
                Verdict { passed, observed, component: "world", condition: format!("check {} holds", json::encode(&expr)), expected: true.into(), trace: causes.events_where(|x| names.iter().any(|n| Causes::about(x, n))) }
            }
            "attribute" => {
                // One attribute of an entity, as the world answers the shared query.
                let (entity, key) = (text(e, "entity"), text(e, "key"));
                let held = ask(nexus::SharedQuery::EntityAttr { entity_id: entity.into(), key: key.into() });
                let (expected, words) = wanted(e);
                // The world's events that made the entity and set that attribute.
                let trace = causes.events_where(|x| {
                    (x.event_type == "entity.attribute_set" && pay(x, "entity").as_deref() == Some(entity) && pay(x, "key").as_deref() == Some(key)) || (x.event_type == "entity.created" && pay(x, "id").as_deref() == Some(entity))
                });
                Verdict { passed: holds(e, held.as_ref()), observed: held.unwrap_or(Value::Null), component: "world", condition: format!("attribute {entity}.{key} {words}"), expected, trace }
            }
            "fact" => {
                // The live value of a fact about a subject, as the world answers the shared query.
                let (subject, predicate) = (text(e, "subject"), text(e, "predicate"));
                let held = ask(nexus::SharedQuery::WorldFact { predicate: predicate.into(), subject: Some(subject.into()) });
                let (expected, words) = wanted(e);
                // The world's events about the fact records of that subject and predicate (corrections included).
                let records: Vec<&str> = world.state().recs("facts").filter(|(_, f)| text(f, "subject") == subject && text(f, "predicate") == predicate).map(|(id, _)| id).collect();
                Verdict { passed: holds(e, held.as_ref()), observed: held.unwrap_or(Value::Null), component: "world", condition: format!("fact {subject} {predicate} {words}"), expected, trace: causes.events_where(|x| records.iter().any(|id| Causes::about(x, id))) }
            }
            "balance" => {
                // What an entity holds of a resource over its accounts (or one account holds), as the world keeps it.
                let (who, resource) = (if text(e, "account").is_empty() { text(e, "entity") } else { text(e, "account") }, text(e, "resource"));
                let accounts = accounts_of(world, who);
                let n = held_of(world, &accounts, resource);
                let (expected, words) = match e.get("equals") {
                    Some(v) => (v.clone(), format!("equals {}", json::encode(v))),
                    None => (count, format!("is {count_words}")),
                };
                // The world's movements of that resource into and out of those accounts.
                let trace = causes.events_where(|x| x.event_type.starts_with("resource.") && pay(x, "resource").as_deref() == Some(resource) && ["from", "to", "account"].iter().any(|k| pay(x, k).and_then(|a| world.state().label(&a)).map_or(false, |a| accounts.iter().any(|acc| acc.id == a))));
                Verdict { passed: e.get("equals").map_or(true, |w| *w == Value::Int(n)) && count_ok(e, n), observed: n.into(), component: "world", condition: format!("balance of {resource} held by {who} {words}"), expected, trace }
            }
            "goal" => {
                // The goal an actor pursues at the end of the run, as the agency answers its state query.
                let actor = text(e, "actor");
                let held = goals.get(actor).filter(|g| **g != Value::Null).cloned();
                let (expected, words) = wanted(e);
                Verdict { passed: holds(e, held.as_ref()), observed: held.unwrap_or(Value::Null), component: "agency", condition: format!("goal of {actor} {words}"), expected, trace: decision_rows(actor, "goal.") }
            }
            "plan" => {
                // The plan an actor holds at the end of the run: the goal it is for and its steps.
                let actor = text(e, "actor");
                let plan = kernel.and_then(|k| k.plans.get(actor));
                let absent = e.get("absent") == Some(&Value::Bool(true));
                let steps_ok = |p: &animus::motivation::ActivePlan| e.get("steps").and_then(Value::as_list).map_or(true, |w| w.len() == p.steps.len() && w.iter().zip(&p.steps).all(|(a, b)| a.as_str() == Some(b.as_str())));
                let passed = match plan {
                    None => absent,
                    Some(p) => !absent && (text(e, "goal").is_empty() || p.goal_id == text(e, "goal")) && steps_ok(p),
                };
                let observed = plan.map_or(Value::Null, plan_value);
                let (expected, condition) = if absent {
                    (Value::map([("absent", true.into())]), format!("plan of {actor} is absent"))
                } else {
                    (Value::Map(["goal", "steps"].iter().filter_map(|k| e.get(k).map(|v| (k.into(), v.clone()))).collect()), format!("plan of {actor}{}", with(e, &["goal", "steps"])))
                };
                Verdict { passed, observed, component: "agency", condition, expected, trace: decision_rows(actor, "plan.") }
            }
            "decision_count" => {
                // Entries of the agency's own journal of what its actors chose: of one type (goal.selected,
                // plan.generated, plan.rejected, ...), for an actor, about a goal or an action, with a reason.
                let kind = text(e, "decision");
                let of_actor: Vec<&Value> = decisions.iter().filter(|d| text(e, "actor").is_empty() || text(d, "actor") == text(e, "actor")).collect();
                let hits: Vec<&Value> = of_actor.iter().copied().filter(|d| (kind.is_empty() || text(d, "type") == kind) && matches(d, e, &["about", "reason"])).collect();
                let n = hits.len() as i64;
                // What it counted; when it counted nothing, what the agency did record of that family for the actor.
                let family = format!("{}.", kind.split('.').next().unwrap_or(""));
                let shown: Vec<&Value> = if hits.is_empty() { of_actor.iter().copied().filter(|d| text(d, "type").starts_with(&family)).collect() } else { hits };
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "agency", condition: format!("count of decisions{} is {count_words}", with(e, &["decision", "actor", "about", "reason"])), expected: count, trace: shown.iter().map(|d| journal_reference("agency", d, None)).collect() }
            }
            "development" => {
                // Instances of a graph, by status and terminal outcome, as the narrative holds them.
                let mine = of_graph(e);
                let n = mine.iter().filter(|i| matches(i, e, &["status", "outcome"])).count() as i64;
                // What the graph's instances did: each occurrence with the world events its requests caused; for an
                // instance without occurrences, the narrative's own journal entries about it.
                let trace = mine
                    .iter()
                    .flat_map(|i| {
                        let occurrences = list(i, "occurrences");
                        if occurrences.is_empty() {
                            narrative_journal.iter().filter(|j| text(j, "instance") == text(i, "instance")).map(|j| journal_reference("narrative", j, None)).collect::<Vec<_>>()
                        } else {
                            occurrences.iter().flat_map(|o| occurrence_rows(o)).collect()
                        }
                    })
                    .collect();
                let graph = if text(e, "graph").is_empty() { String::new() } else { format!(" of {}", text(e, "graph")) };
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "narrative", condition: format!("count of instances{graph}{} is {count_words}", with(e, &["status", "outcome"])), expected: count, trace }
            }
            "occurrence_count" => {
                // Occurrences of a node, by status (selected, active, suspended, resolved, ...) and outcome.
                let named: Vec<&Value> = of_graph(e).iter().flat_map(|i| list(i, "occurrences").iter()).filter(|o| matches(o, e, &["node"])).collect();
                let hits: Vec<&Value> = named.iter().copied().filter(|o| matches(o, e, &["status", "outcome"])).collect();
                let n = hits.len() as i64;
                let trace = (if hits.is_empty() { &named } else { &hits }).iter().flat_map(|o| occurrence_rows(o)).collect();
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "narrative", condition: format!("count of occurrences{} is {count_words}", with(e, &["graph", "node", "status", "outcome"])), expected: count, trace }
            }
            "obligation_count" => {
                // Obligations, by status (open, suspended, fulfilled, broken, waived, invalidated) and disposition.
                let named: Vec<&Value> = of_graph(e).iter().flat_map(|i| list(i, "obligations").iter()).filter(|o| matches(o, e, &["obligation"])).collect();
                let hits: Vec<&Value> = named.iter().copied().filter(|o| matches(o, e, &["status", "disposition"])).collect();
                let n = hits.len() as i64;
                // The occurrence that opened each, with the world events it caused.
                let trace = (if hits.is_empty() { &named } else { &hits })
                    .iter()
                    .flat_map(|o| match occurrence_by_id(text(o, "opened_by")) {
                        Some(opened) => occurrence_rows(opened),
                        None => vec![reference(o.get("tick").and_then(Value::as_int).unwrap_or(causes.last_tick), None, None, None)],
                    })
                    .collect();
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "narrative", condition: format!("count of obligations{} is {count_words}", with(e, &["graph", "obligation", "status", "disposition"])), expected: count, trace }
            }
            "disclosure_count" => {
                // Disclosures to an audience, acknowledged or not.
                let named: Vec<&Value> = of_graph(e).iter().flat_map(|i| list(i, "disclosures").iter()).filter(|x| matches(x, e, &["audience", "content"])).collect();
                let hits: Vec<&Value> = named.iter().copied().filter(|x| matches(x, e, &["acknowledged"])).collect();
                let n = hits.len() as i64;
                // The occurrence whose request disclosed each.
                let trace = (if hits.is_empty() { &named } else { &hits })
                    .iter()
                    .flat_map(|x| match occurrence_by_id(text(x, "occurrence")) {
                        Some(by) => occurrence_rows(by),
                        None => vec![reference(x.get("tick").and_then(Value::as_int).unwrap_or(causes.last_tick), None, None, None)],
                    })
                    .collect();
                Verdict { passed: count_ok(e, n), observed: n.into(), component: "narrative", condition: format!("count of disclosures{} is {count_words}", with(e, &["graph", "audience", "content", "acknowledged"])), expected: count, trace }
            }
            other => Verdict { passed: false, observed: Value::from(format!("unknown expectation kind {other:?}").as_str()), component: "scribe", condition: format!("an expectation of kind {other:?}"), expected: Value::Null, trace: Vec::new() },
        };
        let mut row = Value::map([("id", text(e, "id").into()), ("label", e.get("label").cloned().unwrap_or(Value::Null)), ("passed", verdict.passed.into()), ("observed", verdict.observed.clone())]);
        // A failed expectation says why: the component, the condition, expected against observed, where it was read
        // and the causal references; one about intents or outcomes names its evidence too. A passing one's result is
        // as it was.
        if let (false, Value::Map(m)) = (verdict.passed, &mut row) {
            if let Some(counted) = counted {
                m.insert("evidence".into(), evidence_of(&counted));
            }
            let mut seen = BTreeSet::new();
            let trace: Vec<Value> = verdict.trace.into_iter().filter(|r| seen.insert(json::encode(r))).collect();
            m.insert(
                "failure".into(),
                Value::map([
                    ("component", verdict.component.into()),
                    ("condition", verdict.condition.as_str().into()),
                    ("expected", verdict.expected),
                    ("observed", verdict.observed),
                    ("frontier", frontier.clone()),
                    ("trace", Value::List(trace)),
                ]),
            );
        }
        results.push(row);
    }
    let failed = results.iter().filter(|r| r.get("passed") != Some(&Value::Bool(true))).count() as i64;
    // What ran: the export's hashes, the export the session opened, and the versions of the engines in it.
    let described = s.describe();
    let mut versions: BTreeMap<nexus::Text, Value> = ["world", "agency", "narrative"]
        .iter()
        .filter_map(|slot| described.get(slot))
        .filter(|part| !text(part, "engine_type").is_empty())
        .map(|part| (text(part, "engine_type").into(), field(part, "engine_version")))
        .collect();
    versions.insert("nexus".into(), nexus::vocabulary::VERSION.into());
    versions.insert("scribe".into(), env!("CARGO_PKG_VERSION").into());
    let mut manifest = packages;
    if let Value::Map(m) = &mut manifest {
        m.insert("export_hash".into(), s.export_hash().into());
        m.insert("runtime_versions".into(), Value::Map(versions.into()));
    }
    // A recorded run's history: the world's journal, the agency's and the narrative's, and the host's calls, each
    // row naming the actor's intent and the narrative's occurrence it belongs to; in the order of the run, by tick:
    // the host's steps, the agency's entries, the world's, the narrative's, the host's answers.
    let kept = recording.map(|recording| {
        let link = |mut row: Value, intent: Option<&str>, occurrence: Option<&str>| {
            if let Some(m) = map_mut(&mut row) {
                m.insert("intent".into(), intent.map_or(Value::Null, Value::from));
                m.insert("occurrence".into(), occurrence.map_or(Value::Null, Value::from));
            }
            row
        };
        let mut rows: Vec<Value> = Vec::new();
        rows.extend(all_events.iter().map(|x| link(journal_row("world", &x.to_value()), causes.intent_of(x), causes.occurrence_of(x))));
        // An entry of the agency's journal about an intent names it; an entry of the narrative's names its occurrence.
        rows.extend(agency_log.rows.iter().map(|r| link(r.clone(), Some(text(r, "correlation")).filter(|c| causes.intents.contains(*c)), None)));
        rows.extend(narrative_log.rows.iter().map(|r| link(r.clone(), None, Some(text(r, "correlation")).filter(|c| !c.is_empty()))));
        // The host's answer to a narrative request belongs to the occurrence that made the request.
        rows.extend(host_rows.iter().map(|r| {
            let intent = r.get("intent").and_then(Value::as_str);
            link(r.clone(), intent, if intent.is_none() { made_by.get(text(r, "id")).map(String::as_str) } else { None })
        }));
        let rank = |r: &Value| match (text(r, "component"), text(r, "when")) {
            ("host", "before") => 0,
            ("agency", _) => 1,
            ("world", _) => 2,
            ("narrative", _) => 3,
            _ => 4,
        };
        rows.sort_by_key(|r| (r.get("tick").and_then(Value::as_int).unwrap_or(0), rank(r)));
        for (n, r) in rows.iter_mut().enumerate() {
            if let Some(m) = map_mut(r) {
                m.insert("seq".into(), (n as i64 + 1).into());
            }
        }
        Kept { every: plan.keep.unwrap_or(1), events: rows, frontiers, checkpoints, recording }
    });
    let report = Value::map([
        ("run", text(spec, "id").into()),
        ("manifest", manifest),
        ("ticks", Value::List(ticks)),
        ("expectations", Value::List(results)),
        ("failed", failed.into()),
        ("terminal", Value::List(world.terminal_conditions().into_iter().map(Value::from).collect())),
        ("projections", Value::Map(world.content().projections.iter().map(|p| (p.id.as_str().into(), world.projection(&p.id))).collect())),
        ("world_hash", world.state_hash().into()),
        ("seed", (seed as i64).into()),
        ("actors", identity),
        ("assignments", assignments),
        ("decisions", Value::List(decisions)),
        ("narrative", Value::List(instances)),
        ("telemetry", telemetry),
        ("reloaded_at", reloaded_at),
    ]);
    Ok((report, kept))
}
