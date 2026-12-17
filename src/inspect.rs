//! The inspector: read-only views over a recorded living run (`crate::living::record`, a `scribe.run_record`), the
//! comparison of two recorded runs, and a separate session from one of a record's checkpoints (BA-CAR-001 SC-04;
//! SCRIBE 20, 21).
//!
//! Nothing here changes a record: every function takes it by reference and gives back new data. Nothing here
//! decides what an engine would have done either. A state at a frontier is read from a real session standing
//! there (`blackaxiom_host::Session`, loaded from the record's own checkpoint in a folder of its own, from the
//! record's own exported packages); two runs are compared by the session's own comparison of their recordings
//! (`Session::compare_recordings`, which reports NEXUS's `DivergenceReport`); and a run is carried on by the same
//! stand-in host that made it.
//!
//! The views (`view`, or each by its own function):
//!
//! - `summary`: what ran, the ticks the record covers, how many history rows each component has and of which types,
//!   and the ticks that have a checkpoint;
//! - `history`: the history's rows that pass a filter. `component` (world, agency, narrative, host; one or a list),
//!   `type` (one or a list; a trailing `*` matches what follows), `entity` (the row names it among its entities or
//!   anywhere in its payload), `actor` (the row's actor is it or its world individual, or the row carries one of its
//!   intents), `from` and `to` (ticks, inclusive), `intent`, `occurrence`, `graph` (the row names an instance of
//!   that graph, or belongs to an occurrence of one, as the run's report lists them), `correlation` (the rows of
//!   one operation: a command's events carry its id). A key the filter does not read is refused
//!   (`UNSUPPORTED_FILTER`), not ignored;
//! - `checkpoints`: the saved checkpoints: each tick with the world's frontier and the component hashes there;
//! - `state` (`tick`, `queries`): the state at a recorded frontier: the actors with the goal each pursues, the
//!   developments as the narrative holds them, and the answer to each query, asked as a living run's expectation
//!   names it (`attribute`, `fact`, `balance`, `goal`, `plan`, `belief`, `development`). The answer to a query
//!   about the world carries the world's own causal lineage of that value. Every recorded frontier is supported:
//!   the nearest checkpoint at or before it is loaded and, when it is before, the run is stepped on to the
//!   frontier as it was recorded; the session must then stand where the record says the run stood
//!   (`FRONTIER_NOT_REPRODUCED` otherwise). A world loaded from a checkpoint saved after inputs at its tick gives the
//!   frontiers after it, not its own (EDICT), so the lineage at such a tick is read from the run carried on from the
//!   checkpoint before, or run again from the export's beginning (`lineage_from`); a refused lineage is refused;
//! - `trend` (`query`, `from`, `to`): one query at every recorded frontier of a range, with the ticks at which the
//!   value changed;
//! - `lineage` (`event`: an id, or `seq`: a row's number): what a row of the history came from and belongs to, as
//!   the journals record it: the actor's intent with the agency's decisions behind it, the narrative's occurrence
//!   with the narrative's entries about it, the host's calls, the world's other events of the same operation, and
//!   the causes and effects the journals name outright;
//! - `developments` (`tick`, the last unless stated): the developments at a frontier, and which are still under way
//!   with their open occurrences and obligations.
//!
//! `compare(a, b)`: the first input one run was given and the other was not, and the first differing state
//! transition with the first differing causal event, as each record's own history has it. Two runs are compared
//! from a frontier they share: their starts or, when one was carried on from a checkpoint of the other, that
//! checkpoint (the other's own run is carried on from it again, recorded from there, and must reproduce its
//! recorded course).
//!
//! `branch(record, tick, changes)`: a separate session from the checkpoint at `tick`, carried on as the run says or
//! as `changes` say (`until`, `steps` for the ticks after the checkpoint, `host`, `expect`), and the record of it,
//! which names where it came from (`branched_from`). A tick without a checkpoint is refused (`NO_CHECKPOINT`); so
//! is a checkpoint that does not load, or loads to another state than the record holds for that frontier
//! (`CHECKPOINT_INVALID`).
//!
//! A refusal is data, `{code, message, ...}`, as `crate::generate`'s are.

use crate::living::{self, RECORD_FORMAT, RECORD_FORMAT_VERSION};
use crate::workspace::{list, text};
use blackaxiom_host::Session;
use nexus::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The components a history row is of.
pub const COMPONENTS: [&str; 4] = ["world", "agency", "narrative", "host"];
/// The keys a history filter reads.
pub const FILTERS: [&str; 10] = ["component", "type", "entity", "actor", "from", "to", "intent", "occurrence", "graph", "correlation"];
/// The views `view` gives.
pub const VIEWS: [&str; 7] = ["summary", "history", "checkpoints", "state", "trend", "lineage", "developments"];
/// What a branch may change of the run it carries on.
pub const CHANGES: [&str; 4] = ["until", "steps", "host", "expect"];

fn refusal(code: &str, message: impl Into<String>, more: Vec<(&str, Value)>) -> Value {
    let mut m: BTreeMap<nexus::Text, Value> = more.into_iter().map(|(k, v)| (k.into(), v)).collect();
    m.insert("code".into(), code.into());
    m.insert("message".into(), message.into().as_str().into());
    Value::Map(m.into())
}

/// A refusal as one line: `CODE: message`.
pub fn refusal_text(r: &Value) -> String {
    format!("{}: {}", text(r, "code"), text(r, "message"))
}

/// A failure of the run-time path as a refusal: one that names its code (`CODE: message`) keeps it.
fn refused(e: String) -> Value {
    match e.split_once(": ") {
        Some((code, message)) if !code.is_empty() && code.chars().all(|c| c.is_ascii_uppercase() || c == '_') => refusal(code, message, vec![]),
        _ => refusal("RUN_FAILED", e, vec![]),
    }
}

fn int(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_int)
}

fn ints(ticks: impl IntoIterator<Item = i64>) -> Value {
    Value::List(ticks.into_iter().map(Value::from).collect())
}

fn set(v: &mut Value, key: &str, to: Value) {
    if let Value::Map(m) = v {
        m.insert(key.into(), to);
    }
}

/// Whether the value is a record this inspector reads.
fn check(record: &Value) -> Result<(), Value> {
    if text(record, "format") != RECORD_FORMAT {
        return Err(refusal("NOT_A_RECORD", format!("not a {RECORD_FORMAT}: a record is made by `scribe run <project> <run> --record <file>`"), vec![]));
    }
    if int(record, "format_version") != Some(RECORD_FORMAT_VERSION) {
        return Err(refusal("UNSUPPORTED_RECORD_VERSION", format!("the inspector reads {RECORD_FORMAT} version {RECORD_FORMAT_VERSION}"), vec![("format_version", record.get("format_version").cloned().unwrap_or(Value::Null))]));
    }
    if list(record, "frontiers").is_empty() || list(record, "checkpoints").is_empty() {
        return Err(refusal("NOT_A_RECORD", "the record holds no frontier or no checkpoint", vec![]));
    }
    Ok(())
}

