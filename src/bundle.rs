//! Exporting a project as one runnable bundle for a host: the world package, the actor package, the symbol file and
//! the narrative's graphs as data, and the project's promotion rules and perceive_setup flag as data beside them. A game loads the bundle
//! with the BlackAxiom extension (its format and hash are NEXUS's, §15); SCRIBE's own living runs load the export
//! folders through the host session. The bundle also carries the project's manifest and the lock of its dependencies,
//! the same two documents `scribe export` writes (`crate::imports`), so a bundle says what it was built from.

use crate::workspace::{list, uses};
use crate::Build;
use nexus::{bundle_hash, BUNDLE_FORMAT, Value};
use std::collections::BTreeMap;

/// The narrative as a readable content pack (SCRIBE §17: the declarative package is the baseline; `.cngb` is
/// the extra): what `omen::load::content_pack` reads, with no editor code. `None` when the project has no narrative
/// or it did not compile. Also returns the graph ids, in pack order.
pub fn readable_narrative(build: &Build) -> Option<(Value, Vec<String>)> {
    let pkg = build.narrative.as_ref().and_then(|n| n.package.as_ref())?;
    let defs: BTreeMap<nexus::Text, Value> = pkg
        .definitions
        .iter()
        .filter(|(_, d)| d.get("doc_kind").and_then(Value::as_str) == Some("graph") || d.get("nodes").is_some())
        .map(|(id, d)| (id.clone(), d.clone()))
        .collect();
    let graphs = defs.keys().map(|k| k.to_string()).collect();
    // The pack says what it is and which schema it is written in (SCRIBE 17, AUT-005: "portable, versioned packages";
    // BA-CAR-002 SC-R01.T5): a reader that never saw SCRIBE can tell a version 1 pack from a version 2 one.
    let version = crate::narrative::pack_schema_version(defs.values().cloned());
    Some((
        Value::map([
            ("schema_version", version.into()),
            ("pack_id", pkg.pack_id.as_str().into()),
            ("version", pkg.pack_version.as_str().into()),
            ("required_capabilities", Value::List(pkg.required_capabilities.iter().map(|c| c.as_str().into()).collect())),
            ("graphs", Value::Map(defs.into())),
        ]),
        graphs,
    ))
}

/// The name of the readable narrative package's format, as its `format` key says (`omen::load::content_pack` reads it).
pub const CONTENT_PACK_FORMAT: &str = "omen.content_pack";

/// The project's promotion rules as the bundle and a host read them: each rule as declared, without what only the
/// author reads (its label and note). Data only: a host gives a rule its meaning.
pub fn promotions(doc: &Value) -> Value {
    Value::List(list(doc, "promotions").iter().map(|p| crate::world::compile::without(p, &["label", "note"])).collect())
}

/// Whether the project's actors see the world's setup (who is where, what is offered) when a session opens on
/// the bundle: the project's flag, as data for the host.
pub fn perceive_setup(doc: &Value) -> Value {
    (doc.get("perceive_setup") == Some(&Value::Bool(true))).into()
}

/// The bundle for a project. `graphs` names the narrative graphs to start when the bundle opens; `None` starts the
/// project's `bundle.graphs` list, or every graph when it has none. Fails if the project has errors or unresolved
/// required references, as `export` does (AA-004): a bundle carries the symbol file whole or not at all.
pub fn export(build: &Build, doc: &Value, graphs: Option<Vec<String>>) -> Result<Value, String> {
    if !uses(doc, "world") {
        return Err("a bundle needs the world module".into());
    }
    if build.errors() > 0 {
        return Err(format!("{} error(s) must be fixed before a bundle", build.errors()));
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
    let actors = if uses(doc, "actors") {
        build.actors.as_ref().and_then(|a| a.package.as_ref()).ok_or("the actors have errors, so they cannot be exported")?.to_value()
    } else {
        Value::Null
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
    let manifest = crate::imports::manifest(build, doc)?;
    // What each action does when really carried out (`performs`) and which world entity each actor stands for (the
    // identity map) are in the symbol file (SCRIBE cf3e71f): the bundle carries no second copy of them.
    let mut b = Value::map([
        ("format", BUNDLE_FORMAT.into()),
        ("version", 1.into()),
        ("project", doc.get("project").and_then(|p| p.get("id")).cloned().unwrap_or(Value::Null)),
        ("symbols", build.symbols.clone()),
        ("world", world.to_value()),
        ("actors", actors),
        ("promotions", promotions(doc)),
        ("perceive_setup", perceive_setup(doc)),
        ("narrative", narrative),
        ("graphs", Value::List(start.iter().map(|g| g.as_str().into()).collect())),
        ("manifest", manifest.to_value()),
        ("lock", build.imports.lock(&manifest.pack_id)),
    ]);
    if let (Some(catalog),Value::Map(m))=(&build.catalog,&mut b) {
        m.insert("sigil".into(),catalog.export_value(&crate::catalog::pinned_symbols(&build.composed)));
    }
    let h = bundle_hash(&b);
    if let Value::Map(m) = &mut b {
        m.insert("hash".into(), h.as_str().into());
    }
    Ok(b)
}
