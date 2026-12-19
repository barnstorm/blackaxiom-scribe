//! Scenario runner: executes a scenario on a real, isolated EDICT world and reports what happened.
//!
//! The runner never decides an outcome itself. It submits commands, steps the world, and reads receipts,
//! the event journal, rule traces and state back from the runtime. Three things are derived here and are
//! labelled as such in the report: the per-tick state differences, the author's own checks (evaluated with
//! the runtime's expression evaluator on a copy of the state), and the ledger conservation totals.
//!
//! Every run starts from a fresh world built from the package, so a run cannot change the project, a
//! previous run, or anything outside this process.

use crate::workspace::{list, text};
use edict::rules::Expr;
use edict::{World, WorldPackage};
use nexus::{Intent, Status, Value};
use std::collections::BTreeMap;

pub const RUN_ISSUER: &str = "host:scenario";

type Balances = BTreeMap<(String, String), (i64, i64)>;

struct Snapshot {
    balances: Balances,
    attrs: BTreeMap<(String, String), Value>,
    entities: BTreeMap<String, bool>,
    relationships: BTreeMap<String, String>,
}

fn snapshot(w: &World) -> Snapshot {
    let st = w.state();
    let mut balances = BTreeMap::new();
    let name = |l| st.name(l).to_string();
    for a in st.accounts.iter() {
        for line in &a.lines {
            balances.insert((name(a.id), name(line.resource)), (line.balance.unwrap_or(0), line.reserved.unwrap_or(0)));
        }
    }
    let mut attrs = BTreeMap::new();
    for e in st.entities.iter() {
        let id = name(e.id);
        for (k, v) in st.attrs(&id).unwrap_or_default() {
            attrs.insert((id.clone(), k.to_string()), v);
        }
    }
    Snapshot {
        balances,
        attrs,
        entities: st.entities.iter().map(|e| (name(e.id), e.active)).collect(),
        relationships: st.relationships.iter().map(|r| (name(r.id), format!("{} {} → {}", name(r.kind), name(r.from), name(r.to)))).collect(),
    }
}

fn changes(before: &Snapshot, after: &Snapshot, w: &World) -> Vec<Value> {
    let mut out = Vec::new();
    let owner = |acct: &str| w.state().account(acct).map_or(String::new(), |a| w.state().name(a.owner).to_string());
    let keys: std::collections::BTreeSet<_> = before.balances.keys().chain(after.balances.keys()).cloned().collect();
    for k in keys {
        let (b, a) = (before.balances.get(&k).copied().unwrap_or((0, 0)), after.balances.get(&k).copied().unwrap_or((0, 0)));
        if b != a {
            out.push(Value::map([
                ("kind", "balance".into()),
                ("account", k.0.as_str().into()),
                ("owner", owner(&k.0).as_str().into()),
                ("resource", k.1.as_str().into()),
                ("before", b.0.into()),
                ("after", a.0.into()),
                ("held_before", b.1.into()),
                ("held_after", a.1.into()),
            ]));
        }
    }
    let keys: std::collections::BTreeSet<_> = before.attrs.keys().chain(after.attrs.keys()).cloned().collect();
    for k in keys {
        let (b, a) = (before.attrs.get(&k), after.attrs.get(&k));
        if b != a {
            out.push(Value::map([
                ("kind", "attribute".into()),
                ("entity", k.0.as_str().into()),
                ("key", k.1.as_str().into()),
                ("before", b.cloned().unwrap_or(Value::Null)),
                ("after", a.cloned().unwrap_or(Value::Null)),
            ]));
        }
    }
    for (id, active) in &after.entities {
        match before.entities.get(id) {
            None => out.push(Value::map([("kind", "entity_created".into()), ("entity", id.as_str().into())])),
            Some(was) if *was && !*active => out.push(Value::map([("kind", "entity_archived".into()), ("entity", id.as_str().into())])),
            _ => {}
        }
    }
    for (id, desc) in &after.relationships {
        if !before.relationships.contains_key(id) {
            out.push(Value::map([("kind", "relationship_created".into()), ("relationship", id.as_str().into()), ("description", desc.as_str().into())]));
        }
    }
    for (id, desc) in &before.relationships {
        if !after.relationships.contains_key(id) {
            out.push(Value::map([("kind", "relationship_removed".into()), ("relationship", id.as_str().into()), ("description", desc.as_str().into())]));
        }
    }
    out
}