/// The first and the last tick the record holds a frontier for.
fn span(record: &Value) -> (i64, i64) {
    let ticks: Vec<i64> = list(record, "frontiers").iter().filter_map(|f| int(f, "tick")).collect();
    (ticks.iter().copied().min().unwrap_or(0), ticks.iter().copied().max().unwrap_or(0))
}

fn checkpoint_ticks(record: &Value) -> Vec<i64> {
    list(record, "checkpoints").iter().filter_map(|c| int(c, "tick")).collect()
}

fn frontier_at(record: &Value, tick: i64) -> Result<&Value, Value> {
    let (from, to) = span(record);
    list(record, "frontiers").iter().find(|f| int(f, "tick") == Some(tick)).ok_or_else(|| refusal("NO_SUCH_FRONTIER", format!("the record holds no frontier at tick {tick}: it covers ticks {from} to {to}"), vec![("tick", tick.into()), ("from", from.into()), ("to", to.into())]))
}

fn checkpoint_at(record: &Value, tick: i64) -> Result<&Value, Value> {
    list(record, "checkpoints").iter().find(|c| int(c, "tick") == Some(tick)).ok_or_else(|| {
        let ticks = checkpoint_ticks(record);
        refusal("NO_CHECKPOINT", format!("the record holds no checkpoint at tick {tick}: it has one at {}", ticks.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")), vec![("tick", tick.into()), ("checkpoints", ints(ticks))])
    })
}

/// The tick the record's session recording starts at: the run's start, or the checkpoint it was carried on from.
fn recorded_from(record: &Value) -> i64 {
    record.get("branched_from").and_then(|b| int(b, "tick")).unwrap_or_else(|| span(record).0)
}

/// What ran, what the record covers and what it holds.
pub fn summary(record: &Value) -> Result<Value, Value> {
    check(record)?;
    let (from, to) = span(record);
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut types: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in list(record, "events") {
        *counts.entry(text(r, "component").to_string()).or_default() += 1;
        types.entry(text(r, "component").to_string()).or_default().insert(text(r, "type").to_string());
    }
    let manifest = record.get("manifest").cloned().unwrap_or(Value::Null);
    Ok(Value::map([
        ("id", text(record, "id").into()),
        ("run", manifest.get("run").cloned().unwrap_or(Value::Null)),
        ("project", manifest.get("project").cloned().unwrap_or(Value::Null)),
        ("seed", manifest.get("seed").cloned().unwrap_or(Value::Null)),
        ("ticks", Value::map([("from", from.into()), ("to", to.into())])),
        ("events", Value::Map(counts.into_iter().map(|(k, n)| (k.into(), n.into())).collect())),
        ("types", Value::Map(types.into_iter().map(|(k, l)| (k.into(), Value::List(l.into_iter().map(|t| t.as_str().into()).collect()))).collect())),
        ("checkpoints", ints(checkpoint_ticks(record))),
        ("checkpoint_every", record.get("checkpoint_every").cloned().unwrap_or(Value::Null)),
        ("branched_from", record.get("branched_from").cloned().unwrap_or(Value::Null)),
        ("failed", record.get("report").and_then(|r| r.get("failed")).cloned().unwrap_or(Value::Null)),
        ("manifest", manifest),
    ]))
}

/// Whether a value names `id` anywhere in it.
fn names(v: &Value, id: &str) -> bool {
    match v {
        Value::Str(s) => s == id,
        Value::List(l) => l.iter().any(|x| names(x, id)),
        Value::Map(m) => m.values().any(|x| names(x, id)),
        _ => false,
    }
}

/// The intents of the record's report, each with the tick it is reported at.
fn intents(record: &Value) -> Vec<(i64, &Value)> {
    record.get("report").map(|r| list(r, "ticks").iter().flat_map(|t| list(t, "intents").iter().map(move |i| (int(t, "tick").unwrap_or(0), i))).collect()).unwrap_or_default()
}

/// The rows of the history that pass `filter` (the module's header gives the keys): `{filter, total, matched,
/// events}`.
pub fn history(record: &Value, filter: &Value) -> Result<Value, Value> {
    check(record)?;
    let none = BTreeMap::new();
    let f = match filter {
        Value::Null => &none,
        Value::Map(m) => m,
        other => return Err(refusal("UNSUPPORTED_FILTER", format!("a filter is an object of {}, not {}", FILTERS.join(", "), json::encode(other)), vec![])),
    };
    let unknown: Vec<&nexus::Text> = f.keys().filter(|k| !FILTERS.contains(&k.as_str())).collect();
    if !unknown.is_empty() {
        return Err(refusal(
            "UNSUPPORTED_FILTER",
            format!("the filter does not read {}; it reads {}", unknown.iter().map(|k| format!("{k:?}")).collect::<Vec<_>>().join(", "), FILTERS.join(", ")),
            vec![("unknown", Value::List(unknown.iter().map(|k| k.as_str().into()).collect()))],
        ));
    }
    let wrong = |key: &str, wants: &str| refusal("UNSUPPORTED_FILTER", format!("{key} is {wants}, not {}", json::encode(f.get(key).unwrap_or(&Value::Null))), vec![("key", key.into())]);
    let any = |key: &str| -> Result<Option<Vec<String>>, Value> {
        match f.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Str(s)) => Ok(Some(vec![s.to_string()])),
            Some(Value::List(l)) if l.iter().all(|x| x.as_str().is_some()) => Ok(Some(l.iter().filter_map(Value::as_str).map(str::to_string).collect())),
            Some(_) => Err(wrong(key, "a name or a list of names")),
        }
    };
    let one = |key: &str| -> Result<Option<&str>, Value> {
        match f.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Str(s)) => Ok(Some(s.as_str())),
            Some(_) => Err(wrong(key, "a name")),
        }
    };
    let tick = |key: &str| -> Result<Option<i64>, Value> {
        match f.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Int(n)) => Ok(Some(*n)),
            Some(_) => Err(wrong(key, "a tick")),
        }
    };
    let components = any("component")?;
    if let Some(bad) = components.iter().flatten().find(|c| !COMPONENTS.contains(&c.as_str())) {
        return Err(refusal("UNSUPPORTED_FILTER", format!("{bad:?} is not a component: {}", COMPONENTS.join(", ")), vec![("key", "component".into())]));
    }
    let types = any("type")?;
    let (entity, actor, intent, occurrence, correlation) = (one("entity")?, one("actor")?, one("intent")?, one("occurrence")?, one("correlation")?);
    // A graph's rows: the report says which instances are of the graph and which occurrences are theirs.
    let of_graph: Option<(BTreeSet<&str>, BTreeSet<&str>)> = one("graph")?.map(|g| {
        let its: Vec<&Value> = record.get("report").map(|r| list(r, "narrative").iter().filter(|i| text(i, "graph") == g).collect()).unwrap_or_default();
        (its.iter().map(|i| text(i, "instance")).collect(), its.iter().flat_map(|i| list(i, "occurrences").iter().map(|o| text(o, "id"))).filter(|id| !id.is_empty()).collect())
    });
    let (from, to) = (tick("from")?, tick("to")?);
    // An actor's own rows, the world's rows of its individual, and the rows that carry one of its intents.
    let individual: Option<&str> = actor.and_then(|a| record.get("report").and_then(|r| list(r, "actors").iter().find(|x| text(x, "actor") == a)).map(|x| text(x, "entity"))).filter(|e| !e.is_empty());
    let its_intents: BTreeSet<&str> = actor.map(|a| intents(record).into_iter().filter(|(_, i)| text(i, "actor") == a).map(|(_, i)| text(i, "intent")).collect()).unwrap_or_default();
    let of_type = |t: &str| types.as_ref().map_or(true, |l| l.iter().any(|w| w == t || w.strip_suffix('*').map_or(false, |p| t.starts_with(p))));
    let events = list(record, "events");
    let hits: Vec<Value> = events
        .iter()
        .filter(|r| components.as_ref().map_or(true, |l| l.iter().any(|c| c == text(r, "component"))))
        .filter(|r| of_type(text(r, "type")))
        .filter(|r| entity.map_or(true, |e| list(r, "entities").iter().any(|x| x.as_str() == Some(e)) || r.get("payload").map_or(false, |p| names(p, e))))
        .filter(|r| actor.map_or(true, |a| text(r, "actor") == a || (individual.is_some() && Some(text(r, "actor")) == individual) || its_intents.contains(text(r, "intent"))))
        .filter(|r| from.map_or(true, |t| int(r, "tick").map_or(false, |n| n >= t)) && to.map_or(true, |t| int(r, "tick").map_or(false, |n| n <= t)))
        .filter(|r| intent.map_or(true, |i| text(r, "intent") == i) && occurrence.map_or(true, |o| text(r, "occurrence") == o) && correlation.map_or(true, |c| text(r, "correlation") == c))
        .filter(|r| of_graph.as_ref().map_or(true, |(instances, occurrences)| list(r, "entities").iter().any(|x| x.as_str().map_or(false, |s| instances.contains(s))) || occurrences.contains(text(r, "occurrence"))))
        .cloned()
        .collect();
    Ok(Value::map([("filter", Value::Map(f.clone().into())), ("total", (events.len() as i64).into()), ("matched", (hits.len() as i64).into()), ("events", Value::List(hits))]))
}

