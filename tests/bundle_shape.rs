//! The bundle is data a GDScript function could read (AGENTS.md rule 1): the packages, the symbol file, the narrative
//! and the graphs, and the project's promotion rules as plain data at the top level. It carries no host's bindings: what
//! each action does when carried out (`performs`) and the identity map are in the symbol file. Its format and hash are
//! NEXUS's. It also carries the project's NEXUS manifest and the lock of its dependencies (NEXUS 15), the same two
//! documents `scribe export` writes: an empty lock for a project that imports nothing.

use nexus::{bundle_hash, json, BUNDLE_FORMAT, Value};
use scribe::workspace::{list, text, Project};
use std::path::Path;

fn sorted(mut keys: Vec<String>) -> Vec<String> {
    keys.sort();
    keys
}

fn keys(v: &Value) -> Vec<String> {
    sorted(v.as_map().expect("a map").keys().map(|k| k.to_string()).collect())
}

#[test]
fn the_bundle_has_the_reading_shape_and_no_bindings() {
    let p = Project::load(Path::new("examples/alife")).expect("load alife");
    let b = scribe::build(&p.doc);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let bundle = scribe::bundle::export(&b, &p.doc, None).expect("bundle succeeds");
    assert_eq!(keys(&bundle), sorted(["format", "version", "project", "symbols", "world", "actors", "promotions", "perceive_setup", "narrative", "graphs", "manifest", "lock", "hash"].iter().map(|s| s.to_string()).collect()));
    // The manifest is NEXUS's (pack id, version, the hash of every definition, a section per engine) and the lock of
    // a project that imports nothing pins nothing.
    let manifest = nexus::ContentManifest::from_value(bundle.get("manifest").unwrap()).expect("a NEXUS content manifest");
    assert_eq!(manifest.pack_id, text(p.doc.get("project").unwrap(), "id"));
    assert_eq!(manifest.definitions.get("alife.symbols.json"), Some(&json::hash(&b.symbols)), "{:?}", manifest.definitions);
    assert_eq!(bundle.get("lock").map(|l| list(l, "packages").len()), Some(0));
    assert_eq!(bundle.get("perceive_setup"), Some(&Value::Bool(true)), "the project's flag, as data: its actors see the world's setup");
    assert_eq!(bundle.get("format").and_then(Value::as_str), Some(BUNDLE_FORMAT));
    assert!(bundle.get("bindings").is_none(), "performs and the identity map live in the symbol file: no second copy");
    assert_eq!(bundle.get("symbols"), Some(&b.symbols));
    assert_eq!(bundle.get("actors"), Some(&b.actors.as_ref().unwrap().package.as_ref().unwrap().to_value()));
    // The promotion rules are plain data at the top level, as declared minus the author's label and note.
    let promotions = bundle.get("promotions").and_then(Value::as_list).expect("promotions is a list");
    assert_eq!(promotions.len(), 1);
    assert_eq!(text(&promotions[0], "id"), "promotion:witness");
    assert!(promotions[0].get("label").is_none() && promotions[0].get("note").is_none(), "{:?}", promotions[0]);
    assert_eq!(promotions[0].get("beliefs"), list(&p.doc, "promotions")[0].get("beliefs"));
    // A project that declares none carries an empty list, so a reader never meets a missing key.
    let blank = scribe::workspace::template("stock").unwrap();
    let b = scribe::build(&blank);
    let bundle = scribe::bundle::export(&b, &blank, None).expect("stock bundles");
    assert_eq!(bundle.get("promotions"), Some(&Value::List(vec![])));
    assert_eq!(bundle.get("perceive_setup"), Some(&Value::Bool(false)));
}

#[test]
fn the_bundle_hashes_by_nexus_over_every_field_but_its_hash() {
    let p = Project::load(Path::new("examples/alife")).expect("load alife");
    let b = scribe::build(&p.doc);
    let bundle = scribe::bundle::export(&b, &p.doc, None).expect("bundle succeeds");
    let h = |v: &Value| bundle_hash(v);
    let stated = bundle.get("hash").and_then(Value::as_str).unwrap().to_string();
    assert_eq!(h(&bundle), stated, "the hash field is not part of what is hashed");
    // Through text, as a host reads it from a file, it is the same bundle.
    let read = json::parse(&json::encode(&bundle)).unwrap();
    assert_eq!(h(&read), stated);
    // Another world, another bundle: the hash follows the content.
    let mut other = bundle.clone();
    if let Value::Map(m) = &mut other {
        m.insert("seed_note_for_the_test".into(), 1.into());
    }
    assert_ne!(h(&other), stated);
    // And the graph list is part of it: a bundle that starts no graph is not the bundle that starts them all.
    let graphs = bundle.get("graphs").and_then(Value::as_list).unwrap().len();
    assert!(graphs >= 1);
    let none = scribe::bundle::export(&b, &p.doc, Some(Vec::new())).unwrap();
    assert_ne!(none.get("hash"), bundle.get("hash"), "{graphs} graphs start by default");
    assert_eq!(h(&none), none.get("hash").and_then(Value::as_str).unwrap());
    let _ = (list, text);
}
