//! A world can start with society records: individuals, institutions, offices and their holders, facts, beliefs
//! and relationship dimensions, written as initial records (and the commands that are not records) checked
//! against the real runtime.

use nexus::{json, Observer, Value};
use scribe::workspace::template;
use scribe::world::{compile, Severity};

fn with_society(profile: &str, society: &str) -> Value {
    let mut doc = template("blank").unwrap();
    if let Value::Map(m) = &mut doc {
        if let Some(Value::Map(p)) = m.get_mut("project") {
            p.insert("profile".into(), profile.into());
        }
        m.insert("society".into(), json::parse(society).unwrap());
    }
    doc
}

const COURT: &str = r#"[
  {"id": "person:reeve", "command": "core:create_individual", "params": {"id": "individual:reeve", "display_name": "The reeve"}},
  {"id": "person:clerk", "command": "core:create_individual", "params": {"id": "individual:clerk", "display_name": "A clerk"}},
  {"id": "setup:court", "command": "core:create_institution", "params": {"id": "institution:court", "name": "The court"}},
  {"id": "setup:reeve_office", "command": "core:create_office", "params": {"id": "office:reeve", "institution": "institution:court", "title": "Reeve"}},
  {"id": "setup:reeve_joins", "command": "core:add_member", "params": {"institution": "institution:court", "individual": "individual:reeve"}},
  {"id": "setup:appoint_reeve", "command": "core:appoint", "params": {"office": "office:reeve", "individual": "individual:reeve"}},
  {"id": "setup:trust", "command": "core:define_dimension", "params": {"name": "trust", "initial": 0}},
  {"id": "setup:trust_clerk", "command": "core:set_dimension", "params": {"from": "individual:reeve", "to": "individual:clerk", "dimension": "trust", "value": 40}},
  {"id": "setup:secret", "command": "core:assert_fact", "params": {"id": "fact:key", "subject": "key:1", "predicate": "hidden_in", "value": "place:cellar"}},
  {"id": "setup:reeve_mark", "command": "core:set_attr", "params": {"entity": "individual:reeve", "key": "sworn", "value": true}},
  {"id": "setup:clerk_knows", "command": "core:set_belief", "params": {"holder": "individual:clerk", "fact": "fact:key", "confidence": 700}}
]"#;

#[test]
fn a_world_starts_with_its_society() {
    let c = compile(&with_society("persistent_society", COURT));
    assert!(c.diagnostics.iter().all(|d| d.severity != Severity::Error), "{:?}", c.diagnostics);
    let w = c.package.expect("compiles").instantiate(false).unwrap();
    let st = w.state();
    assert_eq!(st.rec("offices", "office:reeve").and_then(|o| o.get("holder")).cloned(), Some("individual:reeve".into()));
    assert!(st.rec("beliefs", "belief:individual:clerk:fact:key").is_some());
    assert_eq!(st.entities["individual:reeve"].attrs.get("sworn"), Some(&Value::Bool(true)), "core commands work too");
    let page = w.query(&Value::map([("kind", "records".into()), ("collection", "individuals".into())]), &Observer::unrestricted("t")).unwrap();
    assert_eq!(page.items.len(), 2);
}

#[test]
fn society_mistakes_are_reported_on_the_entry() {
    let c = compile(&with_society("persistent_society", r#"[
      {"id": "setup:nameless", "command": "core:create_individual", "params": {"id": "individual:x"}},
      {"id": "setup:not_society", "command": "core:nonsense", "params": {}}
    ]"#));
    let at = |c: &scribe::world::Compiled, p: &str| c.diagnostics.iter().any(|d| d.path == p && d.severity == Severity::Error);
    assert!(at(&c, "society/setup:nameless"), "a missing required field: {:?}", c.diagnostics);
    assert!(at(&c, "society/setup:not_society"), "not a command");
    assert!(c.package.is_none());
    // A well-formed entry the world refuses is reported on that entry.
    let c = compile(&with_society("persistent_society", r#"[
      {"id": "setup:ghost", "command": "core:appoint", "params": {"office": "office:none", "individual": "individual:none"}}
    ]"#));
    assert!(at(&c, "society/setup:ghost"), "the world refuses an appointment to nothing: {:?}", c.diagnostics);
    assert!(c.package.is_none());
}