/// The saved checkpoints: `{checkpoints: [{tick, world, hashes}], every}`.
pub fn checkpoints(record: &Value) -> Result<Value, Value> {
    check(record)?;
    let rows = list(record, "checkpoints")
        .iter()
        .map(|c| {
            let tick = int(c, "tick").unwrap_or(0);
            let world = list(record, "frontiers").iter().find(|f| int(f, "tick") == Some(tick)).and_then(|f| f.get("world")).cloned().unwrap_or(Value::Null);
            Value::map([("tick", tick.into()), ("world", world), ("hashes", c.get("hashes").cloned().unwrap_or(Value::Null))])
        })
        .collect();
    Ok(Value::map([("checkpoints", Value::List(rows)), ("every", record.get("checkpoint_every").cloned().unwrap_or(Value::Null))]))
}

/// What a row of the history came from and belongs to, as the journals record it (`of`: `{event: id}` or
/// `{seq: n}`): `{event, intent, decisions, occurrence, narrative, host, world, causes, effects}`.
pub fn lineage(record: &Value, of: &Value) -> Result<Value, Value> {
    check(record)?;
    let events = list(record, "events");
    let row = match (int(of, "seq"), of.get("event").and_then(Value::as_str)) {
        (Some(n), _) => events.iter().find(|r| int(r, "seq") == Some(n)).ok_or_else(|| refusal("UNKNOWN_EVENT", format!("the history has no row {n}: it has {}", events.len()), vec![("seq", n.into())]))?,
        (None, Some(id)) => {
            let found: Vec<&Value> = events.iter().filter(|r| text(r, "id") == id).collect();
            match found.len() {
                0 => return Err(refusal("UNKNOWN_EVENT", format!("the history has no event {id:?}"), vec![("event", id.into())])),
                1 => found[0],
                // A journal that is not in its engine's checkpoint would number its entries afresh after a load.
                _ => return Err(refusal("AMBIGUOUS_EVENT", format!("{} rows of the history have the id {id:?}; name one by its seq", found.len()), vec![("event", id.into()), ("seqs", ints(found.iter().filter_map(|r| int(r, "seq"))))])),
            }
        }
        _ => return Err(refusal("UNKNOWN_EVENT", "name the event by its id (event) or by its number in the history (seq)", vec![])),
    };
    let (seq, id, component) = (int(row, "seq").unwrap_or(0), text(row, "id"), text(row, "component"));
    let (intent_id, occurrence_id, correlation) = (text(row, "intent"), text(row, "occurrence"), text(row, "correlation"));
    let all = intents(record);
    // The intent as the report has it, with the tick it is reported at.
    let intent = all.iter().find(|(_, i)| !intent_id.is_empty() && text(i, "intent") == intent_id).map(|(tick, i)| {
        let mut i = (*i).clone();
        set(&mut i, "tick", (*tick).into());
        i
    });
    // The decisions behind it: the agency's entries by that actor about the goal the intent's basis names, or about
    // the intent, before the row. For a row of the agency itself: its actor's earlier entries about the same thing.
    let (who, about): (&str, &str) = match (&intent, component) {
        (Some(i), _) => (all.iter().find(|(_, x)| text(x, "intent") == intent_id).map_or("", |(_, x)| text(x, "actor")), all.iter().find(|(_, x)| text(x, "intent") == text(i, "intent")).and_then(|(_, x)| x.get("basis")).map_or("", |b| text(b, "goal"))),
        (None, "agency") => (text(row, "actor"), correlation),
        _ => ("", ""),
    };
    let decisions: Vec<Value> = events
        .iter()
        .filter(|r| text(r, "component") == "agency" && int(r, "seq").map_or(false, |n| n < seq))
        .filter(|r| !who.is_empty() && text(r, "actor") == who && ((!about.is_empty() && text(r, "correlation") == about) || (!intent_id.is_empty() && text(r, "intent") == intent_id)))
        .cloned()
        .collect();
    // The occurrence as the report has it, and the narrative's entries about it.
    let occurrence = record.get("report").and_then(|r| {
        list(r, "narrative").iter().find_map(|i| {
            list(i, "occurrences").iter().find(|o| !occurrence_id.is_empty() && text(o, "id") == occurrence_id).map(|o| {
                let mut o = o.clone();
                set(&mut o, "instance", i.get("instance").cloned().unwrap_or(Value::Null));
                set(&mut o, "graph", i.get("graph").cloned().unwrap_or(Value::Null));
                o
            })
        })
    });
    let other = |r: &&Value| int(r, "seq") != Some(seq);
    let narrative: Vec<Value> = events.iter().filter(other).filter(|r| text(r, "component") == "narrative" && !occurrence_id.is_empty() && text(r, "occurrence") == occurrence_id).cloned().collect();
    // The host's calls of the same intent or occurrence, and the call whose command the row answers.
    let host: Vec<Value> = events
        .iter()
        .filter(other)
        .filter(|r| text(r, "component") == "host")
        .filter(|r| (!intent_id.is_empty() && text(r, "intent") == intent_id) || (!occurrence_id.is_empty() && text(r, "occurrence") == occurrence_id) || (!correlation.is_empty() && text(r, "id") == correlation))
        .cloned()
        .collect();
    // The world's other events of the same operation: the same intent, the same occurrence, the same correlation;
    // for a host's call, the events that answer its command; for an entry of the agency, the events of the intents
    // its actor made for that goal afterwards.
    let made_for: BTreeSet<&str> = if component == "agency" && intent_id.is_empty() { all.iter().filter(|(_, i)| text(i, "actor") == who && !about.is_empty() && i.get("basis").map_or(false, |b| text(b, "goal") == about)).map(|(_, i)| text(i, "intent")).collect() } else { BTreeSet::new() };
    let world: Vec<Value> = events
        .iter()
        .filter(other)
        .filter(|r| text(r, "component") == "world")
        .filter(|r| {
            (!intent_id.is_empty() && text(r, "intent") == intent_id)
                || (!occurrence_id.is_empty() && text(r, "occurrence") == occurrence_id)
                || (!correlation.is_empty() && text(r, "correlation") == correlation)
                || (component == "host" && !id.is_empty() && text(r, "correlation") == id)
                || (made_for.contains(text(r, "intent")) && int(r, "seq").map_or(false, |n| n > seq))
        })
        .cloned()
        .collect();
    // What the journals name outright: the row's causes (of its own journal, else the world's), and the rows that
    // name it as a cause.
    let named: Vec<&str> = list(row, "causes").iter().filter_map(Value::as_str).collect();
    let causes: Vec<Value> = named.iter().filter_map(|c| events.iter().filter(|r| text(r, "id") == *c && int(r, "seq").map_or(false, |n| n < seq)).filter(|r| text(r, "component") == component || text(r, "component") == "world").last()).cloned().collect();
    let effects: Vec<Value> = events.iter().filter(|r| !id.is_empty() && int(r, "seq").map_or(false, |n| n > seq) && (text(r, "component") == component || component == "world") && list(r, "causes").iter().any(|c| c.as_str() == Some(id))).cloned().collect();
    Ok(Value::map([
        ("event", row.clone()),
        ("intent", intent.unwrap_or(Value::Null)),
        ("decisions", Value::List(decisions)),
        ("occurrence", occurrence.unwrap_or(Value::Null)),
        ("narrative", Value::List(narrative)),
        ("host", Value::List(host)),
        ("world", Value::List(world)),
        ("causes", Value::List(causes)),
        ("effects", Value::List(effects)),
    ]))
}

