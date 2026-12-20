//! A narrative request that names an actor, and the execution authority that sends it straight to the world (NEXUS
//! 14: "Direct execution requires assigned authority and an executor. A CNG request shall not override agent
//! decisions implicitly"; NEXUS 7, 9, 12.3, I-14; EDICT Addendum 01 ED-A020).
//!
//! Since omen `dd0c9d9` a request names its actor at the top level, and the composition puts a request that names an
//! actor to that actor's decision authority unless the request's progression holds the execution authority over that
//! operation for that actor (nexus `f059d0d`). Since edict `9470558`, EDICT registers every authored world action in
//! `World::describe().schemas` beside its built-in commands; and since nexus `9170fdf` and edict `727abad`, direct
//! execution over a leased agency actor registers a disjoint operation partition at the world
//! (`core:register_decision_provider {operations}`, ED-A020) and carries its fencing epoch at B6, so the progression
//! commits its assigned operation past the actor's decision lease while the actor keeps its other operations and is
//! fenced from committing the assigned one. Here:
//!
//! - `scribe validate` reports an uncovered actor-naming request at its beat (`NO_EXECUTION_AUTHORITY`), naming the
//!   request, the actor and the two ways to resolve it (the migration, GEN-06), and reports an action the world does
//!   not register (`UNREGISTERED_ACTION`, e.g. a host action);
//! - an authored world action is selectable in a beat's `request_world_action` control, and the execution assignment
//!   is made in the narrative view's progression form (and in the authority scope's own form), saved, exported in the
//!   project's one symbol file as NEXUS's `authority_scope` with `authority: "execution"`, and honoured by `scribe
//!   run` against a `persistent_society` world where the actor holds a whole-actor decision lease;
//! - NEXUS's own `declare_operations` (with the project's actor-entity identities registered) judges what is authored,
//!   so every refusal it would give the host at session open — including conflicting holders under an actor's two
//!   names — is an error at the scope, and the export is refused with it;
//! - an assigned operation partitions the leased actor: the progression commits its assigned world action, the actor
//!   still commits its other world actions under its agency lease across save/load, and the actor's own intent for the
//!   assigned operation is refused `NOT_AUTHORISED`.
//!
//! The page is the studio's own (`tests/page/harness.js` runs `src/studio_ui.html` under Node).

use nexus::{json, Value};
use scribe::studio::StudioState;
use scribe::workspace::{list, text, Project};

