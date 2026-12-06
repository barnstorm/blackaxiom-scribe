//! One shared vocabulary in SCRIBE (Phase 1, condition 4).
//!
//! SCRIBE writes one NEXUS symbol file covering all twelve authoring kinds for any project
//! (with or without the world module), validates every enabled engine's references against it,
//! allows unresolved names in drafts as warnings (AA-026), and refuses export/bundle when any
//! required reference is unresolved (AA-004).

use nexus::vocabulary::{AUTHORING_KINDS, SYMBOLS_FORMAT, SYMBOLS_FORMAT_VERSION};
use nexus::{json, SymbolKind, Value, Vocabulary};
use scribe::workspace::{template, Project};
use scribe::world::Severity;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-vocab-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn all_twelve_kinds_project(with_world: bool) -> Value {
    json::parse(&format!(
        r#"{{
          "format": "scribe.project",
          "format_version": 1,
          "project": {{
            "id": "example:twelve",
            "version": "1.0.0",
            "label": "All twelve kinds",
            "world_id": "twelve",
            "seed": 1,
            "profile": "minimal"
          }},
          "modules": {{ "world": {with_world}, "narrative": true, "actors": true }},
          "entity_types": [
            {{ "id": "example:depot", "label": "Depot", "holds_resources": true,
               "attributes": [{{ "key": "open", "type": "bool" }}] }}
          ],
          "units": [
            {{ "id": "example:crate", "label": "Crate" }}
          ],
          "resources": [
            {{ "id": "example:grain", "label": "Grain", "unit": "example:crate", "precision": 1, "allow_debt": false }}
          ],
          "relationship_kinds": [
            {{ "id": "example:supplies", "label": "Supplies", "from": "example:depot", "to": "example:depot" }}
          ],
          "predicates": [
            {{ "id": "stocked", "label": "Stocked", "subject": "example:depot", "type": "bool" }},
            {{ "id": "ready", "label": "Ready", "type": "bool" }}
          ],
          "capabilities": [
            {{ "id": "example:carry", "label": "Carry" }}
          ],
          "authority_scopes": [
            {{ "id": "example:stock_scope", "label": "Stock authority" }}
          ],
          "result_types": [
            {{ "id": "example:stocked_result", "label": "Stocked result", "codes": ["OK", "FULL"] }}
          ],
          "time_types": [
            {{ "id": "example:week", "label": "Week", "ticks": 7 }}
          ],
          "observer_policies": [
            {{ "id": "example:staff_only", "label": "Staff only" }}
          ],
          "transitions": [
            {{ "id": "example:open_to_closed", "label": "Open to closed", "of": "example:depot" }}
          ],
          "event_types": [
            {{ "id": "example:shelf_stocked", "label": "Shelf stocked",
               "fields": [{{ "name": "depot", "kind": "entity" }}] }},
            {{ "id": "example:restock", "label": "Restock event", "fields": [] }}
          ],
          "world_actions": [
            {{ "id": "example:restock", "label": "Restock", "command": "core:emit", "inputs": [] }}
          ],
          "entities": [
            {{ "id": "depot:1", "type": "example:depot", "attrs": {{ "open": true }}, "balances": {{ "example:grain": 5 }} }}
          ],
          "relationships": [],
          "rules": [],
          "checks": [],
          "scenarios": [],
          "needs": [],
          "goals": [
            {{ "id": "goal:stock", "label": "Keep stocked", "wants": {{ "depot.stocked": true }} }}
          ],
          "actions": [
            {{ "id": "action:fill", "label": "Fill shelf",
               "requires": {{ "depot.ready": true }},
               "produces": {{ "depot.stocked": true }},
               "capabilities": ["example:carry"] }}
          ],
          "archetypes": [
            {{ "id": "arch:clerk", "label": "Clerk", "entity_type": "example:depot",
               "capabilities": ["example:carry"], "goals": ["goal:stock"], "actions": ["action:fill"] }}
          ],
          "actors": [
            {{ "id": "actor:1", "archetype": "arch:clerk", "entity": "depot:1",
               "knows": {{ "depot.ready": true }} }}
          ],
          "actor_runs": [],
          "graphs": [
            {{ "id": "example:watch_stock", "label": "Watch stock", "version": 1, "arcs": ["a"],
               "nodes": [
                 {{ "id": "example:notice", "label": "Notice", "arc_id": "a", "kind": "observe",
                    "policy": "observational", "priority": 10,
                    "eligibility": {{ "op": "event_occurred", "event_type": "example:shelf_stocked" }},
                    "outcomes": [{{ "id": "done", "order": 1 }}] }}
               ] }}
          ],
          "trials": []
        }}"#
    ))
    .unwrap()
}