/// A session of its own standing at a recorded frontier, given to `read`: the nearest checkpoint at or before
/// `tick` is loaded from the record's export in `folder` and, when it is before, the run is stepped on to the
/// frontier as recorded. The session must then stand where the record says the run stood. Returns the tick of the
/// checkpoint it was recovered from.
fn at(record: &Value, folder: &str, tick: i64, read: &mut dyn FnMut(&Session)) -> Result<i64, Value> {
    frontier_at(record, tick)?;
    let checkpoint = list(record, "checkpoints").iter().filter(|c| int(c, "tick").map_or(false, |t| t <= tick)).max_by_key(|c| int(c, "tick")).ok_or_else(|| refusal("NO_CHECKPOINT", format!("the record holds no checkpoint at or before tick {tick}"), vec![("tick", tick.into()), ("checkpoints", ints(checkpoint_ticks(record)))]))?;
    run_to(record, folder, tick, Some(checkpoint), read)?;
    Ok(int(checkpoint, "tick").unwrap_or(0))
}

/// The record's run carried on to the frontier of `tick` from `checkpoint`, or run again from the export's beginning
/// when there is none; `read` reads the session there, which must stand where the record says the run stood.
fn run_to(record: &Value, folder: &str, tick: i64, checkpoint: Option<&Value>, read: &mut dyn FnMut(&Session)) -> Result<(), Value> {
    let frontier = frontier_at(record, tick)?;
    let from = checkpoint.map_or("the export's beginning".to_string(), |c| format!("the checkpoint at tick {}", int(c, "tick").unwrap_or(0)));
    // The record's run, stopped at the frontier; what it expects of its end is not asked of its middle.
    let mut spec = record.get("spec").cloned().unwrap_or(Value::Null);
    set(&mut spec, "until", (tick - span(record).0).into());
    set(&mut spec, "expect", Value::List(Vec::new()));
    let mut hashes = Value::Null;
    let mut stand = |s: &Session| {
        hashes = s.state_hashes();
        read(s);
    };
    match checkpoint {
        Some(c) => living::resume(record, folder, c, &spec, None, Some(&mut stand)).map(|_| ()),
        None => living::rerun(record, folder, &spec, &mut stand).map(|_| ()),
    }
    .map_err(refused)?;
    if Some(&hashes) != frontier.get("hashes") {
        return Err(refusal(
            "FRONTIER_NOT_REPRODUCED",
            format!("the run carried on from {from} does not stand at tick {tick} where the record says it stood"),
            vec![("tick", tick.into()), ("checkpoint", checkpoint.and_then(|c| c.get("tick")).cloned().unwrap_or(Value::Null)), ("recorded", frontier.get("hashes").cloned().unwrap_or(Value::Null)), ("reached", hashes)],
        ));
    }
    Ok(())
}

/// The record's export in a folder of its own, for the sessions of one view.
fn export_of(record: &Value) -> Result<living::Export, Value> {
    living::materialise(record).map_err(refused)
}

fn folder_of(export: &living::Export) -> Result<&str, Value> {
    export.0.to_str().ok_or_else(|| refusal("RUN_FAILED", "the temporary export folder is not a valid path", vec![]))
}

