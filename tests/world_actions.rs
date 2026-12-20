//! World actions in a SCRIBE project: what an actor's intent may name, compiled into the world package and checked
//! like rules (EDICT spec 14.2, 15.2).

use nexus::{json, Value};
use scribe::workspace::template;
use scribe::world::{compile, Severity};

fn with_actions(actions: &str) -> Value {
    let mut doc = template("blank").unwrap();
    if let Value::Map(m) = &mut doc {
        m.insert("world_actions".into(), json::parse(actions).unwrap());
    }
    doc
}

#[test]
fn a_world_action_reaches_the_package_with_its_precondition_and_effects() {
    let doc = with_actions(
        r#"[{"id":"example:seize","label":"Seize a store","command":"core:emit","inputs":["target"],
            "precondition":{"op":"eq","args":[{"attr":{"entity":{"event_field":"target"},"key":"guarded"}},{"lit":false}]},
            "effects":[{"type":"core:set_attr","args":{"entity":{"event_field":"target"},"key":"guarded","value":{"lit":true}}}]}]"#,
    );
    let c = compile(&doc);
    assert!(c.diagnostics.iter().all(|d| d.severity != Severity::Error), "{:?}", c.diagnostics);
    let pkg = c.package.expect("compiles");
    let act = pkg.content.actions.iter().find(|a| a.id == "example:seize").expect("the action is packaged");
    assert_eq!(act.effects.len(), 1);
    assert!(act.precondition.is_some());
    assert!(act.raw.get("label").is_none(), "studio-only fields stay out of the package");
}

#[test]
fn mistakes_are_reported_on_the_action() {
    let doc = with_actions(
        r#"[{"id":"example:bad","command":"core:nonsense"},
            {"id":"example:loose","command":"core:emit","inputs":["target"],
             "precondition":{"op":"eq","args":[{"event_field":"targte"},{"lit":"x"}]}},
            {"id":"example:open","command":"core:emit","inputs":[]}]"#,
    );
    let c = compile(&doc);
    let at = |path: &str, sev: Severity| c.diagnostics.iter().any(|d| d.path.starts_with(path) && d.severity == sev);
    assert!(at("world_actions/example:bad", Severity::Error), "an unknown command: {:?}", c.diagnostics);
    assert!(
        c.diagnostics.iter().any(|d| d.path.starts_with("world_actions/example:loose/precondition") && d.message.contains("targte")),
        "a misspelt input: {:?}",
        c.diagnostics
    );
    assert!(at("world_actions/example:open/precondition", Severity::Warning), "an action the world never refuses");
}

