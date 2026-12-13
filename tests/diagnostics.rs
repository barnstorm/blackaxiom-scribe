//! Diagnostics (BA-CAR-002 SC-R01.T2, SC-R03.T2; SCRIBE 5 and 18; AUT-006): a field of the project document that
//! nothing reads is reported at the field, with a code, its place in `project.json` (line and column), what else
//! it names and the profile it was judged against; a field of the wrong kind is an error at the field; and every
//! diagnostic, of every module, carries its code and its place. Through the paths a host or an author uses: the CLI
//! (`scribe validate <dir> --json`) and the studio (`GET /api/state`).

use nexus::{json, Value};
use scribe::studio::StudioState;
use scribe::workspace::{list, text, Project, PROJECT_FILE};
use std::path::{Path, PathBuf};

fn v(t: &str) -> Value {
    json::parse(t).unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-diagnostics-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// A project with every module on and the definitions the cases below sit in.
const BASE: &str = r#"{"modules": {"world": true, "narrative": true, "actors": true},
  "event_types": [{"id": "t:event", "fields": []}],
  "world_actions": [{"id": "t:act", "command": "core:emit", "inputs": []}],
  "graphs": [{"id": "t:g", "nodes": [{"id": "t:n", "kind": "narrative", "outcomes": [{"id": "done", "effects": []}]}],
              "roles": [{"id": "t:r", "mode": "dynamic"}], "edges": [], "obligations": [],
              "activation_triggers": [{"id": "t:t", "event_type": "t:event"}]}],
  "needs": [{"id": "t:need", "rate_per_tick": 1, "threshold": 10}],
  "goals": [{"id": "t:goal", "wants": {"a.b": true}, "need": "t:need", "need_min": 10}],
  "actions": [{"id": "t:do", "requires": {}, "produces": {"a.b": true}, "targets": [{"name": "who", "believed": "ready"}]}],
  "archetypes": [{"id": "t:kind", "needs": {}}],
  "actors": [{"id": "t:agent", "archetype": "t:kind", "knows": {}}],
  "rules": [{"id": "t:rule", "trigger": "t:event", "effects": []}],
  "decision_profiles": [{"id": "t:profile", "goal": {}, "plan": {}}],
  "actor_settings": {"goal_hysteresis": 10}}"#;

