//! Calibration: does an action end the same way when the simulation resolves it as it does in play?
//!
//! A game saves its outcome telemetry (`blackaxiom_host::Session::telemetry`): one record per action, with who carried
//! it out, whether it succeeded, the code, how long it took and what the host measured. A calibration runs one of
//! the project's living runs over many seeds to get the abstract outcomes of the same actions, and compares the two
//! with ANIMUS's own checks (`animus::calibration`, A10). The studio decides nothing here: it gathers the two sets
//! of records and reports what the engine's comparison says.
//!
//! A calibration in `calibrations`:
//! ```json
//! {"id": "calibration:raids", "run": "run:week", "seeds": [1, 2, 3], "recorded": ["telemetry/session1.json"],
//!  "checks": [{"id": "check:raid", "action": "action:raid", "min_samples": 20, "max_success_delta": 100,
//!              "max_duration_delta": 1, "max_code_delta": 150, "measures": {"harm": 1}, "exact": ["goods"]}]}
//! ```
//! - `seeds`, or `seed_count` for seeds 1 to n.
//! - `recorded`: telemetry files, relative to the project folder. `recorded_records` gives records inline.
//! - Abstract outcomes are the run's records carried out by the actor engine's own executor. Embodied outcomes are
//!   the recorded ones carried out by any other executor.
//! - Rates are in permille, durations in ticks, measures in their own units.

use crate::living;
use crate::workspace::{list, text};
use crate::world::{Diagnostic, Severity};
use crate::Build;
use animus::calibration::{CalibrationCheck, OutcomeSummary};
use nexus::{json, Value};
use std::path::Path;

pub const TELEMETRY_FORMAT: &str = "blackaxiom.outcome_telemetry";

fn embodied(r: &Value) -> bool {
    r.get("executor").and_then(Value::as_str).map_or(true, |e| e != animus::DEFAULT_EXECUTOR)
}

fn seeds(spec: &Value) -> Vec<u64> {
    let listed: Vec<u64> = list(spec, "seeds").iter().filter_map(Value::as_int).filter(|s| *s >= 0).map(|s| s as u64).collect();
    if !listed.is_empty() {
        return listed;
    }
    (1..=spec.get("seed_count").and_then(Value::as_int).unwrap_or(0).max(0) as u64).collect()
}

/// What is wrong with the project's calibrations as written.
pub fn check(doc: &Value) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut push = |severity: Severity, code: &str, path: String, message: String| out.push(Diagnostic::new(severity, "editor", code, path, message));
    let mut seen = std::collections::BTreeSet::new();
    for c in list(doc, "calibrations") {
        let path = format!("calibrations/{}", text(c, "id"));
        if !text(c, "id").contains(':') {
            push(Severity::Error, "INVALID_IDENTIFIER", path.clone(), "identifier must look like namespace:name".into());
        }
        if !seen.insert(text(c, "id")) {
            push(Severity::Error, "DUPLICATE_ID", path.clone(), format!("{} is defined more than once", text(c, "id")));
        }
        if !list(doc, "living_runs").iter().any(|r| text(r, "id") == text(c, "run")) {
            push(Severity::Error, "UNKNOWN_REFERENCE", path.clone(), format!("living run {:?} does not exist", text(c, "run")));
        }
        if seeds(c).is_empty() {
            push(Severity::Error, "MISSING_FIELD", path.clone(), "give the seeds to run, or a seed count".into());
        }
        if list(c, "recorded").is_empty() && list(c, "recorded_records").is_empty() {
            push(Severity::Warning, "NO_RECORDED", path.clone(), "no recorded outcomes are named, so there is nothing to compare with".into());
        }
        if list(c, "checks").is_empty() {
            push(Severity::Warning, "NO_CHECKS", path.clone(), "no checks, so the calibration compares nothing".into());
        }
        for k in list(c, "checks") {
            let kpath = format!("{path}/checks/{}", text(k, "id"));
            match CalibrationCheck::from_value(k) {
                Err(e) => push(Severity::Error, "INVALID_CHECK", kpath, e.message),
                Ok(k) => {
                    if !list(doc, "actions").iter().any(|a| text(a, "id") == k.action) {
                        push(Severity::Warning, "UNKNOWN_REFERENCE", kpath, format!("action {:?} does not exist", k.action));
                    }
                }
            }
        }
    }
    out
}

/// Reads the outcome records of one telemetry document.
pub fn records_of(telemetry: &Value) -> Result<Vec<Value>, String> {
    if telemetry.get("format").and_then(Value::as_str) != Some(TELEMETRY_FORMAT) {
        return Err(format!("not outcome telemetry (format {TELEMETRY_FORMAT})"));
    }
    Ok(list(telemetry, "records").to_vec())
}

/// Runs one calibration. `dir` is the project folder, for the recorded telemetry files.
pub fn run(build: &Build, doc: &Value, spec: &Value, dir: Option<&Path>) -> Result<Value, String> {
    let living_run = list(doc, "living_runs").iter().find(|r| text(r, "id") == text(spec, "run")).ok_or_else(|| format!("living run {:?} does not exist", text(spec, "run")))?;
    let seeds = seeds(spec);
    if seeds.is_empty() {
        return Err("give the seeds to run, or a seed count".into());
    }
    let mut abstract_records = Vec::new();
    for seed in &seeds {
        let report = living::run_seeded(build, doc, living_run, Some(*seed)).map_err(|e| format!("seed {seed}: {e}"))?;
        abstract_records.extend(list(report.get("telemetry").unwrap_or(&Value::Null), "records").iter().filter(|r| !embodied(r)).cloned());
    }
    let mut recorded: Vec<Value> = list(spec, "recorded_records").to_vec();
    let mut sources = Vec::new();
    for f in list(spec, "recorded") {
        let name = f.as_str().ok_or("a recorded file is named by its path")?;
        let dir = dir.ok_or("recorded files need the project folder")?;
        let path = dir.join(name);
        let body = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let telemetry = json::parse(&body).map_err(|e| format!("{}: {}", path.display(), e.message))?;
        let records = records_of(&telemetry).map_err(|e| format!("{}: {e}", path.display()))?;
        sources.push(Value::map([("file", name.into()), ("records", (records.len() as i64).into()), ("bundle_hash", telemetry.get("bundle_hash").cloned().unwrap_or(Value::Null))]));
        recorded.extend(records);
    }
    let embodied_records: Vec<Value> = recorded.into_iter().filter(embodied).collect();
    let mut checks = Vec::new();
    for k in list(spec, "checks") {
        let check = CalibrationCheck::from_value(k).map_err(|e| e.message)?;
        checks.push(check.compare(&OutcomeSummary::of(&check.action, &abstract_records), &OutcomeSummary::of(&check.action, &embodied_records)));
    }
    let failed = checks.iter().filter(|c| c.get("passed") != Some(&Value::Bool(true))).count() as i64;
    Ok(Value::map([
        ("calibration", text(spec, "id").into()),
        ("run", text(spec, "run").into()),
        ("seeds", Value::List(seeds.iter().map(|s| Value::from(*s as i64)).collect())),
        ("abstract_records", (abstract_records.len() as i64).into()),
        ("embodied_records", (embodied_records.len() as i64).into()),
        ("recorded", Value::List(sources)),
        ("checks", Value::List(checks)),
        ("failed", failed.into()),
    ]))
}