fn v(t: &str) -> Value {
    json::parse(t).unwrap()
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-exec-authority-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

// ------------------------------------------------------------------------------------------------ the page harness

fn step(pairs: &[(&str, &str)]) -> Value {
    Value::Map(pairs.iter().map(|(k, v)| (k.into(), Value::from(*v))).collect())
}
fn set(fk: &str, value: &str) -> Value {
    step(&[("do", "set"), ("fk", fk), ("value", value)])
}
fn click(fk: &str) -> Value {
    step(&[("do", "click"), ("fk", fk)])
}
fn view(label: &str) -> Value {
    step(&[("do", "view"), ("label", label)])
}
fn pick(kind: &str, id: &str) -> Value {
    Value::map([("do", "pick".into()), ("sel", Value::map([("kind", kind.into()), ("id", id.into())]))])
}
fn see(text: &str) -> Value {
    step(&[("do", "see"), ("text", text)])
}

/// Runs the studio page's script under Node on the studio's current state, does `steps` on its controls, and posts
/// the document the page ended with to the studio (`POST /api/doc`, as the page does). Returns the studio's state.
fn drive(studio: &mut StudioState, steps: Vec<Value>) -> Value {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (_, state) = studio.handle("GET", "/api/state", "");
    let dir = temp_dir(&format!("page-{}", RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    let (state_path, steps_path, out_path) = (dir.join("state.json"), dir.join("steps.json"), dir.join("out.json"));
    std::fs::write(&state_path, json::encode(&state)).unwrap();
    std::fs::write(&steps_path, json::encode(&Value::List(steps))).unwrap();
    let root = env!("CARGO_MANIFEST_DIR");
    let out = std::process::Command::new("node")
        .arg(format!("{root}/tests/page/harness.js"))
        .arg(format!("{root}/src/studio_ui.html"))
        .args([&state_path, &steps_path, &out_path])
        .output()
        .expect("the page tests run the studio page under Node.js, which must be on the PATH");
    let result = std::fs::read_to_string(&out_path).ok().and_then(|t| json::parse(&t).ok()).unwrap_or(Value::Null);
    assert!(out.status.success(), "the page could not do a step: {}\n{}", String::from_utf8_lossy(&out.stderr), json::encode(&result));
    assert!(list(&result, "toasts").is_empty(), "the page refused something: {:?}", list(&result, "toasts"));
    let doc = result.get("doc").cloned().expect("the page's document");
    let (status, state) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    assert_eq!(status, 200, "{state:?}");
    let _ = std::fs::remove_dir_all(&dir);
    state
}

fn diagnostics(state: &Value) -> Vec<(String, String, String, String)> {
    list(state, "diagnostics").iter().map(|d| (text(d, "severity").into(), text(d, "source").into(), text(d, "path").into(), text(d, "message").into())).collect()
}

/// The command line, from the project's folder: (succeeded, what it printed).
fn scribe(args: &[&str]) -> (bool, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

// ------------------------------------------------------------------------------------------------ the fixture

/// A `persistent_society` world (so EDICT activates decision leases and `Session::open` grants `agency:1` a
/// whole-actor decision lease on `person:a`), two actors and a progression that asks the world, every week (each
/// tick), for the authored world action `example:hang` in the actor `agent:a`'s name (`person:a`), as Corvasse's
/// `corvasse:week_opens` asks for `corvasse:hang_stranger` naming `individual:jessen`. EDICT registers every authored
/// world action in `describe().schemas` (edict `9470558`), and NEXUS + EDICT partition the leased actor's fence for an
/// assigned operation (nexus `9170fdf`, edict `727abad`). `extra` adds or replaces top-level sections.
fn doc(extra: &str) -> Value {
    let mut d = v(r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:gallows", "version": "0.1.0", "label": "Gallows", "world_id": "gallows", "seed": 1, "profile": "persistent_society"},
  "modules": {"world": true, "narrative": true, "actors": true},
  "entity_types": [
    {"id": "example:person", "label": "Person", "holds_resources": false,
     "attributes": [{"key": "last_act", "type": "string"}, {"key": "patrolled", "type": "bool"}]}
  ],
  "relationship_kinds": [], "resources": [],
  "predicates": [{"id": "patrolled", "label": "Patrolled", "type": "bool"}, {"id": "hanged", "label": "Hanged", "type": "bool"}],
  "event_types": [
    {"id": "example:hang", "label": "Hanged", "fields": []},
    {"id": "example:pardon", "label": "Pardoned", "fields": []},
    {"id": "example:patrol", "label": "Patrolled", "fields": []}
  ],
  "entities": [
    {"id": "person:a", "type": "example:person", "attrs": {"last_act": "none", "patrolled": false}},
    {"id": "person:b", "type": "example:person", "attrs": {"last_act": "none", "patrolled": false}}
  ],
  "relationships": [], "rules": [], "checks": [], "scenarios": [],
  "world_actions": [
    {"id": "example:hang", "label": "Hang someone", "command": "core:emit", "inputs": [],
     "effects": [{"type": "core:set_attr", "args": {"entity": "person:a", "key": "last_act", "value": {"lit": "hanged"}}}]},
    {"id": "example:pardon", "label": "Pardon someone", "command": "core:emit", "inputs": [], "effects": []},
    {"id": "example:patrol", "label": "Patrol the yard", "command": "core:emit", "inputs": [],
     "effects": [{"type": "core:set_attr", "args": {"entity": "person:a", "key": "patrolled", "value": {"lit": true}}}]}
  ],
  "graphs": [
    {"id": "example:gallows", "label": "The gallows' week", "version": 1, "arcs": ["gallows"], "obligations": [],
     "completion_condition": {"op": "lit", "value": "false"},
     "nodes": [
       {"id": "example:week_opens", "label": "The week opens", "arc_id": "gallows", "kind": "world_action", "priority": 10,
        "repeat": {"max_count": 100, "cooldown_ticks": 1, "count_on_select": true},
        "eligibility": {"op": "lit", "value": "true"},
        "start_effects": [{"type": "request_world_action", "action": "example:hang", "parameters": {"actor_id": "person:a"}}],
        "outcomes": [{"id": "hanged", "order": 1, "when": {"op": "request_result_is", "value": "completed"}, "effects": []},
                     {"id": "refused", "order": 2, "when": {"op": "lit", "value": "true"}, "effects": []}]}
     ],
     "edges": []}
  ],
  "trials": [], "needs": [], "goals": [], "actions": [],
  "archetypes": [{"id": "archetype:townsfolk", "label": "Townsfolk"}],
  "actors": [{"id": "agent:a", "archetype": "archetype:townsfolk", "entity": "person:a", "knows": {}},
             {"id": "agent:b", "archetype": "archetype:townsfolk", "entity": "person:b", "knows": {}}],
  "actor_runs": [], "perception": [],
  "living_runs": [
    {"id": "run:gallows", "label": "Someone hangs every week", "until": 5, "graphs": ["example:gallows"],
     "expect": [
       {"id": "hangings", "kind": "event_count", "event_type": "example:hang", "min": 3},
       {"id": "weeks_hanged", "kind": "occurrence_count", "graph": "example:gallows", "node": "example:week_opens", "outcome": "hanged", "min": 3},
       {"id": "none_refused", "kind": "occurrence_count", "graph": "example:gallows", "node": "example:week_opens", "outcome": "refused", "max": 0},
       {"id": "attr_set", "kind": "attribute", "entity": "person:a", "key": "last_act", "equals": "hanged"}
     ]}
  ]
}"#);
    if let (Value::Map(m), Value::Map(add)) = (&mut d, v(extra)) {
        m.extend(add);
    }
    d
}

fn project(name: &str, d: &Value) -> (std::path::PathBuf, StudioState) {
    let dir = temp_dir(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("project.json"), json::encode(d)).unwrap();
    (dir.clone(), StudioState::new(Project::load(&dir).unwrap()))
}

const BEAT: &str = "graphs/example:gallows/nodes/example:week_opens";
const CODE: &str = "NO_EXECUTION_AUTHORITY";

/// The finding on the beat for the request, if any.
fn finding(state: &Value) -> Option<(String, String, String, String)> {
    diagnostics(state).into_iter().find(|(_, _, p, m)| p == BEAT && m.contains(CODE))
}

/// The run's expectations, by id, as passed or not; and the run's report.
fn run_cli(dir: &std::path::Path) -> (bool, Vec<(String, bool)>, Value) {
    let (ok, out) = scribe(&["run", dir.to_str().unwrap(), "run:gallows", "--json"]);
    let report = json::parse(out.trim()).unwrap_or_else(|e| panic!("scribe run --json prints the report: {e:?}\n{out}"));
    let verdicts = list(&report, "expectations").iter().map(|e| (text(e, "id").to_string(), e.get("passed") == Some(&Value::Bool(true)))).collect();
    (ok, verdicts, report)
}

// ------------------------------------------------------------------------------------------------ the tests

/// The Corvasse regression, reproduced with an authored world action (`example:hang`) on a `persistent_society` world
/// where `person:a` is leased to `agency:1`, and resolved the first way: the request is reported `NO_EXECUTION_AUTHORITY`
/// (and not `UNREGISTERED_ACTION`) by `scribe validate`, and `scribe run` refuses it; the beat's own control offers the
/// authored world action, and the progression is assigned execution authority in the narrative view with its one-click
/// repair; the assignment is saved and exported as NEXUS's `authority_scope`; and `scribe run` commits the authored
/// world action and its effect every week past the actor's decision lease under a disjoint operation partition.
#[test]
fn an_unassigned_request_naming_an_actor_is_reported_and_runs_once_its_progression_is_assigned_execution_authority_in_the_page() {
    let (dir, mut studio) = project("assign", &doc("{}"));

    // Before: reported at the beat, by name, with both ways to resolve it; and NOT UNREGISTERED_ACTION because EDICT
    // registers authored world actions in describe().schemas.
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert!(diagnostics(&state).iter().all(|(_, _, _, m)| !m.contains("UNREGISTERED_ACTION")), "authored world actions are registered by EDICT: {:#?}", diagnostics(&state));
    let (severity, source, _, message) = finding(&state).unwrap_or_else(|| panic!("no {CODE} at {BEAT}: {:#?}", diagnostics(&state)));
    assert_eq!((severity.as_str(), source.as_str()), ("warning", "authority"));
    for words in [
        "example:gallows",
        "example:week_opens",
        "example:hang",
        "person:a",
        "agent:a",
        // What happens to it.
        "decision authority",
        "NO_DECISION_HANDLER",
        // The two ways to resolve it.
        "assign example:gallows execution authority over example:hang for person:a",
        "decision point",
    ] {
        assert!(message.contains(words), "the finding says {words:?}: {message}");
    }
    let (ok, out) = scribe(&["validate", dir.to_str().unwrap()]);
    assert!(ok, "a warning does not fail validation: {out}");
    assert!(out.contains(&format!("warning [authority] {BEAT}: {CODE}")), "scribe validate prints it: {out}");

    // `scribe run` as the content stands: every week's request is put to agent:a, nothing decides it, nobody hangs.
    let (ok, verdicts, report) = run_cli(&dir);
    assert!(!ok, "the run fails its expectations");
    assert_eq!(
        verdicts,
        vec![("hangings".to_string(), false), ("weeks_hanged".to_string(), false), ("none_refused".to_string(), false), ("attr_set".to_string(), false)]
    );
    // Each week's request was put to agent:a's decision authority and refused, and its beat ended `refused`.
    let results: Vec<(String, String)> = list(&report, "ticks").iter().flat_map(|t| list(t, "narrative_results").to_vec()).map(|r| (text(&r, "outcome").to_string(), format!("{:?}", r.get("completed")))).collect();
    assert!(results.len() >= 4 && results.iter().all(|(o, c)| o == "refused:NO_DECISION_HANDLER" && c == "Some(Bool(false))"), "{results:?}");

    // The beat's own request_world_action control offers authored world actions (re-pick example:hang through it).
    drive(&mut studio, vec![view("Progressions"), pick("graph", "example:gallows"), pick("beat", "example:week_opens"), set("b.start.0.action", "example:pardon"), set("b.start.0.action", "example:hang")]);

    // The repair, in the narrative view: the progression lists the request, unassigned, with its help (both what
    // assigned execution authority does at the world and the migration note) and its one-click repair.
    let state = drive(
        &mut studio,
        vec![
            view("Progressions"),
            pick("graph", "example:gallows"),
            see("Execution authority"),
            see("disjoint operation partition"),
            see("decision lease"),
            see("Migration: content written before requests named their actor"),
            see("example:week_opens asks for example:hang naming person:a: the actor's to decide, and nothing here decides it"),
            click("g.exec.assign.0"),
        ],
    );
    let scopes = list(&studio.project.doc, "authority_scopes").to_vec();
    assert_eq!(scopes.len(), 1, "{scopes:?}");
    let scope = &scopes[0];
    assert_eq!(scope.get("authority"), Some(&"execution".into()));
    assert_eq!(scope.get("holder"), Some(&"example:gallows".into()));
    assert_eq!(scope.get("operations"), Some(&v(r#"["example:hang"]"#)));
    assert_eq!(scope.get("actors"), Some(&v(r#"["person:a"]"#)));
    assert!(finding(&state).is_none(), "assigned, the request is not reported: {:#?}", diagnostics(&state));
    assert!(diagnostics(&state).iter().all(|(s, ..)| s != "error"), "{:#?}", diagnostics(&state));
    let scope_id = text(scope, "id").to_string();

    // Saved: the document on disk holds it, and a reload keeps it.
    let saved = json::parse(&std::fs::read_to_string(dir.join("project.json")).unwrap()).unwrap();
    assert_eq!(list(&saved, "authority_scopes"), &scopes[..]);

    // Exported: the project's one symbol file carries it as NEXUS's authority_scope, every field as authored.
    let (status, reply) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 200, "{reply:?}");
    let symbols_file = list(&reply, "files").iter().filter_map(Value::as_str).find(|f| f.ends_with(".symbols.json")).expect("a symbol file").to_string();
    let symbols = json::parse(&std::fs::read_to_string(&symbols_file).unwrap()).unwrap();
    let mut vocab = nexus::Vocabulary::new();
    vocab.add_file(&symbols).expect("NEXUS loads the exported symbol file");
    let exported = vocab.resolve(nexus::SymbolKind::AuthorityScope, &scope_id).expect("the scope is in the symbol file").definition.clone();
    assert_eq!(exported, v(r#"{"authority": "execution", "holder": "example:gallows", "operations": ["example:hang"], "actors": ["person:a"]}"#));

    // `scribe run` honours it: the week's request for the authored world action commits every week past person:a's
    // whole-actor agency lease, committing both the event and its attribute effect.
    let (ok, verdicts, report) = run_cli(&dir);
    assert!(ok, "every expectation passes: {verdicts:?}\n{}", json::encode(&report));
    assert_eq!(verdicts.iter().filter(|(_, p)| *p).count(), 4);
    let hangings: Vec<i64> = list(&report, "ticks").iter().flat_map(|t| list(t, "events").to_vec().into_iter().map(move |e| (t.get("tick").and_then(Value::as_int).unwrap_or(-1), e))).filter(|(_, e)| text(e, "type") == "example:hang").map(|(t, _)| t).collect();
    assert!(hangings.len() >= 3, "a hanging each week once assigned: {hangings:?}");
    let results: Vec<Value> = list(&report, "ticks").iter().flat_map(|t| list(t, "narrative_results").to_vec()).collect();
    assert!(results.len() >= 4 && results.iter().all(|r| !text(r, "outcome").starts_with("refused") && text(r, "outcome") != "rejected"), "nothing is refused or rejected at the fence: {results:?}");

    // Edited in the page: any actor (the actors left empty) still covers it and runs cleanly; another operation does not.
    let state = drive(&mut studio, vec![view("Progressions"), pick("graph", "example:gallows"), set("g.exec.0.actors", "")]);
    let scope = list(&studio.project.doc, "authority_scopes")[0].clone();
    assert_eq!(scope.get("actors"), None, "empty is any actor, and is left unsaid: {scope:?}");
    assert!(finding(&state).is_none(), "{:#?}", diagnostics(&state));
    let (ok, verdicts, _) = run_cli(&dir);
    assert!(ok, "any-actor assignment runs cleanly too: {verdicts:?}");
    let state = drive(&mut studio, vec![view("Progressions"), pick("graph", "example:gallows"), set("g.exec.0.operations", "example:pardon")]);
    assert_eq!(list(&studio.project.doc, "authority_scopes")[0].get("operations"), Some(&v(r#"["example:pardon"]"#)));
    assert!(finding(&state).is_some(), "the request for example:hang is no longer covered: {:#?}", diagnostics(&state));

    // Removed in the page: reported again, and `scribe run` is back where it started.
    let state = drive(&mut studio, vec![view("Progressions"), pick("graph", "example:gallows"), click("g.exec.0.remove")]);
    assert!(list(&studio.project.doc, "authority_scopes").is_empty());
    assert!(finding(&state).is_some());
    let (ok, _, _) = run_cli(&dir);
    assert!(!ok);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The authority scope's own form (a shared symbol kind: in the world view, or in the narrative view of a project
/// without the world module) writes every field NEXUS reads from an execution-assigning scope, the progression form
/// shows it, and `scribe run` honours an assignment keyed by agent id (`agent:a`) for a request naming its world
/// entity (`person:a`).
#[test]
fn the_authority_scope_form_writes_the_assignment_and_the_progression_form_shows_it() {
    let (dir, mut studio) = project("form", &doc(r#"{"authority_scopes": [{"id": "example:gallows_hangs", "label": "The gallows hang"}]}"#));
    let catalog = scribe::forms::catalog();
    let form = list(&catalog, "kinds").iter().find(|k| text(k, "kind") == "authority_scope").cloned().expect("an authority scope form");
    let keys: Vec<String> = list(&form, "fields").iter().map(|f| text(f, "key").to_string()).collect();
    assert_eq!(keys, vec!["authority", "holder", "operations", "actors"], "every key NEXUS's declare_operations reads");
    let state = drive(
        &mut studio,
        vec![
            view("Structure"),
            pick("authority_scope", "example:gallows_hangs"),
            set("fm.authority", "execution"),
            set("fm.holder", "example:gallows"),
            set("fm.operations", "example:hang"),
            set("fm.actors", "agent:a"),
        ],
    );
    let scope = list(&studio.project.doc, "authority_scopes")[0].clone();
    assert_eq!(scope, v(r#"{"id": "example:gallows_hangs", "label": "The gallows hang", "authority": "execution", "holder": "example:gallows", "operations": ["example:hang"], "actors": ["agent:a"]}"#));
    // Named by its agent id, the actor the request names by its world entity is covered: one actor, two names.
    assert!(finding(&state).is_none(), "{:#?}", diagnostics(&state));
    drive(&mut studio, vec![view("Progressions"), pick("graph", "example:gallows"), see("example:gallows_hangs"), see("example:hang for agent:a"), see("naming person:a: carried out by this progression")]);
    // `scribe run` honours the agent-id-keyed assignment for the entity-named request too.
    let (ok, verdicts, _) = run_cli(&dir);
    assert!(ok, "agent:a assignment commits person:a request: {verdicts:?}");
    // Cleared in its form, the actors are left unsaid (any actor), not written as an empty list NEXUS refuses.
    let state = drive(&mut studio, vec![view("Structure"), pick("authority_scope", "example:gallows_hangs"), set("fm.actors", "")]);
    assert_eq!(list(&studio.project.doc, "authority_scopes")[0].get("actors"), None);
    assert!(diagnostics(&state).iter().all(|(s, ..)| s != "error"), "{:#?}", diagnostics(&state));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What NEXUS refuses at session open is an error at the scope, in NEXUS's words and code, and the export is refused
/// with it (including two holders for one actor under its two names, agent id and world entity); a request assigned to
/// another progression, or named by a role, is reported with what would cover it; and a project with no actors says
/// that nothing answers for the actor.
#[test]
fn nexus_refusals_of_an_assignment_are_errors_at_the_scope_and_every_unassigned_request_is_reported() {
    let refused = [
        (r#"{"id": "example:s", "authority": "decision", "holder": "example:gallows", "operations": ["example:hang"]}"#, "INVALID_SCHEMA", "authority"),
        (r#"{"id": "example:s", "authority": "execution", "holder": "example:gallows", "operations": []}"#, "INVALID_SCHEMA", "operations"),
        (r#"{"id": "example:s", "authority": "execution", "holder": "example:gallows", "operations": ["agent.beliefs"]}"#, "INVALID_SCHEMA", "state family"),
        (r#"{"id": "example:s", "authority": "execution", "holder": "example:gallows", "operations": ["example:hang"], "actors": []}"#, "INVALID_SCHEMA", "actors"),
        (r#"{"id": "example:s", "authority": "execution", "holder": "example:gallows", "operations": ["example:nowhere"]}"#, "UNKNOWN_REFERENCE", "example:nowhere"),
    ];
    for (i, (scope, code, words)) in refused.iter().enumerate() {
        let (dir, mut studio) = project(&format!("refused-{i}"), &doc(&format!(r#"{{"authority_scopes": [{scope}]}}"#)));
        let (_, state) = studio.handle("GET", "/api/state", "");
        let at = diagnostics(&state).into_iter().find(|(s, src, p, _)| s == "error" && src == "authority" && p == "authority_scopes/example:s");
        let (_, _, _, message) = at.unwrap_or_else(|| panic!("{scope}: no error at the scope: {:#?}", diagnostics(&state)));
        assert!(message.starts_with(code) && message.contains(words), "{scope}: {message}");
        // NEXUS would refuse the session, so the request is still reported as unassigned, and the export is refused.
        assert!(finding(&state).is_some(), "{scope}");
        let (status, _) = studio.handle("POST", "/api/export", "");
        assert_eq!(status, 400, "{scope}: the export is refused");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Two progressions cannot both hold one operation for one actor: the second is refused DUPLICATE_CONFLICT.
    let two = r#"{"authority_scopes": [
        {"id": "example:first", "authority": "execution", "holder": "example:gallows", "operations": ["example:hang"], "actors": ["person:a"]},
        {"id": "example:second", "authority": "execution", "holder": "example:elsewhere", "operations": ["example:hang"]}]}"#;
    let b = scribe::build(&doc(two));
    let errors: Vec<_> = b.diagnostics().into_iter().filter(|d| d.severity == scribe::world::Severity::Error).map(|d| (d.path, d.message)).collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, "authority_scopes/example:second");
    assert!(errors[0].1.starts_with("DUPLICATE_CONFLICT") && errors[0].1.contains("example:gallows"), "{errors:?}");

    // Same conflict across the actor's two names (world entity in the first scope, agent id in the second): NEXUS's
    // check_names_agree refuses the second at session open, so `scribe validate` refuses it at the second scope too.
    let cross_name = r#"{"authority_scopes": [
        {"id": "example:first", "authority": "execution", "holder": "example:gallows", "operations": ["example:hang"], "actors": ["person:a"]},
        {"id": "example:second", "authority": "execution", "holder": "example:elsewhere", "operations": ["example:hang"], "actors": ["agent:a"]}]}"#;
    let (dir, mut studio) = project("cross-name", &doc(cross_name));
    let (_, state) = studio.handle("GET", "/api/state", "");
    let errors: Vec<_> = diagnostics(&state).into_iter().filter(|(s, ..)| s == "error").collect();
    assert_eq!(errors.len(), 1, "two holders for one actor under its two names must fail validation: {errors:#?}");
    assert_eq!(errors[0].2, "authority_scopes/example:second");
    assert!(errors[0].3.starts_with("DUPLICATE_CONFLICT") && errors[0].3.contains("agent:a") && errors[0].3.contains("person:a"), "{errors:?}");
    let (status, _) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 400, "cross-name conflict refuses export");
    let _ = std::fs::remove_dir_all(&dir);

    // Assigned to another progression: still the actor's to decide, and reported.
    let other = r#"{"authority_scopes": [{"id": "example:s", "authority": "execution", "holder": "example:elsewhere", "operations": ["example:hang"]}]}"#;
    let b = scribe::build(&doc(other));
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let d = b.diagnostics().into_iter().find(|d| d.path == BEAT && d.message.contains(CODE)).expect("reported");
    assert!(d.message.contains("example:elsewhere"), "it says who holds it instead: {}", d.message);

    // Named by a role: whoever fills it at run time, so only an assignment for any actor covers it.
    let role_graph = r#"{"graphs": [
        {"id": "example:gallows", "label": "The gallows' week", "version": 1, "arcs": ["gallows"], "obligations": [],
         "roles": [{"id": "example:hangman", "entity_type": "example:person", "mode": "dynamic"}],
         "nodes": [{"id": "example:week_opens", "label": "The week opens", "arc_id": "gallows", "kind": "world_action", "roles": ["example:hangman"],
                    "eligibility": {"op": "lit", "value": "true"},
                    "start_effects": [],
                    "outcomes": [{"id": "hanged", "order": 1, "when": {"op": "request_result_is", "value": "completed"},
                                  "effects": [{"type": "request_world_action", "action": "example:hang", "actor": "example:hangman"}]}]}],
         "edges": []}]"#;
    for (scopes, reported) in [
        ("[]", true),
        (r#"[{"id": "example:s", "authority": "execution", "holder": "example:gallows", "operations": ["example:hang"], "actors": ["person:a"]}]"#, true),
        (r#"[{"id": "example:s", "authority": "execution", "holder": "example:gallows", "operations": ["example:hang"]}]"#, false),
    ] {
        let b = scribe::build(&doc(&format!(r#"{role_graph}, "authority_scopes": {scopes}}}"#)));
        let d = b.diagnostics().into_iter().find(|d| d.path == BEAT && d.message.contains(CODE));
        assert_eq!(d.is_some(), reported, "{scopes}: {:?}", b.diagnostics());
        if let Some(d) = d {
            assert!(d.message.contains("role example:hangman") && d.message.contains("any actor"), "{}", d.message);
        }
    }

    // A bound role supplies the actor as text and supersedes an explicit fallback.
    // An assignment for the fallback alone cannot cover whoever fills the role.
    let scopes = r#"[{"id":"example:scope","authority":"execution","holder":"example:gallows","operations":["example:hang"],"actors":["person:a"]}]"#;
    for fallback in ["", r#", "parameters": {"actor_id":"person:a"}"#] {
        let graph = role_graph.replace(r#""actor": "example:hangman""#, &format!(r#""actor":"example:hangman"{fallback}"#));
        let typed = |kind: &str| {
            let mut d = doc(&format!(r#"{graph}, "authority_scopes": {scopes}}}"#));
            let Value::Map(root) = &mut d else { unreachable!() };
            let Some(Value::List(actions)) = root.get_mut("world_actions") else { unreachable!() };
            let Value::Map(action) = &mut actions[0] else { unreachable!() };
            action.insert("parameter_types".into(), Value::map([("actor_id", kind.into())]));
            scribe::build(&d)
        };
        let b = typed("string");
        assert!(!b.diagnostics().iter().any(|d| d.path.ends_with("/parameters/actor_id")), "{:?}", b.diagnostics());
        assert!(b.diagnostics().iter().any(|d| d.path == BEAT && d.message.contains("role example:hangman")), "{:?}", b.diagnostics());
        let b = typed("integer");
        assert!(b.diagnostics().iter().any(|d| d.code == "INVALID_PARAMS" && d.path.ends_with("/parameters/actor_id")), "{:?}", b.diagnostics());
    }

    // A project without the actors module: no agency answers for anyone.
    let b = scribe::build(&doc(r#"{"modules": {"world": true, "narrative": true, "actors": false}}"#));
    let d = b.diagnostics().into_iter().find(|d| d.path == BEAT && d.message.contains(CODE)).expect("reported");
    assert!(d.message.contains("does not use the actors module"), "{}", d.message);
    // A name no actor has: the agency would answer UNKNOWN_ACTOR.
    let stranger = json::encode(&doc("{}")).replace(r#""actor_id":"person:a""#, r#""actor_id":"person:z""#);
    assert!(stranger.contains("person:z"));
    let b = scribe::build(&json::parse(&stranger).unwrap());
    let d = b.diagnostics().into_iter().find(|d| d.path == BEAT && d.message.contains(CODE)).expect("reported");
    assert!(d.message.contains("person:z") && d.message.contains("UNKNOWN_ACTOR"), "{}", d.message);
}

/// NEXUS takes a narrative request only under an action schema the world registers (NEXUS 12.3). Since edict `9470558`,
/// EDICT's descriptor registers every authored `world_action` (`example:hang`) beside its built-in commands, so an
/// authored world action draws no `UNREGISTERED_ACTION`. A request for an action the world does not register (here a
/// `host_actions` symbol `example:outside_world`, valid in the shared vocabulary so assigning execution authority over
/// it has no error, yet absent from EDICT's `describe().schemas`) is warned `UNREGISTERED_ACTION` at the beat and
/// refused `UNKNOWN_REFERENCE` at B6 before anyone is asked.
#[test]
fn a_request_for_an_action_the_world_does_not_register_is_reported_and_refused_before_anyone_is_asked() {
    // An authored world action (`example:hang`) is registered by EDICT's descriptor: no UNREGISTERED_ACTION.
    let b = scribe::build(&doc("{}"));
    assert!(b.diagnostics().iter().all(|d| !d.message.contains("UNREGISTERED_ACTION")), "{:?}", b.diagnostics());

    // A declared host action is in the shared vocabulary (`SymbolKind::Action`), not in EDICT's registered schemas.
    let extra = r#"{
        "host_actions": [{"id": "example:outside_world", "label": "Outside world"}],
        "authority_scopes": [{"id": "example:s", "authority": "execution", "holder": "example:gallows", "operations": ["example:outside_world"], "actors": ["person:a"]}]
    }"#;
    let d = json::encode(&doc(extra)).replace(r#""action":"example:hang""#, r#""action":"example:outside_world""#);
    assert!(d.contains(r#""action":"example:outside_world""#));
    let (dir, mut studio) = project("unregistered", &json::parse(&d).unwrap());
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert!(diagnostics(&state).iter().all(|(s, ..)| s != "error"), "valid action symbol: {:#?}", diagnostics(&state));
    let unregistered: Vec<_> = diagnostics(&state).into_iter().filter(|(_, _, p, m)| p == BEAT && m.contains("UNREGISTERED_ACTION")).collect();
    assert_eq!(unregistered.len(), 1, "{:#?}", diagnostics(&state));
    let (severity, source, _, message) = &unregistered[0];
    assert_eq!((severity.as_str(), source.as_str()), ("warning", "authority"));
    assert!(message.contains("example:outside_world") && message.contains("UNKNOWN_REFERENCE") && message.contains("action schemas"), "{message}");
    assert!(finding(&state).is_none(), "the assignment covers it: {:#?}", diagnostics(&state));
    // `scribe run`: every week's request is over at B6, UNKNOWN_REFERENCE, though it is assigned.
    let (ok, _, report) = run_cli(&dir);
    assert!(!ok);
    let outcomes: Vec<String> = list(&report, "ticks").iter().flat_map(|t| list(t, "narrative_results").to_vec()).map(|r| text(&r, "outcome").to_string()).collect();
    assert!(outcomes.len() >= 4 && outcomes.iter().all(|o| o == "UNKNOWN_REFERENCE"), "{outcomes:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Assigned execution authority over a leased actor partitions only its assigned operations at the world (ED-A020;
/// NEXUS 7, 9, 14; nexus `9170fdf`, edict `727abad`): while `example:gallows` commits `example:hang` for `person:a`
/// across a save/load, `agent:a` still commits its own `example:patrol` under its whole-actor agency lease; and when
/// `agent:a` tries to perform the assigned `example:hang` itself, NEXUS fences that intent `NOT_AUTHORISED` while the
/// progression still commits `example:hang`.
#[test]
fn assigned_execution_authority_partitions_a_leased_actor_so_the_actor_keeps_its_other_operations() {
    let extra = r#"{
        "authority_scopes": [{"id": "example:gallows_hangs", "authority": "execution", "holder": "example:gallows", "operations": ["example:hang"], "actors": ["person:a"]}],
        "goals": [{"id": "goal:patrol", "label": "Patrol the yard", "wants": {"person:a.patrolled": true}, "urgency": 100}],
        "actions": [{"id": "action:patrol", "label": "Patrol", "requires": {"person:a.patrolled": false}, "produces": {"person:a.patrolled": true}, "performs": {"command": "example:patrol", "params": {}}}],
        "archetypes": [{"id": "archetype:townsfolk", "label": "Townsfolk", "goals": ["goal:patrol"], "actions": ["action:patrol"]}],
        "actors": [
            {"id": "agent:a", "archetype": "archetype:townsfolk", "entity": "person:a", "knows": {"person:a.patrolled": false}},
            {"id": "agent:b", "archetype": "archetype:townsfolk", "entity": "person:b", "knows": {}}
        ],
        "perception": [{"id": "perception:patrolled", "label": "Sees patrol", "event_type": "entity.attribute_set", "subject": {"payload": "entity"}, "predicate": {"payload": "key"}, "value": {"payload": "value"}}],
        "living_runs": [
            {"id": "run:gallows", "label": "Partitioned actor keeps its other operations across save/load", "until": 5, "save_load_at": 3, "graphs": ["example:gallows"],
             "expect": [
               {"id": "hangings", "kind": "event_count", "event_type": "example:hang", "min": 3},
               {"id": "weeks_hanged", "kind": "occurrence_count", "graph": "example:gallows", "node": "example:week_opens", "outcome": "hanged", "min": 3},
               {"id": "none_refused", "kind": "occurrence_count", "graph": "example:gallows", "node": "example:week_opens", "outcome": "refused", "max": 0},
               {"id": "attr_set", "kind": "attribute", "entity": "person:a", "key": "last_act", "equals": "hanged"},
               {"id": "actor_patrolled", "kind": "attribute", "entity": "person:a", "key": "patrolled", "equals": true},
               {"id": "patrol_intent", "kind": "intent_count", "action": "action:patrol", "actor": "agent:a", "status": "committed", "min": 1}
             ]}
        ]
    }"#;
    let (dir, _) = project("partition-keeps-other", &doc(extra));
    let (ok, verdicts, report) = run_cli(&dir);
    assert!(ok, "partitioned execution authority lets progression commit example:hang and actor keep example:patrol across save/load: {verdicts:?}\n{}", json::encode(&report));
    assert_eq!(report.get("reloaded_at"), Some(&Value::Int(3)), "the run carried on from its save");
    let _ = std::fs::remove_dir_all(&dir);

    // When the actor itself tries to perform the assigned operation (`example:hang`) while the progression holds
    // execution authority over it, the actor's intent is refused NOT_AUTHORISED while the progression still commits it.
    let fenced_extra = r#"{
        "authority_scopes": [{"id": "example:gallows_hangs", "authority": "execution", "holder": "example:gallows", "operations": ["example:hang"], "actors": ["person:a"]}],
        "goals": [{"id": "goal:hang_self", "label": "Try to hang directly", "wants": {"person:a.hanged": true}, "urgency": 100}],
        "actions": [{"id": "action:hang_self", "label": "Hang directly", "requires": {"person:a.hanged": false}, "produces": {"person:a.hanged": true}, "performs": {"command": "example:hang", "params": {}}}],
        "archetypes": [{"id": "archetype:townsfolk", "label": "Townsfolk", "goals": ["goal:hang_self"], "actions": ["action:hang_self"]}],
        "actors": [
            {"id": "agent:a", "archetype": "archetype:townsfolk", "entity": "person:a", "knows": {"person:a.hanged": false}},
            {"id": "agent:b", "archetype": "archetype:townsfolk", "entity": "person:b", "knows": {}}
        ],
        "living_runs": [
            {"id": "run:gallows", "label": "Actor fenced from assigned operation while progression commits it", "until": 5, "graphs": ["example:gallows"],
             "expect": [
               {"id": "hangings", "kind": "event_count", "event_type": "example:hang", "min": 3},
               {"id": "weeks_hanged", "kind": "occurrence_count", "graph": "example:gallows", "node": "example:week_opens", "outcome": "hanged", "min": 3},
               {"id": "actor_fenced", "kind": "outcome_count", "action": "action:hang_self", "actor": "agent:a", "ok": false, "code": "NOT_AUTHORISED", "min": 1}
             ]}
        ]
    }"#;
    let (dir, _) = project("partition-fences-actor", &doc(fenced_extra));
    let (ok, verdicts, report) = run_cli(&dir);
    assert!(ok, "agency intent for assigned operation must be refused NOT_AUTHORISED while progression commits it: {verdicts:?}\n{}", json::encode(&report));
    let _ = std::fs::remove_dir_all(&dir);
}