/// The state at a recorded frontier (the module's header says how it is recovered): `{tick, frontier,
/// recovered_from: {checkpoint, replayed_ticks}, state: {actors, developments, answers: [{query, value, lineage}]}}`,
/// with `lineage_from: {checkpoint, replayed_ticks}` when the world's lineage was recovered from elsewhere.
pub fn state_at(record: &Value, tick: i64, queries: &[Value]) -> Result<Value, Value> {
    check(record)?;
    let frontier = frontier_at(record, tick)?.clone();
    let export = export_of(record)?;
    let folder = folder_of(&export)?;
    let mut out: Option<Result<(Value, Vec<Result<Vec<Value>, String>>), String>> = None;
    let from = at(record, folder, tick, &mut |s: &Session| {
        let values: Result<Vec<Value>, String> = queries.iter().map(|q| living::read_state(s, q)).collect();
        let lineages = queries.iter().map(|q| living::world_lineage(s, q)).collect();
        out = Some(values.map(|values| (Value::map([("actors", living::actors_state(s)), ("developments", living::developments_state(s)), ("answers", Value::List(values))]), lineages)));
    })?;
    let (mut state, mut lineages) = out.ok_or_else(|| refusal("RUN_FAILED", "the session at the frontier was not read", vec![]))?.map_err(refused)?;
    // A world loaded from a checkpoint saved after inputs were accepted at its tick gives the frontiers after it, not
    // its own (EDICT reconstructs a frontier from a checkpoint before it). The lineage of that frontier is then the
    // world's as the run carried on from the checkpoint before, or run again from the export's beginning, gives it.
    let mut lineage_from = None;
    if lineages.iter().any(Result::is_err) {
        let earlier = list(record, "checkpoints").iter().filter(|c| int(c, "tick").map_or(false, |t| t < tick)).max_by_key(|c| int(c, "tick"));
        let mut again: Option<Vec<Result<Vec<Value>, String>>> = None;
        run_to(record, folder, tick, earlier, &mut |s: &Session| again = Some(queries.iter().map(|q| living::world_lineage(s, q)).collect()))?;
        lineages = again.ok_or_else(|| refusal("RUN_FAILED", "the session at the frontier was not read", vec![]))?;
        let start = earlier.and_then(|c| int(c, "tick")).unwrap_or(span(record).0);
        lineage_from = Some(Value::map([("checkpoint", earlier.and_then(|c| c.get("tick")).cloned().unwrap_or(Value::Null)), ("replayed_ticks", (tick - start).into())]));
    }
    let answers: Vec<Value> = queries
        .iter()
        .zip(list(&state, "answers").to_vec())
        .zip(lineages)
        .map(|((q, value), lineage)| {
            let lineage = lineage.map_err(|e| refusal("RUN_FAILED", format!("the world gives no lineage at tick {tick} for {}: {e}", json::encode(q)), vec![("tick", tick.into()), ("query", q.clone())]))?;
            Ok(Value::map([("query", q.clone()), ("value", value), ("lineage", Value::List(lineage))]))
        })
        .collect::<Result<_, Value>>()?;
    if let Value::Map(m) = &mut state {
        m.insert("answers".into(), Value::List(answers));
    }
    let mut result = vec![("tick", tick.into()), ("frontier", frontier), ("recovered_from", Value::map([("checkpoint", from.into()), ("replayed_ticks", (tick - from).into())]))];
    if let Some(l) = lineage_from {
        result.push(("lineage_from", l));
    }
    result.push(("state", state));
    Ok(Value::map(result))
}

/// One query at every recorded frontier from `from` to `to` (the record's first and last unless stated), with the
/// ticks at which its value changed: `{query, points: [{tick, value}], changes: [{tick, from, to}]}`.
pub fn trend(record: &Value, query: &Value, from: Option<i64>, to: Option<i64>) -> Result<Value, Value> {
    check(record)?;
    let (first, last) = span(record);
    let (from, to) = (from.unwrap_or(first), to.unwrap_or(last));
    frontier_at(record, from)?;
    frontier_at(record, to)?;
    if from > to {
        return Err(refusal("NO_SUCH_FRONTIER", format!("a range runs from a tick to a later one, not from {from} to {to}"), vec![("from", from.into()), ("to", to.into())]));
    }
    let export = export_of(record)?;
    let folder = folder_of(&export)?;
    let mut points: Vec<(i64, Value)> = Vec::new();
    for tick in from..=to {
        let mut out: Option<Result<Value, String>> = None;
        at(record, folder, tick, &mut |s: &Session| out = Some(living::read_state(s, query)))?;
        points.push((tick, out.ok_or_else(|| refusal("RUN_FAILED", "the session at the frontier was not read", vec![]))?.map_err(refused)?));
    }
    let changes: Vec<Value> = points.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| Value::map([("tick", w[1].0.into()), ("from", w[0].1.clone()), ("to", w[1].1.clone())])).collect();
    Ok(Value::map([
        ("query", query.clone()),
        ("points", Value::List(points.into_iter().map(|(tick, value)| Value::map([("tick", tick.into()), ("value", value)])).collect())),
        ("changes", Value::List(changes)),
    ]))
}

/// The developments at a frontier (the record's last unless stated), and which are still under way: `{tick,
/// developments, active: [{instance, graph, status, occurrences, obligations}]}`; an active development lists its
/// occurrences and obligations that are not ended.
pub fn developments(record: &Value, tick: Option<i64>) -> Result<Value, Value> {
    check(record)?;
    let last = span(record).1;
    let (tick, instances) = match tick {
        None => (last, record.get("report").and_then(|r| r.get("narrative")).cloned().unwrap_or(Value::List(Vec::new()))),
        Some(t) => (t, state_at(record, t, &[])?.get("state").and_then(|s| s.get("developments")).cloned().unwrap_or(Value::List(Vec::new()))),
    };
    // The narrative's own words for what is over.
    let over = |status: &str, ended: &[&str]| ended.contains(&status);
    let active: Vec<Value> = instances
        .as_list()
        .unwrap_or(&[])
        .iter()
        .filter(|i| !over(text(i, "status"), &["resolved", "failed", "cancelled"]))
        .map(|i| {
            let open = |key: &str, ended: &[&str]| Value::List(list(i, key).iter().filter(|x| !over(text(x, "status"), ended)).cloned().collect());
            Value::map([
                ("instance", i.get("instance").cloned().unwrap_or(Value::Null)),
                ("graph", i.get("graph").cloned().unwrap_or(Value::Null)),
                ("status", i.get("status").cloned().unwrap_or(Value::Null)),
                ("occurrences", open("occurrences", &["resolved", "failed", "invalidated", "expired", "cancelled"])),
                ("obligations", open("obligations", &["fulfilled", "broken", "waived", "invalidated"])),
            ])
        })
        .collect();
    Ok(Value::map([("tick", tick.into()), ("developments", instances), ("active", Value::List(active))]))
}

/// The record's own run carried on from its checkpoint at `tick`, recorded from there: the same course (it must
/// stand at every later frontier where the record says the run stood), with a session recording that starts at
/// that checkpoint.
fn recorded_again_from(record: &Value, tick: i64) -> Result<Value, Value> {
    let checkpoint = checkpoint_at(record, tick)?;
    let export = export_of(record)?;
    let spec = record.get("spec").cloned().unwrap_or(Value::Null);
    let (_, kept) = living::resume(record, folder_of(&export)?, checkpoint, &spec, Some(i64::MAX), None).map_err(refused)?;
    let kept = kept.ok_or_else(|| refusal("RUN_FAILED", "the run kept no record", vec![]))?;
    if kept.frontiers != list(record, "frontiers") {
        let differs = kept.frontiers.iter().zip(list(record, "frontiers")).find(|(a, b)| a != b).and_then(|(a, _)| int(a, "tick"));
        return Err(refusal(
            "FRONTIER_NOT_REPRODUCED",
            format!("the run carried on from the checkpoint at tick {tick} does not take the course the record holds, so the two runs cannot be compared from there"),
            vec![("checkpoint", tick.into()), ("tick", differs.map_or(Value::Null, Value::from))],
        ));
    }
    Ok(kept.recording)
}

