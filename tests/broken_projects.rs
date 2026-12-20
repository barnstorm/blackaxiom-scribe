//! Broken projects, one mistake each, through what an author uses: `scribe validate`, `scribe export` and the studio.
//! Each is refused at the field that is wrong, the two tools say the same, and a refused export leaves the last good one
//! and the project as they were. The valid project beside them gives no finding, so that a finding means something.

use nexus::{json, Value};
use scribe::workspace::{list, text};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Two depots and a hub that holds one parcel.
const GOOD: &str = r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "depot:test", "label": "Depots", "version": "0.1.0", "world_id": "depot", "seed": 1, "profile": "minimal"},
  "modules": {"world": true, "actors": false, "narrative": false},
  "units": [{"id": "depot:parcels", "label": "Parcels"}],
  "resources": [{"id": "depot:parcel", "label": "Parcel", "unit": "depot:parcels", "precision": 1, "allow_debt": false}],
  "entity_types": [{"id": "depot:place", "label": "Place", "holds_resources": true, "attributes": [{"key": "short", "type": "bool"}]}],
  "entities": [
    {"id": "place:hub", "type": "depot:place", "attrs": {"short": false}, "balances": {"depot:parcel": 1}},
    {"id": "place:north", "type": "depot:place", "attrs": {"short": true}, "balances": {}}],
  "world_actions": [{"id": "depot:ship", "label": "Ship a parcel", "command": "core:emit", "inputs": ["to"], "parameter_types": {"to": "string"},
    "precondition": {"op": "eq", "args": [{"attr": {"entity": {"event_field": "to"}, "key": "short"}}, true]},
    "effects": [{"type": "core:transfer", "args": {"from": "account:place:hub", "to": "account:place:north", "resource": "depot:parcel", "quantity": 1}}]}],
  "event_types": [{"id": "depot:ship", "label": "Shipped", "fields": [{"name": "to", "kind": "entity"}]}],
  "rules": [{"id": "depot:served", "label": "A served depot is not short", "trigger": "depot:ship", "priority": 100,
    "effects": [{"type": "core:set_attr", "args": {"entity": {"event_field": "to"}, "key": "short", "value": false}}]}],
  "scenarios": [{"id": "scenario:ship", "label": "Ship twice", "until": 3, "steps": [
    {"id": "first", "tick": 2, "command": "depot:ship", "params": {"to": "place:north"}, "expect": "completed"},
    {"id": "second", "tick": 3, "command": "depot:ship", "params": {"to": "place:north"}, "expect": "failed", "expect_code": "PRECONDITION_FAILED"}]}]
}"#;

fn good() -> Value {
    json::parse(GOOD).unwrap()
}

/// The good project with the value at `path` replaced. A number is a place in a list, and the place after the last adds.
fn with(path: &str, to: &str) -> Value {
    fn set(v: &mut Value, path: &[&str], to: Value) {
        let Some((head, rest)) = path.split_first() else {
            *v = to;
            return;
        };
        match v {
            Value::Map(m) => set(m.entry((*head).into()).or_insert(Value::Null), rest, to),
            Value::List(l) => {
                let i: usize = head.parse().unwrap();
                if i == l.len() {
                    l.push(Value::Null);
                }
                set(&mut l[i], rest, to)
            }
            other => panic!("cannot descend into {other:?} at {head}"),
        }
    }
    let mut doc = good();
    set(&mut doc, &path.split('/').collect::<Vec<_>>(), json::parse(to).unwrap());
    doc
}

fn project(tag: &str, doc: &Value) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scribe-broken-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir, doc);
    dir
}

fn write(dir: &Path, doc: &Value) {
    std::fs::write(dir.join("project.json"), scribe::workspace::pretty(doc)).unwrap();
}

fn scribe(args: &[&str], dir: &Path) -> (i32, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).arg(args[0]).arg(dir).args(&args[1..]).output().unwrap();
    (out.status.code().unwrap(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// What an author acts on: how bad, the code, the field, its line, and the repair.
type Finding = (String, String, String, i64, String);

fn findings(diagnostics: &[Value]) -> Vec<Finding> {
    let line = |d: &Value| d.get("source_range").and_then(|r| r.get("start_line")).and_then(Value::as_int).unwrap_or(0);
    diagnostics.iter().map(|d| (text(d, "severity").into(), text(d, "code").into(), text(d, "path").into(), line(d), text(d, "repair").into())).collect()
}

fn by_cli(dir: &Path) -> (i32, Vec<Finding>) {
    let (code, out) = scribe(&["validate", "--json"], dir);
    (code, findings(list(&json::parse(&out).unwrap_or_else(|e| panic!("{}: {out}", e.message)), "diagnostics")))
}

fn by_studio(dir: &Path) -> Vec<Finding> {
    let project = scribe::Project::load(dir).unwrap();
    let mut studio = scribe::studio::StudioState::new(project);
    let (status, state) = studio.handle("GET", "/api/state", "");
    assert_eq!(status, 200);
    findings(list(&state, "diagnostics"))
}

fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file()).map(|p| (p.file_name().unwrap().to_string_lossy().into(), std::fs::read(&p).unwrap())).collect()
}