/// The cases: (what is added to the document, the code, the path of the diagnostic, the key its range must start at).
fn unknown_cases() -> Vec<(Value, &'static str, String, String)> {
    let mut out = Vec::new();
    let mut add = |js: &str, code: &'static str, path: String| {
        let doc = v(js);
        let key = if code == "UNKNOWN_SECTION" { path.clone() } else { path.rsplit('/').next().unwrap().to_string() };
        out.push((doc, code, path, key));
    };
    add(r#"{"bogus_section": []}"#, "UNKNOWN_SECTION", "bogus_section".to_string());
    add(r#"{"resources": [{"id": "t:gold", "unit": "each", "colur": "yellow"}]}"#, "UNKNOWN_FIELD", "resources/t:gold/colur".to_string());
    add(r#"{"rules": [{"id": "t:glow", "trigger": "t:event", "effects": [], "efects": []}]}"#, "UNKNOWN_FIELD", "rules/t:glow/efects".to_string());
    add(r#"{"world_actions": [{"id": "t:walk", "command": "core:emit", "preconditoin": {}}]}"#, "UNKNOWN_FIELD", "world_actions/t:walk/preconditoin".to_string());
    add(r#"{"goals": [{"id": "t:rest", "wants": {}, "urgencyy": 1}]}"#, "UNKNOWN_FIELD", "goals/t:rest/urgencyy".to_string());
    add(r#"{"actions": [{"id": "t:wait", "produces": {}, "costr": 1}]}"#, "UNKNOWN_FIELD", "actions/t:wait/costr".to_string());
    add(r#"{"actors": [{"id": "t:bystander", "archetype": "t:kind", "entty": "individual:x"}]}"#, "UNKNOWN_FIELD", "actors/t:bystander/entty".to_string());
    add(r#"{"actor_settings": {"budget": 3}}"#, "UNKNOWN_FIELD", "actor_settings/budget".to_string());
    add(r#"{"decision_profiles": [{"id": "t:quick", "stages": 2}]}"#, "UNKNOWN_FIELD", "decision_profiles/t:quick/stages".to_string());
    add(r#"{"graphs": [{"id": "t:h", "bogus_graph_field": "x", "nodes": []}]}"#, "UNKNOWN_FIELD", "graphs/t:h/bogus_graph_field".to_string());
    add(r#"{"graphs": [{"id": "t:k", "nodes": [{"id": "t:kn", "timout": 3, "outcomes": [{"id": "done"}]}]}]}"#, "UNKNOWN_FIELD", "graphs/t:k/nodes/t:kn/timout".to_string());
    add(r#"{"graphs": [{"id": "t:m", "roles": [{"id": "t:mr", "bogus_role_field": "occurrence"}], "nodes": []}]}"#, "UNKNOWN_FIELD", "graphs/t:m/roles/t:mr/bogus_role_field".to_string());
    add(r#"{"graphs": [{"id": "t:p", "nodes": [{"id": "t:pn", "outcomes": [{"id": "done"}]}], "edges": [{"id": "t:pe", "source": "t:pn", "target": "t:pn", "kind": "requires", "instance_scope": "arc"}]}]}"#, "UNKNOWN_FIELD", "graphs/t:p/edges/t:pe/instance_scope".to_string());
    add(r#"{"graphs": [{"id": "t:q", "nodes": [{"id": "t:qn", "outcomes": [{"id": "done", "efects": []}]}]}]}"#, "UNKNOWN_FIELD", "graphs/t:q/nodes/t:qn/outcomes/done/efects".to_string());
    add(r#"{"graphs": [{"id": "t:s", "nodes": [{"id": "t:sn", "eligibility": {"op": "event_occurred", "event_type": "t:event", "withi": 2}, "outcomes": [{"id": "done"}]}]}]}"#, "UNKNOWN_FIELD", "graphs/t:s/nodes/t:sn/eligibility/withi".to_string());
    add(r#"{"entity_types": [{"id": "t:thing", "attributes": [{"key": "size", "type": "int", "unite": "each"}]}]}"#, "UNKNOWN_FIELD", "entity_types/t:thing/attributes/size/unite".to_string());
    add(r#"{"event_types": [{"id": "t:signal", "fields": [{"name": "who", "kind": "entity", "label2": "Who"}]}]}"#, "UNKNOWN_FIELD", "event_types/t:signal/fields/#0/label2".to_string());
    out
}

/// A project on disk made of `BASE` and `more`, as the studio writes it.
fn project_with(name: &str, more: &Value) -> PathBuf {
    let dir = temp_dir(name);
    let p = Project::create(&dir, "blank").unwrap();
    let mut doc = p.doc.clone();
    let Value::Map(m) = &mut doc else { unreachable!() };
    for (k, x) in v(BASE).as_map().unwrap() {
        m.insert(k.clone(), x.clone());
    }
    for (k, x) in more.as_map().unwrap() {
        // A case that repeats a section adds to it.
        if let (Some(Value::List(ours)), Value::List(theirs)) = (m.get(k), x) {
            let joined = Value::List(ours.iter().chain(theirs.iter()).cloned().collect());
            m.insert(k.clone(), joined);
        } else {
            m.insert(k.clone(), x.clone());
        }
    }
    let p = Project { dir: dir.clone(), doc, layout: Value::Map(Default::default()) };
    p.save_doc().unwrap();
    dir
}

/// What `scribe validate <dir> --json` says, through the CLI itself.
fn cli_validate(dir: &Path) -> Value {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).arg("validate").arg(dir).arg("--json").output().expect("the scribe binary is built beside the tests");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    json::parse(&text).unwrap_or_else(|e| panic!("validate --json prints JSON ({e}): {text}"))
}

/// The line and column of a range name the start of `key` in `project.json`.
fn points_at(dir: &Path, d: &Value, key: &str) {
    let r = d.get("source_range").expect("every diagnostic says where it is");
    let file = std::fs::read_to_string(dir.join(PROJECT_FILE)).unwrap();
    let line = file.lines().nth((r.get("start_line").and_then(Value::as_int).unwrap_or(1) - 1) as usize).expect("a line of the file");
    let col = (r.get("start_column").and_then(Value::as_int).unwrap_or(1) - 1) as usize;
    assert!(line[col..].starts_with(&format!("\"{key}\"")), "{key}: the range points at {:?}, not at the key ({:?}): {}", &line[col..col + 30], r, text(d, "path"));
}

fn check(diags: &[Value], dir: &Path, code: &str, path: &str, key: &str) {
    let found: Vec<&Value> = diags.iter().filter(|d| text(d, "code") == code).collect();
    let d = found.iter().find(|d| text(d, "path") == path).unwrap_or_else(|| panic!("no {code} at {path}; got {:#?}", found.iter().map(|d| (text(d, "code"), text(d, "path"))).collect::<Vec<_>>()));
    assert_eq!(text(d, "severity"), if code == "UNKNOWN_FIELD" || code == "UNKNOWN_SECTION" { "warning" } else { "error" }, "{code} at {path}");
    assert_eq!(text(d, "source_uri"), PROJECT_FILE, "the file the range is in");
    assert_eq!(text(d, "target_profile"), "minimal", "the profile it was judged against");
    assert!(!text(d, "message").is_empty());
    points_at(dir, d, key);
}

/// One unknown field in each section of the document, an unknown section, a key inside a beat, a role, a connection,
/// an outcome, a condition, an attribute and an event field: each is a warning at the field, with its code, its
/// place in `project.json` (the line and column of the key), and what to do; the CLI's `--json` and the studio's
/// state say the same; nothing is dropped from the document; and an extension key (`x_...`) is not reported.
#[test]
fn an_unknown_field_in_every_section_is_reported_at_the_field_with_its_place() {
    for (i, (more, code, path, key)) in unknown_cases().into_iter().enumerate() {
        let dir = project_with(&format!("unknown{i}"), &more);
        let cli = cli_validate(&dir);
        if !path.starts_with("graphs/") {
            assert_eq!(cli.get("ok"), Some(&Value::Bool(true)), "an unknown field is a warning: the project still validates: {cli:?}");
        }
        check(list(&cli, "diagnostics"), &dir, code, &path, &key);
        // The studio's state says the same, and the document is as it was written.
        let mut studio = StudioState::new(Project::load(&dir).unwrap());
        let (_, state) = studio.handle("GET", "/api/state", "");
        check(list(&state, "diagnostics"), &dir, code, &path, &key);
        let on_disk = Project::load(&dir).unwrap().doc;
        let (ptr, last) = (path.rsplit_once('/').map(|(a, _)| a.to_string()).unwrap_or_default(), path.rsplit('/').next().unwrap().to_string());
        let parent = if ptr.is_empty() { &on_disk } else { at(&on_disk, &ptr) };
        assert!(parent.get(&last).is_some(), "{path} is kept in the document as written");
        let _ = std::fs::remove_dir_all(&dir);
    }
    // An extension key is kept and not reported.
    let dir = project_with("extension", &v(r#"{"goals": [{"id": "t:own", "wants": {}, "x_mine": 1}], "x_notes": {"why": "for a tool"}}"#));
    let cli = cli_validate(&dir);
    assert!(!list(&cli, "diagnostics").iter().any(|d| text(d, "code").starts_with("UNKNOWN_")), "{:?}", list(&cli, "diagnostics"));
    let kept = Project::load(&dir).unwrap().doc;
    assert_eq!(list(&kept, "goals").iter().find(|g| text(g, "id") == "t:own").and_then(|g| g.get("x_mine")), Some(&Value::Int(1)), "the extension key is kept");
    assert_eq!(kept.get("x_notes").and_then(|x| x.get("why")).and_then(Value::as_str), Some("for a tool"), "the extension section is kept");
    let _ = std::fs::remove_dir_all(&dir);
}

fn at<'a>(doc: &'a Value, path: &str) -> &'a Value {
    let mut cur = doc;
    for seg in path.split('/') {
        cur = match cur {
            Value::Map(m) => m.get(seg).unwrap_or_else(|| panic!("{seg} in the document")),
            Value::List(l) => l.iter().find(|e| text(e, "id") == seg || text(e, "key") == seg || e.as_str() == Some(seg) || seg.strip_prefix('#').and_then(|n| l.get(n.parse::<usize>().unwrap())).is_some()).unwrap_or_else(|| panic!("{seg} in the list")),
            other => panic!("{seg} in {other:?}"),
        };
    }
    cur
}

/// A field of the wrong kind, in each module's own definitions: an error at the field, with its code and its place,
/// naming what was found, and the export refused.
#[test]
fn an_invalid_field_is_an_error_at_the_field_with_its_code_and_place() {
    let cases: Vec<(Value, &str, String, &str, &str)> = vec![
        (v(r#"{"goals": [{"id": "t:bad", "wants": {}, "priority_class": "high"}]}"#), "INVALID_FIELD", "goals/t:bad/priority_class".to_string(), "priority_class", "whole number"),
        (v(r#"{"actions": [{"id": "t:bad", "produces": {}, "capabilities": "strong"}]}"#), "INVALID_FIELD", "actions/t:bad/capabilities".to_string(), "capabilities", "list of names"),
        (v(r#"{"actors": [{"id": "t:bad", "archetype": "t:kind", "knows": ["a.b"]}]}"#), "INVALID_FIELD", "actors/t:bad/knows".to_string(), "knows", "object"),
        (v(r#"{"graphs": [{"id": "t:bad", "nodes": [{"id": "t:n2", "policy": "sneaky", "outcomes": [{"id": "done"}]}]}]}"#), "INVALID_FIELD", "graphs/t:bad/nodes/t:n2/policy".to_string(), "policy", "control policy"),
        (v(r#"{"graphs": [{"id": "t:bad", "nodes": [{"id": "t:n3", "repeat": {"max_count": 0}, "outcomes": [{"id": "done"}]}]}]}"#), "INVALID_FIELD", "graphs/t:bad/nodes/t:n3/repeat/max_count".to_string(), "max_count", "at least 1"),
        (v(r#"{"entities": [{"id": "t:one", "type": "t:thing", "attrs": {"size": "big"}}], "entity_types": [{"id": "t:thing", "attributes": [{"key": "size", "type": "int"}]}]}"#), "INVALID_FIELD", "entities/t:one/attrs/size".to_string(), "size", "whole number"),
        (v(r#"{"intent_order": "random"}"#), "INVALID_FIELD", "intent_order".to_string(), "intent_order", "stable or rotating"),
    ];
    for (i, (more, code, path, key, words)) in cases.into_iter().enumerate() {
        let dir = project_with(&format!("invalid{i}"), &more);
        let cli = cli_validate(&dir);
        assert_eq!(cli.get("ok"), Some(&Value::Bool(false)), "{code} at {path} fails validation: {cli:?}");
        let diags = list(&cli, "diagnostics");
        let d = diags.iter().find(|d| text(d, "code") == code && text(d, "path") == path).unwrap_or_else(|| panic!("no {code} at {path}; got {:#?}", diags.iter().map(|d| (text(d, "code"), text(d, "path"), text(d, "message"))).collect::<Vec<_>>()));
        assert_eq!(text(d, "severity"), "error");
        assert!(text(d, "message").contains(words), "{}", text(d, "message"));
        points_at(&dir, d, key);
        let mut studio = StudioState::new(Project::load(&dir).unwrap());
        let (status, _) = studio.handle("POST", "/api/export", "");
        assert_eq!(status, 400, "the export is refused while an invalid field stands");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Every diagnostic of a real project, through the CLI: a code, a file, a range inside it, and the profile. The
/// example projects as they stand.
#[test]
fn every_diagnostic_of_the_examples_carries_its_code_and_its_place() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for example in ["examples/alife", "examples/stock", "examples/stock/layout.json"] {
        let dir = root.join(example);
        let dir = if dir.is_file() { dir.parent().unwrap().to_path_buf() } else { dir };
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).arg("validate").arg(&dir).arg("--json").output().unwrap();
        let cli: Value = json::parse(&String::from_utf8_lossy(&out.stdout)).unwrap();
        let diags = list(&cli, "diagnostics");
        assert!(!diags.is_empty(), "{example} has diagnostics");
        let file = std::fs::read_to_string(dir.join(PROJECT_FILE)).unwrap();
        let lines: Vec<&str> = file.lines().collect();
        for d in diags {
            assert!(!text(d, "code").is_empty(), "a diagnostic without a code: {d:?}");
            assert_eq!(text(d, "source_uri"), PROJECT_FILE);
            let r = d.get("source_range").expect("a diagnostic without a place");
            let (sl, sc) = (r.get("start_line").and_then(Value::as_int).unwrap() as usize, r.get("start_column").and_then(Value::as_int).unwrap() as usize);
            assert!(sl >= 1 && sl <= lines.len() && sc >= 1 && sc <= lines[sl - 1].len() + 1, "{:?} is not a place in {example}: {d:?}", r);
            assert!(text(d, "target_profile") == "persistent_society" || text(d, "target_profile") == "minimal", "{d:?}");
        }
    }
}