/// The row of a record's history that a recording's event summary (`{event_id, tick, type}`) is of.
fn row_of(record: &Value, component: &str, event: Option<&Value>) -> Value {
    let Some(e) = event.filter(|e| **e != Value::Null) else { return Value::Null };
    list(record, "events").iter().find(|r| text(r, "component") == component && text(r, "id") == text(e, "event_id") && r.get("tick") == e.get("tick") && text(r, "type") == text(e, "type")).cloned().unwrap_or(Value::Null)
}

/// Compares two recorded runs, `a` as expected and `b` as actual (`Session::compare_recordings`): `{identical,
/// first, compared_from, compared_ticks, ticks, expected, actual, first_differing_input, divergence, transition,
/// event}`.
///
/// - `first_differing_input`: the first input one run was given and the other was not (the seed, the content, a
///   call of the host with its arguments, a tick's schedule or budget, an answer the host's code gave), or null;
/// - `divergence`: NEXUS's `DivergenceReport` of the first differing state transition (`tick`, `component`,
///   `expected`, `actual`, `first_differing_event`, `first_differing_receipt`) with each run's frontier there, or
///   null; `transition` says the same in short;
/// - `event`: the first differing causal event of that tick as each record's own history has it (`{component,
///   expected, actual}`: a row, or null where that run has no such event);
/// - `first`: `input` or `state`, whichever comes first; null when the runs are identical over the ticks both
///   hold (`ticks` says how many each holds).
pub fn compare(a: &Value, b: &Value) -> Result<Value, Value> {
    check(a)?;
    check(b)?;
    // From a frontier both runs stood at: their starts, or the checkpoint one was carried on from.
    let (from_a, from_b) = (recorded_from(a), recorded_from(b));
    let carried_on_from = |x: &Value, y: &Value| x.get("branched_from").map_or(false, |f| text(f, "record") == text(y, "id") && !text(y, "id").is_empty());
    let whole = |r: &Value| r.get("recording").cloned().unwrap_or(Value::Null);
    let (ra, rb, from) = if from_a == from_b {
        (whole(a), whole(b), from_a)
    } else if carried_on_from(b, a) && from_b > from_a {
        (recorded_again_from(a, from_b)?, whole(b), from_b)
    } else if carried_on_from(a, b) && from_a > from_b {
        (whole(a), recorded_again_from(b, from_a)?, from_a)
    } else {
        return Err(refusal(
            "NOT_COMPARABLE",
            format!("the runs are recorded from ticks {from_a} and {from_b} and neither was carried on from a checkpoint of the other: two runs are compared from a frontier they share"),
            vec![("expected_from", from_a.into()), ("actual_from", from_b.into())],
        ));
    };
    let found = Session::compare_recordings(&ra, &rb).map_err(|e| refusal("NOT_COMPARABLE", format!("the session does not compare the recordings: {}", e.message), vec![]))?;
    let divergence = found.get("divergence").cloned().unwrap_or(Value::Null);
    let transition = match &divergence {
        Value::Null => Value::Null,
        d => Value::map([("tick", d.get("tick").cloned().unwrap_or(Value::Null)), ("component", d.get("component").cloned().unwrap_or(Value::Null)), ("expected", d.get("expected").cloned().unwrap_or(Value::Null)), ("actual", d.get("actual").cloned().unwrap_or(Value::Null))]),
    };
    let event = match divergence.get("event").filter(|e| **e != Value::Null) {
        None => Value::Null,
        Some(e) => {
            let component = text(e, "component");
            let tick = e.get("expected").filter(|x| **x != Value::Null).or_else(|| e.get("actual")).and_then(|x| x.get("tick")).cloned().unwrap_or(Value::Null);
            Value::map([("component", component.into()), ("tick", tick), ("expected", row_of(a, component, e.get("expected"))), ("actual", row_of(b, component, e.get("actual")))])
        }
    };
    let side = |r: &Value| Value::map([("id", text(r, "id").into()), ("run", r.get("manifest").and_then(|m| m.get("run")).cloned().unwrap_or(Value::Null)), ("seed", r.get("manifest").and_then(|m| m.get("seed")).cloned().unwrap_or(Value::Null)), ("branched_from", r.get("branched_from").cloned().unwrap_or(Value::Null))]);
    Ok(Value::map([
        ("identical", found.get("identical").cloned().unwrap_or(Value::Null)),
        ("first", found.get("first").cloned().unwrap_or(Value::Null)),
        ("compared_from", from.into()),
        ("compared_ticks", found.get("compared_ticks").cloned().unwrap_or(Value::Null)),
        ("ticks", found.get("ticks").cloned().unwrap_or(Value::Null)),
        ("expected", side(a)),
        ("actual", side(b)),
        ("first_differing_input", found.get("first_differing_input").cloned().unwrap_or(Value::Null)),
        ("divergence", divergence),
        ("transition", transition),
        ("event", event),
    ]))
}

