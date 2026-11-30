//! The shared symbols of a project and where each one is used.
//!
//! Entity types, resources, event types and relationship kinds are defined once in the project and referred
//! to from every view. This index lists each definition with every place that refers to it, in the world and
//! in the narrative, and lists references that have no definition yet.

use crate::workspace::{list, text};
use nexus::Value;

pub const KINDS: [(&str, &str); 4] = [("entity_types", "entity_type"), ("resources", "resource"), ("event_types", "event_type"), ("relationship_kinds", "relationship_kind")];

/// One reference to a symbol: what kind of thing is referred to, its identifier, and the definition using it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub kind: &'static str,
    pub id: String,
    pub path: String,
    /// `world`, `narrative` or `actors`.
    pub view: &'static str,
}

fn push(out: &mut Vec<Use>, kind: &'static str, id: &str, path: &str, view: &'static str) {
    if !id.is_empty() && !out.iter().any(|u| u.kind == kind && u.id == id && u.path == path) {
        out.push(Use { kind, id: id.into(), path: path.into(), view });
    }
}

/// Collects `"resource": "<id>"` and `"event_type": "<id>"` references anywhere inside a definition.
fn walk(v: &Value, path: &str, view: &'static str, out: &mut Vec<Use>) {
    match v {
        Value::Map(m) => {
            for (k, x) in m {
                match (k.as_str(), x.as_str()) {
                    ("resource", Some(id)) => push(out, "resource", id, path, view),
                    ("event_type", Some(id)) => push(out, "event_type", id, path, view),
                    _ => walk(x, path, view, out),
                }
            }
        }
        Value::List(l) => l.iter().for_each(|x| walk(x, path, view, out)),
        _ => {}
    }
}

pub fn world_uses(doc: &Value) -> Vec<Use> {
    let mut out = Vec::new();
    for k in list(doc, "relationship_kinds") {
        let path = format!("relationship_kinds/{}", text(k, "id"));
        push(&mut out, "entity_type", text(k, "from"), &path, "world");
        push(&mut out, "entity_type", text(k, "to"), &path, "world");
    }
    for e in list(doc, "entities") {
        let path = format!("entities/{}", text(e, "id"));
        push(&mut out, "entity_type", text(e, "type"), &path, "world");
        for res in e.get("balances").and_then(Value::as_map).into_iter().flatten().map(|(k, _)| k) {
            push(&mut out, "resource", res, &path, "world");
        }
    }
    for r in list(doc, "relationships") {
        push(&mut out, "relationship_kind", text(r, "kind"), &format!("relationships/{}", text(r, "id")), "world");
    }
    for r in list(doc, "rules") {
        let path = format!("rules/{}", text(r, "id"));
        if let Some(t) = r.get("trigger").and_then(Value::as_str) {
            push(&mut out, "event_type", t, &path, "world");
        }
        walk(r, &path, "world", &mut out);
    }
    for c in list(doc, "checks") {
        walk(c, &format!("checks/{}", text(c, "id")), "world", &mut out);
    }
    for s in list(doc, "scenarios") {
        for step in list(s, "steps") {
            walk(step, &format!("scenarios/{}/steps/{}", text(s, "id"), text(step, "id")), "world", &mut out);
        }
    }
    out
}

pub fn narrative_uses(doc: &Value) -> Vec<Use> {
    let mut out = Vec::new();
    for g in list(doc, "graphs") {
        let gid = text(g, "id");
        for r in list(g, "roles") {
            let path = format!("graphs/{gid}/roles/{}", text(r, "id"));
            push(&mut out, "entity_type", text(r, "entity_type"), &path, "narrative");
            if text(r, "mode") == "fixed" {
                push(&mut out, "entity", text(r, "entity"), &path, "narrative");
            }
        }
        for n in list(g, "nodes") {
            walk(n, &format!("graphs/{gid}/nodes/{}", text(n, "id")), "narrative", &mut out);
        }
        for c in list(g, "constraints") {
            walk(c, &format!("graphs/{gid}/constraints/{}", text(c, "id")), "narrative", &mut out);
        }
        if let Some(c) = g.get("completion_condition") {
            walk(c, &format!("graphs/{gid}"), "narrative", &mut out);
        }
    }
    for t in list(doc, "trials") {
        let path = format!("trials/{}", text(t, "id"));
        for e in list(t, "events") {
            push(&mut out, "event_type", text(e, "event_type"), &path, "narrative");
        }
        for p in list(t, "participants") {
            push(&mut out, "entity_type", text(p, "type"), &path, "narrative");
        }
    }
    out
}

pub fn actor_uses(doc: &Value) -> Vec<Use> {
    let mut out = Vec::new();
    for a in list(doc, "archetypes") {
        push(&mut out, "entity_type", text(a, "entity_type"), &format!("archetypes/{}", text(a, "id")), "actors");
    }
    for a in list(doc, "actors") {
        push(&mut out, "entity", text(a, "entity"), &format!("actors/{}", text(a, "id")), "actors");
    }
    for a in list(doc, "actions") {
        if let Some(p) = a.get("performs") {
            walk(p, &format!("actions/{}", text(a, "id")), "actors", &mut out);
        }
    }
    out
}

fn use_value(u: &Use) -> Value {
    Value::map([("view", u.view.into()), ("path", u.path.as_str().into())])
}

/// Every shared definition with its uses in each view, and every reference that has no definition.
pub fn index(doc: &Value) -> Value {
    let mut uses = world_uses(doc);
    uses.extend(narrative_uses(doc));
    uses.extend(actor_uses(doc));
    let mut defined = Vec::new();
    for (section, kind) in KINDS {
        for def in list(doc, section) {
            let id = text(def, "id");
            defined.push(Value::map([
                ("id", id.into()),
                ("kind", kind.into()),
                ("label", text(def, "label").into()),
                ("used_by", Value::List(uses.iter().filter(|u| u.kind == kind && u.id == id).map(use_value).collect())),
            ]));
        }
    }
    let known = |u: &Use| match u.kind {
        "event_type" => edict::schema::event(&u.id).is_some() || list(doc, "event_types").iter().any(|d| text(d, "id") == u.id),
        "entity_type" => crate::narrative::BUILTIN_ENTITY_TYPES.contains(&u.id.as_str()) || list(doc, "entity_types").iter().any(|d| text(d, "id") == u.id),
        kind => KINDS.iter().any(|(section, k)| *k == kind && list(doc, section).iter().any(|d| text(d, "id") == u.id)),
    };
    let undeclared = uses
        .iter()
        .filter(|u| u.kind != "entity" && !known(u))
        .map(|u| Value::map([("id", u.id.as_str().into()), ("kind", u.kind.into()), ("view", u.view.into()), ("path", u.path.as_str().into())]))
        .collect();
    Value::map([("defined", Value::List(defined)), ("undeclared", Value::List(undeclared))])
}