#[test]
fn a_project_using_all_twelve_kinds_writes_one_nexus_symbol_file_and_round_trips() {
    for with_world in [true, false] {
        let doc = all_twelve_kinds_project(with_world);
        let b = scribe::build(&doc);
        assert_eq!(b.errors(), 0, "with_world={with_world}: {:?}", b.diagnostics());
        assert!(b.unresolved.is_empty(), "with_world={with_world}: {:?}", b.unresolved);

        let dir = temp_dir(if with_world { "twelve-world" } else { "twelve-noworld" });
        let files = scribe::export(&dir, &doc).expect("export succeeds");
        let sym_path = files.iter().find(|f| f.to_string_lossy().ends_with(".symbols.json")).expect("symbols.json written even without world");
        let parsed = json::parse(&std::fs::read_to_string(sym_path).unwrap()).unwrap();

        assert_eq!(parsed.get("format").and_then(Value::as_str), Some(SYMBOLS_FORMAT));
        assert_eq!(parsed.get("format_version").and_then(Value::as_int), Some(SYMBOLS_FORMAT_VERSION));

        // A plain JSON / GDScript reader can list all twelve authoring kinds directly from the file.
        let kinds: Vec<&str> = parsed
            .get("symbols")
            .and_then(Value::as_list)
            .unwrap()
            .iter()
            .map(|s| s.get("kind").and_then(Value::as_str).unwrap())
            .collect();
        for k in AUTHORING_KINDS {
            assert!(kinds.contains(&k.as_str()), "kind {} missing from symbol file", k.as_str());
        }
        assert!(kinds.contains(&SymbolKind::ObserverPolicy.as_str()));
        assert!(kinds.contains(&SymbolKind::Transition.as_str()));

        // Round-trips cleanly into NEXUS's Vocabulary.
        let mut v = Vocabulary::new();
        v.add_file(&parsed).expect("NEXUS loads SCRIBE's symbol file");
        assert!(v.contains(SymbolKind::Attribute, "open"));
        assert!(v.contains(SymbolKind::Unit, "example:crate"));
        assert!(v.contains(SymbolKind::Predicate, "stocked"));
        assert!(v.contains(SymbolKind::Capability, "example:carry"));
        assert!(v.contains(SymbolKind::AuthorityScope, "example:stock_scope"));
        assert!(v.contains(SymbolKind::ResultType, "example:stocked_result"));
        assert!(v.contains(SymbolKind::TimeType, "example:week"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn wrong_name_in_each_engine_is_reported_from_that_engine_at_its_place() {
    // 1. World: unknown event in a rule trigger.
    let mut doc = template("stock").unwrap();
    if let Value::Map(root) = &mut doc {
        if let Some(Value::List(rules)) = root.get_mut("rules") {
            if let Value::Map(m) = &mut rules[1] {
                m.insert("trigger".into(), "example:no_such_event".into());
            }
        }
    }
    let b = scribe::build(&doc);
    assert!(
        b.diagnostics().iter().any(|d| d.source == "world" && d.path.contains("rules/example:restock") && d.message.contains("example:no_such_event")),
        "expected world diagnostic: {:?}",
        b.diagnostics()
    );
    assert!(!b.unresolved.is_empty());
    let dir = temp_dir("bad-world");
    assert!(scribe::export(&dir, &doc).is_err(), "export must refuse unresolved references");
    assert!(scribe::bundle::export(&b, &doc, None).is_err(), "bundle must refuse unresolved references");
    let _ = std::fs::remove_dir_all(&dir);

    // 2. Actors: unknown capability on an action.
    let mut doc = template("stock").unwrap();
    if let Value::Map(root) = &mut doc {
        if let Some(Value::List(actions)) = root.get_mut("actions") {
            if let Value::Map(m) = &mut actions[0] {
                m.insert("capabilities".into(), Value::List(vec!["example:ghost_cap".into()]));
            }
        }
    }
    let b = scribe::build(&doc);
    assert!(
        b.diagnostics().iter().any(|d| d.source == "actors" && d.path.contains("actions/example:order_from_supplier") && d.message.contains("example:ghost_cap")),
        "expected actors diagnostic: {:?}",
        b.diagnostics()
    );
    assert!(!b.unresolved.is_empty());

    // 3. Narrative: unknown event in a node condition.
    let mut doc = template("stock").unwrap();
    if let Value::Map(root) = &mut doc {
        if let Some(Value::List(graphs)) = root.get_mut("graphs") {
            if let Value::Map(g) = &mut graphs[0] {
                if let Some(Value::List(nodes)) = g.get_mut("nodes") {
                    if let Value::Map(m) = &mut nodes[0] {
                        m.insert("eligibility".into(), Value::map([("op", "event_occurred".into()), ("event_type", "example:phantom_event".into())]));
                    }
                }
            }
        }
    }
    let b = scribe::build(&doc);
    assert!(
        b.diagnostics().iter().any(|d| d.source == "narrative" && d.path.contains("graphs/example:supply_incident/nodes/example:shortage_noticed") && d.message.contains("example:phantom_event")),
        "expected narrative diagnostic: {:?}",
        b.diagnostics()
    );
    assert!(!b.unresolved.is_empty());
}

#[test]
fn bundle_carries_the_nexus_symbol_file() {
    let doc = all_twelve_kinds_project(true);
    let b = scribe::build(&doc);
    let bundle = scribe::bundle::export(&b, &doc, None).expect("bundle succeeds");
    let symbols = bundle.get("symbols").expect("bundle carries symbols");
    assert_eq!(symbols.get("format").and_then(Value::as_str), Some(SYMBOLS_FORMAT));
    assert_eq!(symbols.get("format_version").and_then(Value::as_int), Some(SYMBOLS_FORMAT_VERSION));
    let mut v = Vocabulary::new();
    v.add_file(symbols).expect("bundle symbols load into NEXUS Vocabulary");
}

/// A relationship kind is the name of a dimension of the world (EDICT's `core:define_dimension`), which is bare
/// (D6: bare keys are ids), and it may run between the engine's own entity types (`individual`, EDICT's). Neither
/// is in the project's `entity_types`, so neither is held to them: the id may be bare, and an end is accepted when
/// the composed vocabulary holds it (NEXUS, the enabled engines' built-ins, the project). The symbol keeps the bare
/// name the world uses, so the vocabulary check covers the world's uses of the dimension.
#[test]
fn a_relationship_kind_is_a_bare_dimension_name_and_may_end_at_an_engine_entity_type() {
    let mut doc = all_twelve_kinds_project(true);
    if let Value::Map(root) = &mut doc {
        if let Some(Value::Map(p)) = root.get_mut("project") {
            p.insert("profile".into(), "persistent_society".into());
        }
        root.insert("relationship_kinds".into(), json::parse(r#"[
          {"id": "trust", "label": "Trust", "from": "individual", "to": "individual", "min": -1000, "max": 1000},
          {"id": "example:supplies", "label": "Supplies", "from": "example:depot", "to": "example:depot"}
        ]"#).unwrap());
        root.insert("society".into(), json::parse(r#"[
          {"id": "setup:ada", "command": "core:create_individual", "params": {"id": "individual:ada", "display_name": "Ada"}},
          {"id": "setup:ben", "command": "core:create_individual", "params": {"id": "individual:ben", "display_name": "Ben"}},
          {"id": "setup:trust", "command": "core:define_dimension", "params": {"name": "trust", "initial": 0}},
          {"id": "setup:trusts", "command": "core:set_dimension", "params": {"from": "individual:ben", "to": "individual:ada", "dimension": "trust", "value": 700}}
        ]"#).unwrap());
    }
    let b = scribe::build(&doc);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    assert!(b.unresolved.is_empty(), "{:?}", b.unresolved);
    let (vocab, diags) = scribe::symbols::full_vocabulary(&doc);
    assert!(diags.is_empty(), "{:?}", diags);
    let trust = vocab.get(SymbolKind::Relationship, "trust").expect("the bare dimension name is the symbol");
    assert_eq!(trust.definition.get("from").and_then(Value::as_str), Some("individual"));
    assert_eq!(trust.definition.get("to").and_then(Value::as_str), Some("individual"));
    assert!(vocab.get(SymbolKind::Relationship, "example:supplies").is_some(), "a namespaced kind is still accepted");

    // An end nothing holds is still an error, and the other sections keep the namespace rule.
    let mut doc = all_twelve_kinds_project(true);
    if let Value::Map(root) = &mut doc {
        root.insert("relationship_kinds".into(), json::parse(r#"[{"id": "trust", "label": "Trust", "from": "nobody:ghost", "to": "individual"}]"#).unwrap());
        root.insert("entity_types".into(), json::parse(r#"[{"id": "individual", "label": "Bare"}]"#).unwrap());
    }
    let b = scribe::build(&doc);
    let d = b.diagnostics();
    assert!(d.iter().any(|x| x.path == "relationship_kinds/trust/from" && x.message.contains("nobody:ghost")), "{:?}", d);
    assert!(!d.iter().any(|x| x.path == "relationship_kinds/trust/to"), "{:?}", d);
    assert!(d.iter().any(|x| x.path == "entity_types/individual" && x.message.contains("namespace")), "entity_types keep the namespace rule: {:?}", d);
}

/// A world action and an actor action under one id are two definitions of one name, and one name has one
/// definition (NEXUS 15). D6 rules how the two go together: the actor's action is the shared action symbol and its
/// `performs` names the world action that carries it out, so the world action has a name of its own (as
/// `examples/alife` pairs `action:trade` with `example:trade`). One id for both is an error at both places, the
/// vocabulary's to report; `scribe validate` shows it; export and bundle refuse it, so no file or bundle is written
/// with the actor action's `performs` missing; and nothing is left out without a word.
#[test]
fn a_world_action_and_an_actor_action_with_one_id_are_an_error_at_both_places_and_nothing_is_exported() {
    let mut doc = template("stock").unwrap();
    if let Value::Map(m) = &mut doc {
        m.insert("world_actions".into(), json::parse(r#"[{"id":"example:order_from_supplier","label":"Order","command":"core:emit","inputs":[],"parameters":{"event_type":"example:low_stock"}}]"#).unwrap());
    }
    let b = scribe::build(&doc);
    let d = b.diagnostics();
    let errors = |path: &str| d.iter().filter(|x| x.severity == Severity::Error && x.path == path).map(|x| x.message.as_str()).collect::<Vec<_>>();
    let at_world = errors("world_actions/example:order_from_supplier");
    let at_actor = errors("actions/example:order_from_supplier");
    assert_eq!((at_world.len(), at_actor.len()), (1, 1), "{d:#?}");
    for (message, other) in [(&at_world[0], "actions/example:order_from_supplier"), (&at_actor[0], "world_actions/example:order_from_supplier")] {
        assert!(message.contains("example:order_from_supplier") && message.contains(other), "each place names the other: {message}");
    }
    assert!(at_actor[0].contains("performs"), "the remedy is D6's mapping: {}", at_actor[0]);
    assert!(d.iter().filter(|x| x.severity == Severity::Error).all(|x| x.source == "vocabulary"), "the clash is the vocabulary's to report: {d:#?}");

    // Export and bundle refuse it (AA-004), so no symbol file without the actor action's `performs` is written.
    let dir = temp_dir("same-id");
    let err = scribe::export(&dir, &doc).err().unwrap_or_else(|| panic!("export must refuse"));
    assert!(err.contains("error(s) must be fixed before export"), "{err}");
    let err = scribe::bundle::export(&b, &doc, None).err().unwrap_or_else(|| panic!("the library's bundle refuses a build with errors"));
    assert!(err.contains("error(s)"), "{err}");
    assert!(!dir.join("dist").exists(), "a refused export writes nothing");

    // `scribe validate` shows both places, and `scribe export` and `scribe bundle` refuse.
    let mut p = Project::create(&dir, "stock").unwrap();
    p.doc = doc.clone();
    p.save_doc().unwrap();
    let cli = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
        (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let dir_s = dir.to_string_lossy().into_owned();
    let (code, out) = cli(&["validate", &dir_s]);
    assert_eq!(code, Some(1), "{out}");
    for path in ["world_actions/example:order_from_supplier", "actions/example:order_from_supplier"] {
        assert!(out.contains(&format!("error [vocabulary] {path}:")), "{out}");
    }
    let (code, out) = cli(&["export", &dir_s]);
    assert_eq!((code, out.contains("error(s) must be fixed before export")), (Some(2), true), "{out}");
    let out_file = dir.join("out.json");
    let (code, out) = cli(&["bundle", &dir_s, &out_file.to_string_lossy()]);
    assert_eq!((code, out.contains("error(s) must be fixed before an export")), (Some(2), true), "{out}");
    assert!(!dir.join("dist").exists() && !out_file.exists(), "nothing is written for a refused project");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same rule for a host action: one name has one definition across the three action sections, so a host action
/// under the id of an actor action, or of a world action, is an error at both places and nothing is exported.
#[test]
fn a_host_action_under_another_actions_id_is_an_error_at_both_places() {
    for (world_actions, host_action, paths) in [
        // Under the actor action the stock template already has.
        (None, "example:order_from_supplier", ("actions/example:order_from_supplier", "host_actions/example:order_from_supplier")),
        // Under a world action alone.
        (Some("example:clear_shelves"), "example:clear_shelves", ("world_actions/example:clear_shelves", "host_actions/example:clear_shelves")),
    ] {
        let mut doc = template("stock").unwrap();
        if let Value::Map(m) = &mut doc {
            if let Some(id) = world_actions {
                m.insert("world_actions".into(), json::parse(&format!(r#"[{{"id":"{id}","command":"core:emit","inputs":[],"parameters":{{"event_type":"example:low_stock"}}}}]"#)).unwrap());
            }
            m.insert("host_actions".into(), json::parse(&format!(r#"[{{"id":"{host_action}","label":"Host side"}}]"#)).unwrap());
        }
        let b = scribe::build(&doc);
        let d = b.diagnostics();
        for path in [paths.0, paths.1] {
            let found: Vec<&str> = d.iter().filter(|x| x.severity == Severity::Error && x.path == path).map(|x| x.message.as_str()).collect();
            assert_eq!(found.len(), 1, "{host_action} at {path}: {d:#?}");
            let other = if path == paths.0 { paths.1 } else { paths.0 };
            assert!(found[0].contains(host_action) && found[0].contains(other), "{}", found[0]);
        }
        let dir = temp_dir("host-clash");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(scribe::export(&dir, &doc).is_err(), "{host_action}: export must refuse");
        assert!(scribe::bundle::export(&b, &doc, None).is_err(), "{host_action}: bundle must refuse");
    }
}

#[test]
fn alife_example_validates_with_every_reference_resolved() {
    let p = Project::load(std::path::Path::new("examples/alife")).expect("load alife");
    let b = scribe::build(&p.doc);
    assert_eq!(b.errors(), 0, "errors: {:?}", b.diagnostics());
    assert!(b.unresolved.is_empty(), "unresolved in alife: {:?}", b.unresolved);
}