/// Starts a separate session from the record's checkpoint at `tick` and carries the run on in it, as the run says or
/// as `changes` say: `until` (as a run states it: the ticks stepped from the run's start), `steps` (the steps for
/// the ticks after the checkpoint, in place of the run's), `host` (the stand-in host's policy) and `expect`. Returns
/// the record of the carried-on run: its history, frontiers and checkpoints begin with the original's up to the
/// checkpoint, its session recording starts at the checkpoint, and `branched_from` names the original and the
/// checkpoint. The original record is only read.
pub fn branch(record: &Value, tick: i64, changes: &Value) -> Result<Value, Value> {
    check(record)?;
    let checkpoint = checkpoint_at(record, tick)?;
    let none = BTreeMap::new();
    let c = match changes {
        Value::Null => &none,
        Value::Map(m) => m,
        other => return Err(refusal("UNSUPPORTED_CHANGE", format!("the changes are an object of {}, not {}", CHANGES.join(", "), json::encode(other)), vec![])),
    };
    let unknown: Vec<&nexus::Text> = c.keys().filter(|k| !CHANGES.contains(&k.as_str())).collect();
    if !unknown.is_empty() {
        return Err(refusal("UNSUPPORTED_CHANGE", format!("a branch does not change {}; it changes {}", unknown.iter().map(|k| format!("{k:?}")).collect::<Vec<_>>().join(", "), CHANGES.join(", ")), vec![("unknown", Value::List(unknown.iter().map(|k| k.as_str().into()).collect()))]));
    }
    let start = span(record).0;
    let mut spec = record.get("spec").cloned().unwrap_or(Value::Null);
    if let Some(until) = c.get("until") {
        match until.as_int() {
            Some(n) if start + n >= tick => set(&mut spec, "until", n.into()),
            _ => return Err(refusal("UNSUPPORTED_CHANGE", format!("until is the number of ticks the run steps from its start at tick {start}: {} or more for a branch at tick {tick}, not {}", tick - start, json::encode(until)), vec![("key", "until".into())])),
        }
    }
    if let Some(steps) = c.get("steps") {
        let Some(new) = steps.as_list() else { return Err(refusal("UNSUPPORTED_CHANGE", "steps is a list of steps", vec![("key", "steps".into())])) };
        // What happened up to the checkpoint happened: only what comes after it is the branch's to say.
        if let Some(early) = new.iter().find(|s| int(s, "tick").map_or(true, |t| t <= tick)) {
            return Err(refusal("STEP_BEFORE_CHECKPOINT", format!("a step of a branch at tick {tick} is for a later tick, not {}", early.get("tick").map_or("none".to_string(), json::encode)), vec![("step", early.clone())]));
        }
        let mut all: Vec<Value> = list(&spec, "steps").iter().filter(|s| int(s, "tick").map_or(false, |t| t <= tick)).cloned().collect();
        all.extend(new.iter().cloned());
        set(&mut spec, "steps", Value::List(all));
    }
    for key in ["host", "expect"] {
        if let Some(v) = c.get(key) {
            set(&mut spec, key, v.clone());
        }
    }
    let export = export_of(record)?;
    let every = int(record, "checkpoint_every").filter(|n| *n >= 1).unwrap_or(1);
    let (report, kept) = living::resume(record, folder_of(&export)?, checkpoint, &spec, Some(every), None).map_err(refused)?;
    let kept = kept.ok_or_else(|| refusal("RUN_FAILED", "the run kept no record", vec![]))?;
    let branched_from = Value::map([
        ("record", text(record, "id").into()),
        ("run", record.get("manifest").and_then(|m| m.get("run")).cloned().unwrap_or(Value::Null)),
        ("tick", tick.into()),
        ("hashes", checkpoint.get("hashes").cloned().unwrap_or(Value::Null)),
        ("changes", Value::Map(c.clone().into())),
    ]);
    let graphs: Vec<String> = list(record, "graphs").iter().filter_map(|g| g.as_str().map(str::to_string)).collect();
    let files = record.get("export").and_then(|e| e.get("files")).cloned().unwrap_or(Value::Null);
    Ok(living::record_value(text(record, "world_id"), &graphs, &spec, record.get("host").cloned().unwrap_or(Value::Null), files, report, kept, branched_from))
}

/// One read-only view of a record by name (`VIEWS`), with its arguments as data: `history` reads `filter`; `state`
/// reads `tick` and `queries`; `trend` reads `query`, `from` and `to`; `lineage` reads `event` or `seq`;
/// `developments` reads `tick`. The command line and the page ask through this, so both get the one answer.
pub fn view(record: &Value, name: &str, args: &Value) -> Result<Value, Value> {
    let tick = |key: &str| -> Result<Option<i64>, Value> {
        match args.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Int(n)) => Ok(Some(*n)),
            Some(other) => Err(refusal("NO_SUCH_FRONTIER", format!("{key} is a tick, not {}", json::encode(other)), vec![])),
        }
    };
    match name {
        "summary" => summary(record),
        "history" => history(record, args.get("filter").unwrap_or(&Value::Null)),
        "checkpoints" => checkpoints(record),
        "state" => {
            let at = tick("tick")?.ok_or_else(|| refusal("NO_SUCH_FRONTIER", "the state is read at a tick: name it", vec![]))?;
            state_at(record, at, list(args, "queries"))
        }
        "trend" => {
            let query = args.get("query").filter(|q| q.as_map().is_some()).ok_or_else(|| refusal("UNSUPPORTED_QUERY", "a trend follows one query: name it", vec![]))?;
            trend(record, query, tick("from")?, tick("to")?)
        }
        "lineage" => lineage(record, args),
        "developments" => developments(record, tick("tick")?),
        other => Err(refusal("UNKNOWN_VIEW", format!("{other:?} is not a view: {}", VIEWS.join(", ")), vec![])),
    }
}

fn short(hash: &str) -> &str {
    &hash[..hash.len().min(12)]
}

fn shown(v: &Value) -> String {
    v.as_str().map_or_else(|| json::encode(v), str::to_string)
}

/// A history row as one line.
fn row_line(r: &Value) -> String {
    let part = |key: &str, words: &str| r.get(key).filter(|v| **v != Value::Null).map_or(String::new(), |v| format!(" {words} {}", shown(v)));
    let entities: Vec<&str> = list(r, "entities").iter().filter_map(Value::as_str).collect();
    format!(
        "{:>5}  tick {:<3} {:<9} {} {}{}{}{}{}{}{}",
        int(r, "seq").unwrap_or(0),
        int(r, "tick").unwrap_or(0),
        text(r, "component"),
        text(r, "type"),
        text(r, "id"),
        part("actor", "by"),
        if entities.is_empty() { String::new() } else { format!(" about {}", entities.join(", ")) },
        r.get("correlation").filter(|c| **c != Value::Null && r.get("intent") == Some(&Value::Null) && r.get("occurrence") == Some(&Value::Null)).map_or(String::new(), |c| format!(" re {}", shown(c))),
        part("intent", "intent"),
        part("occurrence", "occurrence"),
        r.get("payload").filter(|p| **p != Value::Null).map_or(String::new(), |p| format!("  {}", json::encode(p))),
    )
}