/// One action with a typed input, and whatever asks for it.
fn asking(section: &str, entries: &str) -> Value {
    let mut doc = with_actions(
        r#"[{"id":"example:book","label":"Book seats","command":"core:emit","inputs":["count","note"],"parameter_types":{"count":"integer"},
            "precondition":{"op":"gt","args":[{"event_field":"count"},0]}}]"#,
    );
    if let Value::Map(m) = &mut doc {
        m.insert("modules".into(), json::parse(r#"{"world":true,"actors":true,"narrative":false}"#).unwrap());
        m.insert(section.into(), json::parse(entries).unwrap());
    }
    doc
}

fn step(command: &str, params: &str, expect: &str) -> Value {
    asking("scenarios", &format!(r#"[{{"id":"example:test","until":2,"steps":[{{"id":"ask","tick":2,"command":"{command}","params":{params}{expect}}}]}}]"#))
}

/// The findings about what is asked of the world: where, how bad, and what to write instead.
fn asked(doc: &Value) -> Vec<(String, Severity, String)> {
    let c = compile(doc);
    let found: Vec<_> = c.diagnostics.iter().filter(|d| ["scenarios/", "living_runs/", "actions/"].iter().any(|s| d.path.starts_with(s))).map(|d| (d.path.clone(), d.severity, d.repair.clone().unwrap_or_default())).collect();
    assert_eq!(c.package.is_none(), c.diagnostics.iter().any(|d| d.severity == Severity::Error), "an error, and only an error, stops the export: {:?}", c.diagnostics);
    found
}

#[test]
fn a_declared_action_is_asked_for_by_its_own_signature_and_its_precondition_is_left_to_the_run() {
    // With count 0 the world refuses it. That is a result to test, not a mistake in the project.
    for count in [1, 0] {
        let doc = step("example:book", &format!(r#"{{"count":{count},"note":"aisle"}}"#), "");
        assert_eq!(asked(&doc), vec![]);
        let c = compile(&doc);
        let report = scribe::world::run::run(c.package.as_ref().unwrap(), &doc, &doc.get("scenarios").unwrap().as_list().unwrap()[0]).unwrap();
        let ran = json::encode(&report);
        assert_eq!(ran.contains("PRECONDITION_FAILED"), count == 0, "{ran}");
        assert_eq!(ran.contains(r#""status":"completed""#), count == 1, "{ran}");
    }
}

#[test]
fn a_malformed_request_is_an_error_at_the_field_that_is_wrong() {
    let at = "scenarios/example:test/steps/ask";
    for (command, params, field, repair) in [
        ("example:boook", r#"{"count":1,"note":"aisle"}"#, "command", r#"write "example:book""#),
        ("example:book", r#"{"count":"1","note":"aisle"}"#, "params/count", ""),
        ("example:book", r#"{"note":"aisle"}"#, "params/count", ""),
        ("example:book", "[]", "params", ""),
        ("core:set_attr", r#"{"entity":"a:b","value":1}"#, "params/key", ""),
        ("core:set_atr", r#"{"entity":"a:b","key":"k","value":1}"#, "command", r#"write "core:set_attr""#),
    ] {
        let found = asked(&step(command, params, ""));
        assert_eq!(found.len(), 1, "{command} {params}: {found:?}");
        assert_eq!((found[0].0.as_str(), found[0].1), (format!("{at}/{field}").as_str(), Severity::Error), "{command} {params}");
        assert!(found[0].2.starts_with(repair), "{found:?}");
    }
}

#[test]
fn a_parameter_the_world_would_accept_and_ignore_is_a_warning() {
    // `note` has no type: the world does not refuse its absence, and takes a field it does not know into the event.
    let found = |params: &str| asked(&step("example:book", params, ""));
    let at = |f: &str, repair: &str| (format!("scenarios/example:test/steps/ask/params/{f}"), Severity::Warning, repair.to_string());
    assert_eq!(found(r#"{"count":1}"#), vec![at("note", "")]);
    assert_eq!(found(r#"{"count":1,"note":"aisle","seat":4}"#), vec![at("seat", "")]);
    assert_eq!(found(r#"{"count":1,"noet":"aisle"}"#), vec![at("noet", r#"write "note""#)], "one mistake, one finding");
}

#[test]
fn a_step_that_means_to_be_malformed_says_so_by_its_code() {
    let wrong = r#"{"count":"1","note":"aisle"}"#;
    // Named: the run proves the refusal, and nothing is left to report.
    let doc = step("example:book", wrong, r#","expect":"failed","expect_code":"INVALID_SCHEMA""#);
    assert_eq!(asked(&doc), vec![]);
    let c = compile(&doc);
    let report = scribe::world::run::run(c.package.as_ref().unwrap(), &doc, &doc.get("scenarios").unwrap().as_list().unwrap()[0]).unwrap();
    assert!(json::encode(&report).contains(r#""expect_met":true"#), "{}", json::encode(&report));
    // Any refusal would do: a misspelling would pass for the refusal the step is about.
    let found = asked(&step("example:boook", r#"{"count":0,"note":"aisle"}"#, r#","expect":"rejected""#));
    assert!(matches!(&found[..], [(_, Severity::Warning, repair)] if repair.contains("INVALID_SCHEMA")), "{found:?}");
    // Another code: the step can never meet it.
    let found = asked(&step("example:book", wrong, r#","expect":"failed","expect_code":"PRECONDITION_FAILED""#));
    assert!(matches!(&found[..], [(_, Severity::Error, _)]), "{found:?}");
}

#[test]
fn living_runs_and_the_actions_actors_perform_are_held_to_the_same_signature() {
    let run = |command: &str, params: &str| asked(&asking("living_runs", &format!(r#"[{{"id":"run:a","until":3,"steps":[{{"tick":2,"command":"{command}","params":{params}}}]}}]"#)));
    assert_eq!(run("example:book", r#"{"count":0,"note":"aisle"}"#), vec![]);
    assert!(matches!(&run("example:boook", "{}")[..], [(p, Severity::Error, _)] if p == "living_runs/run:a/steps/#0/command"));
    assert!(matches!(&run("example:book", r#"{"count":true,"note":"aisle"}"#)[..], [(p, Severity::Error, _)] if p == "living_runs/run:a/steps/#0/params/count"));

    let host = asked(&asking("living_runs", r#"[{"id":"run:a","until":3,"host":{"actions":{"action:sit":{"commands":[{"command":"example:book","params":{"cuont":"{n}","note":"$actor"}}]}}}}]"#));
    assert!(host.iter().any(|(p, s, r)| p == "living_runs/run:a/host/actions/action:sit/commands/#0/params/cuont" && *s == Severity::Error && r == r#"write "count""#), "{host:?}");

    let performs = |params: &str| asked(&asking("actions", &format!(r#"[{{"id":"action:book","label":"Book","performs":{{"command":"example:book","params":{params}}}}}]"#)));
    let at = |f: &str, found: &[(String, Severity, String)]| found.iter().any(|(p, s, _)| *p == format!("actions/action:book/performs/params/{f}") && *s == Severity::Error);
    assert_eq!(performs(r#"{"count":"{n}","note":"$actor"}"#), vec![], "a value filled in when the actor acts");
    assert!(at("cuont", &performs(r#"{"cuont":"{n}","note":"$actor"}"#)));
    assert!(at("count", &performs(r#"{"count":"two","note":"$actor"}"#)));
    let bare = asked(&asking("actions", r#"[{"id":"action:book","label":"Book","performs":{"command":"example:book"}}]"#));
    assert!(at("count", &bare), "with no mapping the world gets no parameters: {bare:?}");
}

#[test]
fn an_action_that_did_not_compile_is_reported_where_it_is_defined_and_not_again_where_it_is_used() {
    let mut doc = step("example:book", r#"{"count":1,"note":"aisle"}"#, "");
    if let Value::Map(m) = &mut doc {
        m.insert("world_actions".into(), json::parse(r#"[{"id":"example:book","command":"core:emit","inputs":["count"],"effects":[{"type":"core:not_a_real_effect","args":{}}]}]"#).unwrap());
    }
    let c = compile(&doc);
    let errors: Vec<_> = c.diagnostics.iter().filter(|d| d.severity == Severity::Error).map(|d| d.path.as_str()).collect();
    assert_eq!(errors, ["world_actions/example:book"]);
    assert!(c.package.is_none());
}

#[test]
fn only_a_whole_parameter_can_supply_a_non_text_value() {
    for value in ["$actor", "$account", "$missing", "{actor}", "number:{n}", "{a}{b}", "left{"] {
        let doc = asking("actions", &format!(r#"[{{"id":"action:book","performs":{{"command":"example:book","params":{{"count":"{value}","note":"aisle"}}}}}}]"#));
        let findings = asked(&doc);
        assert!(findings.iter().any(|(p, s, _)| p == "actions/action:book/performs/params/count" && *s == Severity::Error), "{value}: {findings:?}");
    }
}
