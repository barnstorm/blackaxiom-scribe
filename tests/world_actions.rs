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

#[test]
fn scenario_steps_distinguish_authored_actions_from_builtins_and_typos() {
    let mut doc = with_actions(r#"[{"id":"example:bid","command":"core:emit","inputs":["amount"],"parameter_types":{"amount":"integer"}}]"#);
    if let Value::Map(m) = &mut doc {
        m.insert("scenarios".into(), json::parse(r#"[{"id":"auction","until":3,"steps":[
            {"id":"valid","tick":2,"command":"example:bid","params":{"amount":4}},
            {"id":"missing","tick":2,"command":"example:bid"},
            {"id":"wrong","tick":2,"command":"example:bid","params":{"amount":false}},
            {"id":"typo","tick":2,"command":"example:biid"},
            {"id":"builtin","tick":3,"command":"core:set_attr","params":{}}
        ]}]"#).unwrap());
    }
    let c = compile(&doc);
    let refused = |id: &str, reason: &str| c.diagnostics.iter().any(|d|
        d.path.ends_with(id) && d.code == "ENGINE_REFUSED" && d.message.contains(reason));
    assert!(!refused("/valid", ""), "{:?}", c.diagnostics);
    assert!(refused("/missing", "is required"), "{:?}", c.diagnostics);
    assert!(refused("/wrong", "declared type"));
    assert!(refused("/typo", "unknown command"));
    assert!(refused("/builtin", ""));
}