/// A view's result (or a comparison's, as `compare`) as text for a terminal.
pub fn render(name: &str, v: &Value) -> String {
    let mut out: Vec<String> = Vec::new();
    let rows = |out: &mut Vec<String>, title: &str, v: &Value, key: &str| {
        if !list(v, key).is_empty() {
            out.push(format!("{title}:"));
            out.extend(list(v, key).iter().map(row_line));
        }
    };
    match name {
        "summary" => {
            let ticks = v.get("ticks").cloned().unwrap_or(Value::Null);
            out.push(format!("record {} of {} ({}), seed {}", short(text(v, "id")), shown(v.get("run").unwrap_or(&Value::Null)), shown(v.get("project").unwrap_or(&Value::Null)), shown(v.get("seed").unwrap_or(&Value::Null))));
            if let Some(b) = v.get("branched_from").filter(|b| **b != Value::Null) {
                out.push(format!("carried on from the checkpoint at tick {} of record {}", int(b, "tick").unwrap_or(0), short(text(b, "record"))));
            }
            out.push(format!("ticks {} to {}", int(&ticks, "from").unwrap_or(0), int(&ticks, "to").unwrap_or(0)));
            for (component, n) in v.get("events").and_then(Value::as_map).into_iter().flatten() {
                let types: Vec<&str> = v.get("types").map(|t| list(t, component).iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                out.push(format!("{component}: {} rows ({})", shown(n), types.join(", ")));
            }
            out.push(format!("checkpoints at ticks {}", list(v, "checkpoints").iter().map(shown).collect::<Vec<_>>().join(", ")));
        }
        "history" => {
            out.extend(list(v, "events").iter().map(row_line));
            out.push(format!("{} of {} rows", int(v, "matched").unwrap_or(0), int(v, "total").unwrap_or(0)));
        }
        "checkpoints" => {
            for c in list(v, "checkpoints") {
                let hashes: Vec<String> = c.get("hashes").and_then(Value::as_map).into_iter().flatten().map(|(k, h)| format!("{k} {}", short(h.as_str().unwrap_or("")))).collect();
                out.push(format!("tick {:<3} world {}  {}", int(c, "tick").unwrap_or(0), c.get("world").map_or(String::new(), |w| text(w, "revision").to_string()), hashes.join("  ")));
            }
        }
        "state" => {
            let from = v.get("recovered_from").cloned().unwrap_or(Value::Null);
            out.push(format!("state at tick {} (from the checkpoint at tick {}, {} tick(s) stepped again)", int(v, "tick").unwrap_or(0), int(&from, "checkpoint").unwrap_or(0), int(&from, "replayed_ticks").unwrap_or(0)));
            if let Some(l) = v.get("lineage_from") {
                let place = int(l, "checkpoint").map_or("the export's beginning".to_string(), |t| format!("the checkpoint at tick {t}"));
                out.push(format!("the world's lineage from {place}, {} tick(s) stepped again", int(l, "replayed_ticks").unwrap_or(0)));
            }
            let state = v.get("state").cloned().unwrap_or(Value::Null);
            for a in list(&state, "answers") {
                let q = a.get("query").cloned().unwrap_or(Value::Null);
                let what: Vec<String> = q.as_map().into_iter().flatten().filter(|(k, _)| k.as_str() != "kind").map(|(k, x)| format!("{k} {}", shown(x))).collect();
                out.push(format!("{} {}: {}", text(&q, "kind"), what.join(", "), json::encode(a.get("value").unwrap_or(&Value::Null))));
                for l in list(a, "lineage") {
                    out.push(format!("    from tick {} {} {}", int(l, "tick").unwrap_or(0), text(l, "type"), text(l, "event")));
                }
            }
            for a in list(&state, "actors") {
                out.push(format!("actor {} ({}) pursues {}", text(a, "actor"), text(a, "entity"), shown(a.get("goal").unwrap_or(&Value::Null))));
            }
            for i in list(&state, "developments") {
                out.push(format!("development {} of {}: {}", text(i, "instance"), text(i, "graph"), text(i, "status")));
            }
        }
        "trend" => {
            for p in list(v, "points") {
                out.push(format!("tick {:<3} {}", int(p, "tick").unwrap_or(0), json::encode(p.get("value").unwrap_or(&Value::Null))));
            }
            for c in list(v, "changes") {
                out.push(format!("changed at tick {}: {} to {}", int(c, "tick").unwrap_or(0), json::encode(c.get("from").unwrap_or(&Value::Null)), json::encode(c.get("to").unwrap_or(&Value::Null))));
            }
        }
        "lineage" => {
            out.push(row_line(v.get("event").unwrap_or(&Value::Null)));
            if let Some(i) = v.get("intent").filter(|i| **i != Value::Null) {
                out.push(format!("intent {} of {}: {} ({}, reported at tick {}), for {}", text(i, "intent"), text(i, "actor"), text(i, "action"), text(i, "status"), int(i, "tick").unwrap_or(0), i.get("basis").map_or("no goal", |b| text(b, "goal"))));
            }
            rows(&mut out, "decisions behind it", v, "decisions");
            if let Some(o) = v.get("occurrence").filter(|o| **o != Value::Null) {
                out.push(format!("occurrence {} of {} in {}: {}", text(o, "id"), text(o, "node"), text(o, "graph"), text(o, "status")));
            }
            rows(&mut out, "the narrative's entries", v, "narrative");
            rows(&mut out, "the host's calls", v, "host");
            rows(&mut out, "the world's events of the same operation", v, "world");
            rows(&mut out, "causes", v, "causes");
            rows(&mut out, "effects", v, "effects");
        }
        "developments" => {
            out.push(format!("developments at tick {}", int(v, "tick").unwrap_or(0)));
            for i in list(v, "developments") {
                out.push(format!("{} of {}: {}{}", text(i, "instance"), text(i, "graph"), text(i, "status"), i.get("outcome").and_then(Value::as_str).map_or(String::new(), |o| format!(" ({o})"))));
            }
            for a in list(v, "active") {
                out.push(format!("under way: {} of {}", text(a, "instance"), text(a, "graph")));
                for o in list(a, "occurrences") {
                    out.push(format!("    occurrence {} of {}: {}", text(o, "id"), text(o, "node"), text(o, "status")));
                }
                for o in list(a, "obligations") {
                    out.push(format!("    obligation {} ({}): {}", text(o, "id"), text(o, "obligation"), text(o, "status")));
                }
            }
        }
        "compare" => {
            let ticks = v.get("ticks").cloned().unwrap_or(Value::Null);
            out.push(format!("compared from tick {}: {} tick(s) of {} and {}", int(v, "compared_from").unwrap_or(0), int(v, "compared_ticks").unwrap_or(0), int(&ticks, "expected").unwrap_or(0), int(&ticks, "actual").unwrap_or(0)));
            if v.get("identical") == Some(&Value::Bool(true)) {
                out.push("identical: no input and no state differs".into());
            }
            if let Some(i) = v.get("first_differing_input").filter(|i| **i != Value::Null) {
                out.push(format!("first differing input: {} before tick {}{}", text(i, "kind"), int(i, "tick").unwrap_or(0), i.get("call").and_then(Value::as_str).map_or(String::new(), |c| format!(" ({c})"))));
                out.push(format!("    expected {}", json::encode(i.get("expected").unwrap_or(&Value::Null))));
                out.push(format!("    actual   {}", json::encode(i.get("actual").unwrap_or(&Value::Null))));
            }
            if let Some(t) = v.get("transition").filter(|t| **t != Value::Null) {
                out.push(format!("first differing state transition: tick {} component {}", int(t, "tick").unwrap_or(0), text(t, "component")));
                out.push(format!("    expected {}", shown(t.get("expected").unwrap_or(&Value::Null))));
                out.push(format!("    actual   {}", shown(t.get("actual").unwrap_or(&Value::Null))));
            }
            if let Some(e) = v.get("event").filter(|e| **e != Value::Null) {
                out.push(format!("first differing causal event ({}):", text(e, "component")));
                for side in ["expected", "actual"] {
                    out.push(format!("    {side:<8} {}", e.get(side).filter(|r| **r != Value::Null).map_or("no such event".to_string(), row_line)));
                }
            }
            if let Some(first) = v.get("first").and_then(Value::as_str) {
                out.push(format!("the {first} differs first"));
            }
        }
        _ => out.push(json::encode(v)),
    }
    out.join("\n")
}
