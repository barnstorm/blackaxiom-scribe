//! Repeat limits per binding (OMEN spec 12.1) are authored in the project's node definitions and reach the pack
//! as written: the compiler strips labels and notes from a definition and nothing inside it, so `repeat.scope`
//! and `repeat.key_roles` pass to OMEN's loader, which counts the limit per bound entity; a key role the node does
//! not have is refused at the node's place. (The studio page has no node inspector yet for any node field; the
//! project file is the form, and `scribe validate` reports it where it is used.)

use nexus::{json, Value};
use omen::schema::RepeatScope;
use scribe::narrative::compile;
use std::collections::BTreeMap;

fn alife() -> Value {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/alife/project.json")).unwrap();
    json::parse(&text).unwrap()
}

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or_else(|| panic!("no key {key}"))
}

fn str_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_list).map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// The document with `repeat` added to one node of one graph. Maps are rebuilt entry by entry (`Value` has no
/// mutators): every other key of the graph, the node and the document is kept as it was.
fn with_repeat(doc: &Value, graph: &str, node: &str, repeat: Value) -> Value {
    let graphs = get(doc, "graphs").as_list().unwrap().iter().map(|g| {
        if g.get("id").and_then(Value::as_str) != Some(graph) {
            return g.clone();
        }
        let nodes = get(g, "nodes").as_list().unwrap().iter().map(|n| {
            if n.get("id").and_then(Value::as_str) != Some(node) {
                return n.clone();
            }
            let mut m: BTreeMap<nexus::Text, Value> = n.as_map().unwrap().clone();
            m.insert("repeat".into(), repeat.clone());
            Value::Map(m.into())
        }).collect();
        let mut m: BTreeMap<nexus::Text, Value> = g.as_map().unwrap().clone();
        m.insert("nodes".into(), Value::List(nodes));
        Value::Map(m.into())
    }).collect();
    let mut m: BTreeMap<nexus::Text, Value> = doc.as_map().unwrap().clone();
    m.insert("graphs".into(), Value::List(graphs));
    Value::Map(m.into())
}

fn hear_repeat_scope(doc: &Value) -> RepeatScope {
    let c = compile(doc);
    let pkg = c.package.as_ref().unwrap_or_else(|| panic!("{:?}", c.diagnostics));
    let pack = pkg.lower_to_omen().unwrap_or_else(|e| panic!("{e:?}"));
    pack.graphs["example:hearing"].nodes["example:hear"].repeat.scope.clone()
}

#[test]
fn a_repeat_scoped_to_a_binding_is_authored_in_the_node_and_reaches_the_pack() {
    let doc = alife();
    let roles = {
        let g = get(&doc, "graphs").as_list().unwrap().iter().find(|g| g.get("id").and_then(Value::as_str) == Some("example:hearing")).unwrap();
        let n = get(g, "nodes").as_list().unwrap().iter().find(|n| n.get("id").and_then(Value::as_str) == Some("example:hear")).unwrap();
        str_list(n, "roles")
    };
    assert!(!roles.is_empty(), "the node has a role to count by");
    // Once per witness: the limit counts for each entity bound to the role.
    let doc = with_repeat(&doc, "example:hearing", "example:hear", Value::map([
        ("scope", "binding".into()),
        ("key_roles", Value::List(roles.iter().map(|r| r.as_str().into()).collect())),
        ("max_count", 1.into()),
        ("cooldown_ticks", 0.into()),
        ("count_on_select", true.into()),
    ]));
    assert_eq!(hear_repeat_scope(&doc), RepeatScope::Binding { roles }, "the scope and its key roles reach the pack as written");
}

#[test]
fn without_a_scope_the_limit_stays_per_instance() {
    assert_eq!(hear_repeat_scope(&alife()), RepeatScope::Instance);
}

#[test]
fn a_key_role_the_node_does_not_have_is_reported_at_the_node() {
    let doc = with_repeat(&alife(), "example:hearing", "example:hear", Value::map([("scope", "binding".into()), ("key_roles", Value::List(vec!["example:nobody".into()]))]));
    let c = compile(&doc);
    assert!(c.package.is_none(), "refused");
    let at_node = c.diagnostics.iter().find(|d| d.path == "graphs/example:hearing/nodes/example:hear").unwrap_or_else(|| panic!("{:?}", c.diagnostics));
    assert!(at_node.message.contains("example:nobody") || at_node.message.contains("key_roles"), "{}", at_node.message);
}

#[test]
fn debug_pack() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/alife/project.json")).unwrap();
    let doc = json::parse(&text).unwrap();
    let c = scribe::narrative::compile(&doc);
    let pkg = c.package.as_ref().unwrap_or_else(|| panic!("{:?}", c.diagnostics));
    let ids: Vec<&nexus::Text> = pkg.definitions.keys().collect();
    eprintln!("definition ids: {:?}", ids);
    for (id, d) in &pkg.definitions { eprintln!("{}: keys {:?}", id, d.as_map().map(|m| m.keys().take(8).collect::<Vec<_>>())); }
    match pkg.lower_to_omen() { Ok(p) => eprintln!("graphs: {:?}", p.graphs.keys().collect::<Vec<_>>()), Err(e) => eprintln!("lower err: {:?}", e) }
}