#[test]
fn the_good_project_has_no_finding_and_its_refused_step_is_a_passing_test() {
    let dir = project("good", &good());
    assert_eq!(by_cli(&dir), (0, vec![]));
    assert_eq!(by_studio(&dir), vec![]);
    let (code, out) = scribe(&["run"], &dir);
    assert!(code == 0 && out.contains("PASS scenario:ship") && out.contains("second failed - PRECONDITION_FAILED"), "{out}");
    let (code, out) = scribe(&["export"], &dir);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn each_mistake_is_refused_at_its_field_by_both_tools_and_never_exported() {
    let cases = [
        // (tag, where the mistake is made, what is written there, where it is reported)
        ("effect", "rules/0/effects/0", r#"{"type": "core:not_a_real_effect", "args": {}}"#, "rules/depot:served"),
        ("command", "scenarios/0/steps/0/command", r#""depot:shp""#, "scenarios/scenario:ship/steps/first/command"),
        ("kind", "scenarios/0/steps/0/params", r#"{"to": 7}"#, "scenarios/scenario:ship/steps/first/params/to"),
        ("twice", "entity_types/0/attributes/1", r#"{"key": "short", "type": "bool"}"#, "entity_types/depot:place"),
        ("value", "entities/1/attrs/short", r#""yes""#, "entities/place:north/attrs/short"),
        ("type", "entities/1/type", r#""depot:plaice""#, "entities/place:north/type"),
        ("resource", "world_actions/0/effects/0/args/resource", r#""depot:pracel""#, "world_actions/depot:ship/effects/0"),
        ("form", "world_actions/0/precondition", r#"{"op": "sorta", "args": [1, 2]}"#, "world_actions/depot:ship"),
        ("declared", "world_actions/0/parameter_types/to", r#""entity""#, "world_actions/depot:ship"),
        ("step", "living_runs", r#"[{"id": "run:a", "until": 3, "steps": [{"tick": 2, "kind": "comand"}]}]"#, "living_runs/run:a/steps/#0/kind"),
        ("misplaced", "living_runs", r#"[{"id":"run:a","until":3,"graphs":[{"tick":2,"command":"depot:ship","params":{"to":"place:north"}}]}]"#, "living_runs/run:a/graphs/#0"),
        ("graph_list", "living_runs", r#"[{"id":"run:a","graphs":"story:start"}]"#, "living_runs/run:a/graphs"),
        ("run_list", "living_runs", r#"{"id":"run:a"}"#, "living_runs"),
        ("run_entry", "living_runs", r#"["run:a"]"#, "living_runs/#0"),
        ("steps_list", "living_runs", r#"[{"id":"run:a","steps":{"tick":2,"command":"depot:ship"}}]"#, "living_runs/run:a/steps"),
        ("expect_list", "living_runs", r#"[{"id":"run:a","expect":{"kind":"event_count","min":2}}]"#, "living_runs/run:a/expect"),
    ];
    for (tag, at, wrong, reported) in cases {
        let dir = project(tag, &good());
        assert_eq!(scribe(&["export"], &dir).0, 0);
        let exported = files(&dir.join("dist"));
        write(&dir, &with(at, wrong));
        let source = files(&dir);

        let (code, found) = by_cli(&dir);
        let errors: Vec<&Finding> = found.iter().filter(|f| f.0 == "error").collect();
        assert!(code == 1 && errors.len() == 1 && errors[0].2 == reported && errors[0].3 > 1, "{tag}: {code} {found:?}");
        assert_eq!(by_studio(&dir), found, "{tag}: the studio and the command line judge alike");

        let (code, out) = scribe(&["export"], &dir);
        assert!(code != 0 && out.contains("must be fixed before export"), "{tag}: {code} {out}");
        assert!(files(&dir.join("dist")) == exported, "{tag}: the last good export is as it was");
        assert!(files(&dir) == source, "{tag}: the project is as the author left it");

        // The repair, made: nothing is left to say.
        write(&dir, &good());
        assert_eq!(by_cli(&dir), (0, vec![]), "{tag}");
    }
}

#[test]
fn a_rule_changes_the_package_that_owns_it_and_a_label_or_the_layout_changes_none() {
    let dir = project("identity", &good());
    let export = |doc: &Value| {
        write(&dir, doc);
        let (code, out) = scribe(&["export"], &dir);
        assert_eq!(code, 0, "{out}");
        files(&dir.join("dist"))["depot.edictpack.json"].clone()
    };
    let first = export(&good());
    assert!(export(&with("rules/0/label", r#""Said another way""#)) == first, "a label");
    std::fs::write(dir.join("layout.json"), r#"{"structure": {"depot:place": [400, 120]}}"#).unwrap();
    assert!(export(&good()) == first, "the layout");
    assert!(export(&with("rules/0/priority", "5")) != first, "the rule's priority");
    assert!(export(&with("rules/0/effects/0/args/value", "true")) != first, "what the rule does");
    assert!(export(&good()) == first, "and back");
}

fn story_request(params: &str, outcome: bool) -> Value {
    let request = format!(r#"{{"type":"request_world_action","action":"depot:ship"{params}}}"#);
    let graphs = r#"[{"id":"depot:orders","version":1,"arcs":["orders"],"obligations":[],"edges":[],
        "nodes":[{"id":"depot:order","arc_id":"orders","kind":"world_action",
        "eligibility":{"op":"lit","value":"true"},"start_effects":[START],
        "outcomes":[{"id":"ordered","order":1,"when":{"op":"lit","value":"true"},"effects":[END]}]}]}]"#
        .replace("START", if outcome { "" } else { &request })
        .replace("END", if outcome { &request } else { "" });
    let mut d = with("graphs", &graphs);
    if let Value::Map(m) = &mut d {
        m.insert("modules".into(), json::parse(r#"{"world":true,"actors":false,"narrative":true}"#).unwrap());
    }
    d
}

#[test]
fn story_requests_check_actual_parameters_before_export() {
    for outcome in [false, true] {
        let good = story_request(r#","parameters":{"to":"place:north"}"#, outcome);
        let dir = project(if outcome { "outcome" } else { "start" }, &good);
        assert_eq!(by_cli(&dir), (0, vec![]));
        assert_eq!(scribe(&["export"], &dir).0, 0);
        let exported = files(&dir.join("dist"));
        let at = if outcome { "outcomes/#0/effects/#0" } else { "start_effects/#0" };
        for (params, field, code) in [
            (r#","parameters":{"to":7}"#, "/to", "INVALID_PARAMS"),
            (r#","parameters":{"ot":"place:north"}"#, "/ot", "UNKNOWN_REFERENCE"),
            ("", "/to", "MISSING_FIELD"),
            (r#","parameters":false"#, "", "INVALID_PARAMS"),
        ] {
            write(&dir, &story_request(params, outcome));
            let (status, findings) = by_cli(&dir);
            let path = format!("graphs/depot:orders/nodes/depot:order/{at}/parameters{field}");
            assert_eq!(status, 1, "{path} {findings:?}");
            assert_eq!(findings, by_studio(&dir));
            assert_eq!(findings.len(), 1, "{findings:?}");
            let (severity, diagnostic, actual, line, repair) = &findings[0];
            assert_eq!((severity.as_str(), diagnostic.as_str(), actual), ("error", code, &path));
            assert!(*line > 1);
            if !field.is_empty() && !params.is_empty() {
                let source = std::fs::read_to_string(dir.join("project.json")).unwrap();
                assert!(source.lines().nth(*line as usize - 1).unwrap().contains(&format!("\"{}\"", &field[1..])));
            }
            if field == "/ot" {
                assert!(repair.contains("\"to\""));
            }
            assert_eq!(scribe(&["export"], &dir).0, 2);
            assert_eq!(files(&dir.join("dist")), exported);
        }
        write(&dir, &good);
        assert_eq!(by_cli(&dir), (0, vec![]));
    }
}

#[test]
fn built_in_story_requests_use_the_real_operation_parser_only_with_a_world() {
    let d = story_request("", false);
    let mut doc = json::encode(&d).replace(r#""action":"depot:ship""#, r#""action":"core:emit""#);
    let at = "graphs/depot:orders/nodes/depot:order/start_effects/#0/parameters/event_type";
    let check = |doc: &str| {
        let b = scribe::build(&json::parse(doc).unwrap());
        b.diagnostics().into_iter().any(|d| d.path == at && d.code == "ENGINE_REFUSED")
    };
    assert!(check(&doc));
    assert!(!check(&doc.replace(r#""world":true"#, r#""world":false"#)));
    doc = doc.replace(r#""action":"core:emit""#, r#""action":"core:emit","parameters":{"event_type":"depot:ship"}"#);
    assert!(!check(&doc));
}

#[test]
fn a_command_misplaced_after_a_valid_graph_id_cannot_be_a_passing_run() {
    let mut doc = story_request(r#","parameters":{"to":"place:north"}"#, false);
    let Value::Map(root) = &mut doc else { unreachable!() };
    root.insert("living_runs".into(), json::parse(r#"[{"id":"run:a","until":3,
        "graphs":["depot:orders",{"tick":2,"command":"depot:ship","params":{"to":"place:north"}}]}]"#).unwrap());
    let dir = project("mixed_graphs", &doc);
    let (rc, findings) = by_cli(&dir);
    assert_eq!(rc, 1);
    assert_eq!(findings, by_studio(&dir));
    assert_eq!(findings[0].2, "living_runs/run:a/graphs/#1");
    assert!(findings[0].4.contains("steps"));
    let (rc, output) = scribe(&["run"], &dir);
    assert_ne!(rc, 0, "{output}");
    assert!(!output.contains("PASS run:a"));
    let build = scribe::build(&doc);
    assert!(scribe::living::run(&build, &doc, &list(&doc, "living_runs")[0]).is_err());
}

#[test]
fn run_help_identifies_the_directory_and_the_run_without_opening_a_project() {
    let (rc, help) = scribe(&["run"], Path::new("--help"));
    assert_eq!(rc, 0, "{help}");
    assert!(help.contains("scribe run <dir>") && help.contains("--json") && help.contains("--record"));
}