fn strs(l: &[String]) -> Value {
    Value::List(l.iter().map(|s| s.as_str().into()).collect())
}

/// Author checks, evaluated by the runtime's expression evaluator on a copy of the committed state.
fn run_checks(doc: &Value, w: &World) -> (Vec<Value>, bool) {
    let mut all = true;
    let mut out = Vec::new();
    for c in list(doc, "checks") {
        let mut state = w.state().clone();
        let (result, message) = match Expr::parse(c.get("expr").unwrap_or(&Value::Null)).and_then(|e| e.eval(&mut state, None)) {
            Ok(Value::Bool(true)) => ("pass", String::new()),
            Ok(Value::Bool(false)) => ("fail", String::new()),
            Ok(other) => ("error", format!("the check must be true or false, got {}", nexus::json::encode(&other))),
            Err(e) => ("error", e.message),
        };
        all &= result == "pass";
        out.push(Value::map([("id", text(c, "id").into()), ("label", text(c, "label").into()), ("result", result.into()), ("message", message.as_str().into())]));
    }
    (out, all)
}

/// Ledger totals against the journal: what accounts hold must equal what was produced minus what was consumed.
fn conservation(w: &World) -> (Vec<Value>, bool) {
    let mut produced: BTreeMap<String, i64> = BTreeMap::new();
    let mut consumed: BTreeMap<String, i64> = BTreeMap::new();
    for e in w.events() {
        let q = e.payload.get("quantity").and_then(Value::as_int).unwrap_or(0);
        let r = e.payload.get("resource").and_then(Value::as_str).unwrap_or("").to_string();
        match e.event_type.as_str() {
            "resource.produced" => *produced.entry(r).or_insert(0) += q,
            "resource.consumed" => *consumed.entry(r).or_insert(0) += q,
            _ => {}
        }
    }
    let mut all = true;
    let mut out = Vec::new();
    for res in &w.content().resources {
        let held: i64 = w.state().label(res).map_or(0, |r| w.state().accounts.unordered().map(|a| a.balance(r)).sum());
        let (p, c) = (produced.get(res).copied().unwrap_or(0), consumed.get(res).copied().unwrap_or(0));
        let ok = held == p - c;
        all &= ok;
        out.push(Value::map([("resource", res.as_str().into()), ("held", held.into()), ("produced", p.into()), ("consumed", c.into()), ("ok", ok.into())]));
    }
    (out, all)
}

fn final_state(w: &World) -> Value {
    let st = w.state();
    let name = |l| Value::from(&*st.name(l));
    let ints = |a: &edict::state::Account, of: fn(&edict::state::Line) -> Option<i64>| Value::Map(a.lines.iter().filter_map(|l| Some(((&*st.name(l.resource)).into(), Value::Int(of(l)?)))).collect());
    Value::map([
        (
            "entities",
            Value::List(
                st.entities
                    .iter()
                    .map(|e| Value::map([("id", name(e.id)), ("type", name(e.etype)), ("active", e.active.into()), ("attrs", Value::Map(st.attrs(&st.name(e.id)).unwrap_or_default().into()))]))
                    .collect(),
            ),
        ),
        (
            "accounts",
            Value::List(
                st.accounts
                    .iter()
                    .map(|a| Value::map([("id", name(a.id)), ("owner", name(a.owner)), ("balances", ints(a, |l| l.balance)), ("held", ints(a, |l| l.reserved))]))
                    .collect(),
            ),
        ),
        (
            "relationships",
            Value::List(
                st.relationships
                    .iter()
                    .map(|r| Value::map([("id", name(r.id)), ("kind", name(r.kind)), ("from", name(r.from)), ("to", name(r.to))]))
                    .collect(),
            ),
        ),
    ])
}

