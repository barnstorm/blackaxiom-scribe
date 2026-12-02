//! Exporting a project as one runnable bundle for a host (`link::living`): the world package, the actor package and
//! bindings, and the narrative's graphs as data. A game loads the bundle with the BlackAxiom extension; SCRIBE's own
//! living runs load it the same way, so a proof run tests exactly what the game runs.

use crate::workspace::{list, uses};
use crate::Build;
use link::living::{bundle_hash, BUNDLE_FORMAT};
use nexus::Value;
use std::collections::BTreeMap;

/// The narrative as a readable content pack (SCRIBE §17: the declarative package is the baseline; `.cngb` is
/// the extra): what `omen::load::content_pack` reads, with no editor code. `None` when the project has no narrative
/// or it did not compile. Also returns the graph ids, in pack order.
pub fn readable_narrative(build: &Build) -> Option<(Value, Vec<String>)> {
    let pkg = build.narrative.as_ref().and_then(|n| n.package.as_ref())?;
    let defs: BTreeMap<String, Value> = pkg
        .definitions
        .iter()
        .filter(|(_, d)| d.get("doc_kind").and_then(Value::as_str) == Some("graph") || d.get("nodes").is_some())
        .map(|(id, d)| (id.clone(), d.clone()))
        .collect();
    let graphs = defs.keys().cloned().collect();
    Some((
        Value::map([
            ("pack_id", pkg.pack_id.as_str().into()),
            ("version", pkg.pack_version.as_str().into()),
            ("required_capabilities", Value::List(pkg.required_capabilities.iter().map(|c| c.as_str().into()).collect())),
            ("graphs", Value::Map(defs)),
        ]),
        graphs,
    ))
}

/// The bundle for a project. `graphs` names the narrative graphs to start when the bundle opens; `None` starts the
/// project's `bundle.graphs` list, or every graph when it has none.
pub fn export(build: &Build, doc: &Value, graphs: Option<Vec<String>>) -> Result<Value, String> {
    if !uses(doc, "world") {
        return Err("a bundle needs the world module".into());
    }
    if !build.unresolved.is_empty() {
        let first = &build.unresolved[0];
        return Err(format!(
            "{} unresolved reference(s) must be declared before bundle (first: {} `{}` at {})",
            build.unresolved.len(),
            first.kind.as_str(),
            first.id,
            first.at
        ));
    }
    let world = build.world.as_ref().and_then(|w| w.package.as_ref()).ok_or("the world has errors, so it cannot be exported")?;
    let (actors, bindings) = if uses(doc, "actors") {
        let pkg = build.actors.as_ref().and_then(|a| a.package.as_ref()).ok_or("the actors have errors, so they cannot be exported")?;
        (pkg.to_value(), crate::actors::bindings(doc))
    } else {
        (Value::Null, Value::Null)
    };
    let mut narrative = Value::Null;
    let mut all_graphs = Vec::new();
    if let Some((pack, graphs)) = readable_narrative(build) {
        all_graphs = graphs;
        narrative = pack;
    }
    let start: Vec<String> = match graphs {
        Some(g) => g,
        None => match doc.get("bundle").map(|b| list(b, "graphs")) {
            Some(l) if !l.is_empty() => l.iter().filter_map(|g| g.as_str().map(str::to_string)).collect(),
            _ => all_graphs.clone(),
        },
    };
    if let Some(g) = start.iter().find(|g| !all_graphs.contains(g)) {
        return Err(format!("graph {g} is not in the narrative"));
    }
    let mut b = Value::map([
        ("format", BUNDLE_FORMAT.into()),
        ("version", 1.into()),
        ("project", doc.get("project").and_then(|p| p.get("id")).cloned().unwrap_or(Value::Null)),
        ("symbols", build.symbols.clone()),
        ("world", world.to_value()),
        ("actors", actors),
        ("bindings", bindings),
        ("narrative", narrative),
        ("graphs", Value::List(start.iter().map(|g| g.as_str().into()).collect())),
    ]);
    let h = bundle_hash(&b);
    if let Value::Map(m) = &mut b {
        m.insert("hash".into(), h.as_str().into());
    }
    Ok(b)
}