/// Runs `scenario` (one entry of the document's `scenarios`) against `package`. `doc` supplies the checks.
pub fn run(package: &WorldPackage, doc: &Value, scenario: &Value) -> Result<Value, String> {
    let sid = text(scenario, "id");
    let until = scenario.get("until").and_then(Value::as_int).unwrap_or(1).max(1);
    let empty = Snapshot { balances: BTreeMap::new(), attrs: BTreeMap::new(), entities: BTreeMap::new(), relationships: BTreeMap::new() };
    // Tick 1: the package's setup commands, executed by the runtime.
    let mut w = package.instantiate(true).map_err(|e| e.message)?;
    let mut ticks = Vec::new();
    let mut expectations_failed = Vec::new();
    let mut checks_failed = Vec::new();
    let (mut completed, mut refused, mut fired) = (0i64, 0i64, 0i64);
    let mut healthy = true;
    let mut before = empty;
    let mut traces_seen = 0;
    for tick in 1..=until {
        let mut commands: Vec<(Value, Option<String>)> = Vec::new();
        let mut host_triggers = Vec::new();
        if tick > 1 {
            for st in list(scenario, "steps").iter().filter(|s| s.get("tick").and_then(Value::as_int) == Some(tick)) {
                if text(st, "kind") == "host_trigger" {
                    host_triggers.push(st);
                    continue;
                }
                let op_id = format!("{sid}:{}", text(st, "id"));
                let i = Intent {
                    operation_id: op_id.clone(),
                    issuer_id: RUN_ISSUER.into(),
                    actor_ref: st.get("actor").and_then(Value::as_str).map(str::to_string),
                    action_type: text(st, "command").into(),
                    schema_version: 1,
                    effective_tick: Some(tick),
                    expected_revisions: Default::default(),
                    execution_epoch: None,
                    parameters: st.get("params").cloned().unwrap_or(Value::Map(BTreeMap::new().into())),
                };
                let submitted = w.submit_command(&i).map_err(|e| format!("{op_id}: {}", e.message))?;
                // A command refused at submission never runs; one accepted is resolved when the tick executes.
                commands.push((st.clone(), (submitted.status != Status::Rejected).then_some(op_id)));
            }
            w.step().map_err(|e| format!("tick {tick}: {}", e.message))?;
        }
        let mut host_events: BTreeMap<String, String> = BTreeMap::new();
        for st in host_triggers {
            let payload = st.get("payload").cloned().unwrap_or(Value::Map(BTreeMap::new().into()));
            for e in w.trigger_host_rules(text(st, "name"), payload).map_err(|e| e.message)? {
                host_events.insert(e.event_id.clone(), text(st, "id").to_string());
            }
        }

        let traces = &w.rule_traces()[traces_seen..];
        traces_seen = w.rule_traces().len();
        let mut event_rule: BTreeMap<&str, &str> = BTreeMap::new();
        for t in traces {
            for e in &t.event_ids {
                event_rule.insert(e, &t.rule_id);
            }
        }
        fired += traces.iter().filter(|t| t.outcome == "fired").count() as i64;

        let mut command_values = Vec::new();
        for (st, op_id) in &commands {
            let label = format!("{sid}:{}", text(st, "id"));
            let r = w.command_status(op_id.as_deref().unwrap_or(&label)).map_err(|e| e.message)?;
            let status = r.status.as_str();
            let code = r.code.map_or("", |c| c.as_str());
            if r.status == Status::Completed {
                completed += 1;
            } else {
                refused += 1;
            }
            let expect = text(st, "expect");
            let expect_code = text(st, "expect_code");
            let met = expect.is_empty() || (expect == status && (expect_code.is_empty() || expect_code == code));
            if !met {
                expectations_failed.push(text(st, "id").to_string());
            }
            command_values.push(Value::map([
                ("step_id", text(st, "id").into()),
                ("label", text(st, "label").into()),
                ("command", text(st, "command").into()),
                ("params", st.get("params").cloned().unwrap_or(Value::Null)),
                ("status", status.into()),
                ("code", code.into()),
                ("message", r.message.as_str().into()),
                ("event_ids", strs(&r.event_refs)),
                ("expect", expect.into()),
                ("expect_code", expect_code.into()),
                ("expect_met", met.into()),
            ]));
        }

        let events: Vec<Value> = w
            .events()
            .iter()
            .filter(|e| e.tick == tick)
            .map(|e| {
                let from_command = if e.cause_event_ids.is_empty() { e.correlation_id.as_deref().unwrap_or("") } else { "" };
                Value::map([
                    ("id", e.event_id.as_str().into()),
                    ("type", e.event_type.as_str().into()),
                    ("payload", e.payload.clone()),
                    ("subjects", strs(&e.subject_ids)),
                    ("causes", strs(&e.cause_event_ids)),
                    ("rule", event_rule.get(e.event_id.as_str()).copied().unwrap_or("").into()),
                    ("command", from_command.into()),
                    ("host_trigger", host_events.get(&e.event_id).map_or("", String::as_str).into()),
                ])
            })
            .collect();

        let after = snapshot(&w);
        let (checks, checks_ok) = run_checks(doc, &w);
        if !checks_ok {
            for c in &checks {
                if text(c, "result") != "pass" && !checks_failed.contains(&text(c, "id").to_string()) {
                    checks_failed.push(text(c, "id").to_string());
                }
            }
        }
        let invariants = w.check_invariants();
        let (conserved, conserved_ok) = conservation(&w);
        healthy &= invariants.is_ok() && conserved_ok;
        ticks.push(Value::map([
            ("tick", tick.into()),
            ("commands", Value::List(command_values)),
            ("events", Value::List(events)),
            ("rules", Value::List(traces.iter().map(|t| t.to_value()).collect())),
            ("changes", Value::List(changes(&before, &after, &w))),
            ("checks", Value::List(checks)),
            (
                "invariants",
                Value::map([("ok", invariants.is_ok().into()), ("message", invariants.err().map_or(String::new(), |e| e.message).as_str().into())]),
            ),
            ("conservation", Value::List(conserved)),
            ("state_hash", w.state_hash().into()),
        ]));
        before = after;
    }
    let ok = expectations_failed.is_empty() && checks_failed.is_empty() && healthy;
    Ok(Value::map([
        ("ok", ok.into()),
        (
            "manifest",
            Value::map([
                ("scenario_id", sid.into()),
                ("until", until.into()),
                ("package_id", package.package_id.as_str().into()),
                ("package_version", package.version.as_str().into()),
                ("package_hash", package.package_hash().into()),
                ("content_hash", package.content.manifest_hash().into()),
                ("seed", (package.seed as i64).into()),
                ("profile", package.profile.as_str().into()),
                ("engine_version", edict::state::ENGINE_VERSION.into()),
                ("runtime", "EDICT runtime, in process".into()),
                ("fixture", "package initial state and scenario steps; isolated world, no external providers".into()),
                ("final_state_hash", w.state_hash().into()),
                ("journal_hash", w.journal_hash().into()),
            ]),
        ),
        (
            "summary",
            Value::map([
                ("commands_completed", completed.into()),
                ("commands_refused", refused.into()),
                ("rules_fired", fired.into()),
                ("expectations_failed", strs(&expectations_failed)),
                ("checks_failed", strs(&checks_failed)),
                ("engine_healthy", healthy.into()),
            ]),
        ),
        ("rule_order", Value::List(package.content.rules.iter().map(|r| r.id.as_str().into()).collect())),
        ("ticks", Value::List(ticks)),
        ("final_state", final_state(&w)),
    ]))
}
