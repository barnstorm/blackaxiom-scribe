//! Structured content generation (BA-CAR-001 SC-03): a neutral design document becomes a reviewed proposal of
//! additions to the project document, linked across the world's, the actors' and the narrative's packages through
//! the one shared vocabulary; nothing is substituted in silence; the author accepts all of it, part of it or none;
//! and what was accepted exports and runs with the engines alone. The contract is SCRIBE specification section 31
//! (requirements CG-001 to CG-020, acceptance tests S-31 to S-33).

use nexus::{json, SymbolKind, Value};
use scribe::generate::{self, Decision};
use scribe::workspace::{list, text};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn parse(s: &str) -> Value {
    json::parse(s).unwrap()
}

/// The project the design is generated into: it already has a person type, a person, a unit and a resource.
fn base() -> Value {
    parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:harbour", "version": "0.1.0", "label": "Harbour", "world_id": "harbour", "seed": 5, "profile": "minimal"},
  "modules": {"world": true, "narrative": false, "actors": false},
  "entity_types": [{"id": "example:person", "label": "Person", "holds_resources": true, "attributes": []}],
  "relationship_kinds": [],
  "units": [{"id": "sack", "label": "Sack"}],
  "resources": [{"id": "example:grain", "label": "Grain", "unit": "sack"}],
  "predicates": [], "event_types": [],
  "entities": [{"id": "person:mara", "type": "example:person", "attrs": {}, "balances": {}}],
  "relationships": [], "rules": [], "checks": [], "scenarios": [], "world_actions": [],
  "graphs": [], "trials": [], "needs": [], "goals": [], "actions": [], "archetypes": [], "actors": [], "actor_runs": [],
  "perception": [], "living_runs": []
}"#,
    )
}

/// A design in neutral terms: nouns, facts, resources, places, events, actions, actors, goals and one conditional
/// development with a role and an obligation. It restates the project's person type exactly and names the
/// project's unit, resource and person.
fn design() -> Value {
    parse(
        r#"{
  "format": "scribe.design", "format_version": 1,
  "source": {"title": "Harbour design notes", "ref": "docs/harbour.md", "revision": "3"},
  "namespace": "example",
  "nouns": [{"name": "person", "label": "Person", "holds_resources": true},
            {"name": "warehouse", "label": "Warehouse", "holds_resources": true}],
  "facts": [{"name": "occupied", "of": "warehouse", "type": "bool"}],
  "resources": [{"name": "tools", "label": "Tools", "unit": "sack"}],
  "places": [{"name": "north", "noun": "warehouse", "facts": {"occupied": false}, "holds": {"example:grain": 5, "tools": 1}}],
  "events": [{"name": "break_in", "label": "Break-in", "fields": ["target"]},
             {"name": "alarm", "label": "Alarm"}],
  "actions": [{"name": "break_in", "label": "Break in", "event": "break_in", "target": "warehouse",
               "requires": {"occupied": false}, "sets": {"occupied": true}}],
  "actors": [{"name": "mara", "is": "person:mara", "archetype": "thief", "believes": {"north.occupied": false}}],
  "goals": [{"name": "take_store", "label": "Take the north store", "for": "thief", "wants": {"north.occupied": true}, "urgency": 100}],
  "developments": [
    {"name": "response", "label": "Response",
     "roles": [{"name": "scene", "noun": "warehouse", "is": "north"}],
     "obligations": [{"name": "answer_break_in", "opened_by": "raise_alarm", "dispositions": ["answered"], "deadline_ticks": 20}],
     "steps": [{"name": "raise_alarm", "label": "Raise the alarm", "when": {"event": "break_in"}, "with": ["scene"], "request": {"event": "alarm"}, "outcome": "raised"},
               {"name": "stand_down", "label": "Stand down", "when": {"event": "alarm"}, "outcome": "answered",
                "disposes": {"obligation": "answer_break_in", "as": "answered"}}]}
  ]
}"#,
    )
}

fn set(v: &mut Value, path: &[&str], to: Value) {
    let mut at = v;
    for (n, key) in path.iter().enumerate() {
        let last = n + 1 == path.len();
        at = match at {
            Value::Map(m) => {
                if last {
                    m.insert(key.into(), to);
                    return;
                }
                m.get_mut(*key).unwrap_or_else(|| panic!("no {key}"))
            }
            Value::List(l) => {
                let i: usize = key.parse().unwrap();
                if last {
                    l[i] = to;
                    return;
                }
                &mut l[i]
            }
            other => panic!("cannot go into {other:?} at {key}"),
        };
    }
}

fn push(v: &mut Value, section: &str, entry: &str) {
    match v {
        Value::Map(m) => match m.entry(section.into()).or_insert_with(|| Value::List(vec![])) {
            Value::List(l) => l.push(parse(entry)),
            other => panic!("{section} is {other:?}"),
        },
        other => panic!("not a document: {other:?}"),
    }
}

/// The fields of a section that the project's check says nothing reads.
fn unread(doc: &Value, section: &str) -> Vec<String> {
    scribe::schema::unknown_fields(doc).into_iter().map(|d| d.path).filter(|p| p.starts_with(section)).collect()
}

fn change_ids(p: &generate::GenerationProposal) -> Vec<String> {
    p.changes.iter().map(|c| text(c, "id").to_string()).collect()
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scribe-generation-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Every id of every list section of a project document, with its section: a second entry with one id is a
/// duplicate identity.
fn duplicate_ids(doc: &Value) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut twice = Vec::new();
    for (section, v) in doc.as_map().unwrap() {
        for e in v.as_list().unwrap_or(&[]) {
            let id = text(e, "id");
            if !id.is_empty() && !seen.insert((section.clone(), id.to_string())) {
                twice.push(format!("{section}/{id}"));
            }
        }
    }
    twice
}

/// SC-03.T1: "A structured input produces linked definitions in at least two engine packages without duplicate
/// symbol identities." SCRIBE 31: CG-001, CG-004 to CG-006, CG-009, CG-011, CG-012; acceptance test S-31.
#[test]
fn structured_input_produces_linked_definitions_in_two_packages_without_duplicates() {
    let (base, design) = (base(), design());
    let p = generate::propose(&base, &design);
    assert_eq!(p.errors(), 0, "{:?}", p.diagnostics);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);

    // Where the proposal comes from: the tool, the input and the document it was made against.
    let prov = &p.provenance;
    assert_eq!((text(prov, "generator"), text(prov, "generator_version")), ("scribe.generate", env!("CARGO_PKG_VERSION")));
    assert_eq!(text(prov, "input_hash"), json::hash(&design));
    assert_eq!(prov.get("source"), design.get("source"));
    let against = prov.get("base").unwrap();
    assert_eq!((text(against, "project"), text(against, "version"), text(against, "doc_hash")), ("local:harbour", "0.1.0", json::hash(&base).as_str()));
    assert_eq!(text(&p.to_value(), "format"), "scribe.generation_proposal");
    assert_eq!(generate::GenerationProposal::from_value(&p.to_value()).unwrap().to_value(), p.to_value(), "a proposal is data: it reads back as it was written");

    // Additions in the world's, the actors' and the narrative's packages, each from a stated place in the input.
    let ids = change_ids(&p);
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len(), "one change for one definition: {ids:?}");
    for wanted in [
        "entity_types/example:warehouse", "predicates/occupied", "resources/example:tools", "entities/warehouse:north", "event_types/example:break_in", "event_types/example:alarm",
        "world_actions/example:break_in", "modules/actors", "actions/action:break_in", "goals/goal:take_store", "archetypes/archetype:thief", "actors/agent:mara", "perception/perception:attribute",
        "modules/narrative", "graphs/example:response",
    ] {
        assert!(ids.iter().any(|i| i == wanted), "{wanted} is proposed: {ids:?}");
    }
    let package_of = |id: &str| p.changes.iter().find(|c| text(c, "id") == id).map(|c| (text(c, "package").to_string(), text(c, "engine").to_string())).unwrap();
    assert_eq!(package_of("world_actions/example:break_in"), ("world".into(), "edict".into()));
    assert_eq!(package_of("actions/action:break_in"), ("actors".into(), "animus".into()));
    assert_eq!(package_of("graphs/example:response"), ("narrative".into(), "omen".into()));
    for c in &p.changes {
        assert_eq!(text(c, "id"), format!("{}/{}", text(c, "section"), text(c, "entry_id")), "{c:?}");
        assert!(!text(c, "from").is_empty(), "each change names the part of the input it comes from: {c:?}");
        assert!(matches!(text(c, "op"), "add" | "set"), "{c:?}");
    }
    assert_eq!(text(p.changes.iter().find(|c| text(c, "id") == "world_actions/example:break_in").unwrap(), "from"), "actions/0");

    // No duplicate identity: what the project already defines exactly is linked, not defined again.
    for existing in ["entity_types/example:person", "units/sack", "resources/example:grain", "entities/person:mara"] {
        assert!(!ids.iter().any(|i| i == existing), "{existing} is the project's and is not proposed again: {ids:?}");
    }
    let link = |kind: &str, id: &str| p.links.iter().find(|l| text(l, "kind") == kind && text(l, "symbol") == id).cloned().unwrap_or_else(|| panic!("no link for {kind} {id}: {:?}", p.links));
    let strings = |v: &Value, k: &str| -> Vec<String> { list(v, k).iter().filter_map(Value::as_str).map(str::to_string).collect() };
    // One event symbol, defined once, used by the world's action, the actors' action and the narrative's graph.
    let l = link("event", "example:break_in");
    assert_eq!(text(&l, "defined_by"), "event_types/example:break_in");
    assert_eq!(strings(&l, "used_by"), ["actions/action:break_in", "graphs/example:response", "world_actions/example:break_in"]);
    assert_eq!(strings(&l, "packages"), ["actors", "narrative", "world"]);
    // The project's own symbols the design names are linked to the project.
    assert_eq!(text(&link("entity_type", "example:person"), "defined_by"), "project");
    assert_eq!((text(&link("unit", "sack"), "defined_by"), strings(&link("unit", "sack"), "used_by")), ("project", vec!["resources/example:tools".to_string()]));
    assert_eq!((text(&link("resource", "example:grain"), "defined_by"), strings(&link("resource", "example:grain"), "used_by")), ("project", vec!["entities/warehouse:north".to_string()]));
    assert_eq!(strings(&link("entity_type", "example:warehouse"), "packages"), ["narrative", "world"], "the role of the graph is of the world's type");

    // What the generator assumed is said, each assumption about changes of the proposal.
    assert!(!p.assumptions.is_empty());
    for a in &p.assumptions {
        assert!(!text(a, "id").is_empty() && text(a, "text").len() > 10, "{a:?}");
        let about = strings(a, "about");
        assert!(!about.is_empty() && about.iter().all(|c| ids.contains(c)), "an assumption is about changes of the proposal: {a:?}");
    }
    let assumed = |change: &str| p.assumptions.iter().filter(|a| strings(a, "about").iter().any(|c| c == change)).map(|a| text(a, "text").to_string()).collect::<Vec<_>>();
    assert!(!assumed("perception/perception:attribute").is_empty(), "that actors see attribute changes is an assumption, said");
    assert!(!assumed("modules/actors").is_empty() && !assumed("modules/narrative").is_empty(), "turning a module on is said");
    assert!(!assumed("world_actions/example:break_in").is_empty(), "how the action reaches the world is said");

    // Accepted, the document builds with the engines' own validation and has one identity for each symbol.
    let out = generate::apply(&base, &p, &Decision::AcceptAll).unwrap();
    assert_eq!(out.applied, ids);
    assert!(out.left.is_empty());
    let b = scribe::build(&out.doc);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    assert_eq!(duplicate_ids(&out.doc), Vec::<String>::new());
    let file = scribe::symbols::symbol_file(&out.doc);
    let symbols: Vec<(String, String)> = list(&file, "symbols").iter().map(|s| (text(s, "kind").to_string(), text(s, "id").to_string())).collect();
    assert_eq!(symbols.iter().collect::<BTreeSet<_>>().len(), symbols.len(), "no symbol identity twice: {symbols:?}");
    let count = |kind: SymbolKind, id: &str| symbols.iter().filter(|(k, i)| k == kind.as_str() && i == id).count();
    assert_eq!((count(SymbolKind::Event, "example:break_in"), count(SymbolKind::EntityType, "example:person"), count(SymbolKind::EntityType, "example:warehouse")), (1, 1, 1));
    assert_eq!((count(SymbolKind::Action, "example:break_in"), count(SymbolKind::Action, "action:break_in"), count(SymbolKind::Resource, "example:tools"), count(SymbolKind::Unit, "sack")), (1, 1, 1, 1));

    // Linked in the packages the engines load: the world's action, the actors' action that performs it and the
    // narrative's node that waits for its event all carry the one name.
    let dir = temp("linked");
    scribe::write_export(&b, &b.composed, &dir).unwrap();
    let read = |name: &str| parse(&std::fs::read_to_string(dir.join(name)).unwrap());
    let world = edict::WorldPackage::from_value(&read("harbour.edictpack.json")).unwrap();
    assert!(world.content.actions.iter().any(|a| a.id == "example:break_in"), "the world's package has the action");
    let agents = read("harbour.animuspack.json");
    animus::content::AgentPackage::from_value(&agents).unwrap();
    assert!(list(&agents, "actions").iter().any(|a| text(a, "id") == "action:break_in"), "the actors' package has the action");
    // What the actors' action performs is in the bindings exported beside the package: the world's action, by name.
    let bindings = read("harbour.actorbindings.json");
    let performs = bindings.get("actions").and_then(|a| a.get("action:break_in")).and_then(|a| a.get("performs")).cloned().unwrap_or_else(|| panic!("the action is bound: {}", json::encode(&bindings)));
    assert_eq!(text(&performs, "command"), "example:break_in", "the actors' action performs the world's: {performs:?}");
    let narrative = read("harbour.cngpack.json");
    omen::load::content_pack(&narrative).unwrap();
    assert!(json::encode(&narrative).contains("\"example:break_in\""), "the narrative's package waits for the same event");
    assert!(json::encode(&narrative).contains("\"example:warehouse\""), "and its role is of the world's type");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-03.T2: "Incompatible assumptions, unresolved references and unsupported constructs produce diagnostics rather
/// than silent substitutions." SCRIBE 31: CG-007 (`UNRESOLVED_REFERENCE`, `INCOMPATIBLE_ASSUMPTION`,
/// `UNSUPPORTED_CONSTRUCT`), CG-008, CG-010; acceptance test S-32.
#[test]
fn incompatible_assumptions_and_unsupported_constructs_produce_diagnostics() {
    let base = base();
    let mut d = design();
    // Unresolved references.
    push(&mut d, "places", r#"{"name": "south", "noun": "barn", "facts": {}}"#);
    push(&mut d, "goals", r#"{"name": "take_west", "for": "thief", "wants": {"west.occupied": true}}"#);
    push(&mut d, "actions", r#"{"name": "riot", "event": "riot", "target": "warehouse", "requires": {"occupied": false}, "sets": {"occupied": true}}"#);
    push(&mut d, "actors", r#"{"name": "ghost", "is": "person:nobody", "archetype": "thief"}"#);
    push(&mut d, "events", r#"{"name": "storm", "label": "Storm", "fields": ["target"]}"#);
    push(&mut d, "actions", r#"{"name": "storm", "event": "storm", "target": "warehouse", "requires": {"missing_fact": true}, "sets": {"occupied": true}}"#);
    // Incompatible assumptions.
    set(&mut d, &["assumes"], parse(r#"{"profile": "persistent_society"}"#));
    push(&mut d, "resources", r#"{"name": "grain", "label": "Grain", "unit": "crate"}"#);
    push(&mut d, "nouns", r#"{"name": "crate_stack", "label": "Stack", "holds_resources": false}"#);
    push(&mut d, "places", r#"{"name": "stack", "noun": "crate_stack", "holds": {"tools": 2}}"#);
    push(&mut d, "places", r#"{"name": "east", "noun": "warehouse", "facts": {"occupied": 3}}"#);
    // Unsupported constructs.
    set(&mut d, &["dialogue"], parse(r#"[{"speaker": "mara", "line": "Open up."}]"#));
    push(&mut d, "facts", r#"{"name": "paint", "of": "warehouse", "type": "colour"}"#);
    set(&mut d, &["developments", "0", "steps", "1", "script"], "if alarm then close()".into());
    push(&mut d, "developments", r#"{"name": "luck", "steps": [{"name": "windfall", "when": {"chance": 30}, "outcome": "lucky"}]}"#);
    // A key the generator does not read in an entry, and an entry that is not an object.
    let (tower_at, quake_at) = (format!("nouns/{}/physics", list(&d, "nouns").len()), format!("events/{}", list(&d, "events").len()));
    push(&mut d, "nouns", r#"{"name": "tower", "label": "Tower", "physics": {"mass": 4}}"#);
    push(&mut d, "events", r#""earthquake""#);
    push(&mut d, "developments", r#"{"name": "late", "steps": [{"name": "arrive", "when": {"event": "curfew"}, "outcome": "arrived"}],
                                    "obligations": [{"name": "report", "opened_by": "depart", "dispositions": ["made"]}]}"#);

    let p = generate::propose(&base, &d);
    let found: Vec<(String, String, String)> = p.diagnostics.iter().map(|x| (text(x, "code").to_string(), text(x, "path").to_string(), text(x, "message").to_string())).collect();
    let has = |code: &str, path: &str| found.iter().any(|(c, at, _)| c == code && at == path);
    for (code, path) in [
        ("UNRESOLVED_REFERENCE", "places/1/noun"),
        ("UNRESOLVED_REFERENCE", "goals/1/wants/west.occupied"),
        ("UNRESOLVED_REFERENCE", "actions/1/event"),
        ("UNRESOLVED_REFERENCE", "actors/1/is"),
        ("UNRESOLVED_REFERENCE", "actions/2/requires/missing_fact"),
        ("UNRESOLVED_REFERENCE", "developments/2/steps/0/when/event"),
        ("UNRESOLVED_REFERENCE", "developments/2/obligations/0/opened_by"),
        ("INCOMPATIBLE_ASSUMPTION", "assumes/profile"),
        ("INCOMPATIBLE_ASSUMPTION", "resources/1"),
        ("INCOMPATIBLE_ASSUMPTION", "places/2/holds"),
        ("INCOMPATIBLE_ASSUMPTION", "places/3/facts/occupied"),
        ("UNSUPPORTED_CONSTRUCT", "dialogue"),
        ("UNSUPPORTED_CONSTRUCT", "facts/1/type"),
        ("UNSUPPORTED_CONSTRUCT", "developments/0/steps/1/script"),
        ("UNSUPPORTED_CONSTRUCT", "developments/1/steps/0/when"),
    ] {
        assert!(has(code, path), "{code} at {path}: {found:#?}");
    }
    assert!(has("UNSUPPORTED_CONSTRUCT", &tower_at), "UNSUPPORTED_CONSTRUCT at {tower_at}: {found:#?}");
    assert!(has("UNSUPPORTED_CONSTRUCT", &quake_at), "UNSUPPORTED_CONSTRUCT at {quake_at}: {found:#?}");
    assert_eq!(p.errors(), p.diagnostics.len(), "each is an error: {found:#?}");
    assert!(p.diagnostics.iter().all(|x| text(x, "severity") == "error" && text(x, "message").len() > 10));
    // The messages name what was assumed against what is there.
    let message = |path: &str| found.iter().find(|(_, at, _)| at == path).map(|(_, _, m)| m.clone()).unwrap();
    assert!(message("resources/1").contains("crate") && message("resources/1").contains("sack"), "{}", message("resources/1"));
    assert!(message("assumes/profile").contains("persistent_society") && message("assumes/profile").contains("minimal"), "{}", message("assumes/profile"));
    assert!(message("places/1/noun").contains("barn"), "{}", message("places/1/noun"));

    // Nothing stands in for what could not be generated: the entries with a finding are not proposed in any form.
    let ids = change_ids(&p);
    for absent in [
        "entities/barn:south", "entities/warehouse:south", "goals/goal:take_west", "world_actions/example:riot", "actions/action:riot", "event_types/example:riot", "actors/agent:ghost", "world_actions/example:storm", "actions/action:storm",
        "resources/example:grain", "entities/crate_stack:stack", "entities/warehouse:east", "graphs/example:response", "graphs/example:luck", "graphs/example:late",
        "entity_types/example:tower", "event_types/example:earthquake",
    ] {
        assert!(!ids.iter().any(|i| i == absent), "{absent} is not proposed: {ids:?}");
    }
    let entry = |id: &str| p.changes.iter().find(|c| text(c, "id") == id).and_then(|c| c.get("entry")).cloned().unwrap_or_else(|| panic!("{id} is proposed: {ids:?}"));
    assert_eq!(entry("entity_types/example:warehouse").get("attributes"), Some(&parse(r#"[{"key": "occupied", "type": "bool"}]"#)), "a fact of an unknown type is left out, not given another type");
    assert!(!ids.iter().any(|i| i == "predicates/paint"));
    assert_eq!(entry("archetypes/archetype:thief").get("goals"), Some(&parse(r#"["goal:take_store"]"#)), "the goal that could not be made is not listed");
    assert_eq!(entry("archetypes/archetype:thief").get("actions"), Some(&parse(r#"["action:break_in"]"#)));
    // What remains can be accepted, and what the project had is as it was: its grain is still counted in sacks.
    let out = generate::apply(&base, &p, &Decision::AcceptAll).unwrap();
    assert_eq!(scribe::build(&out.doc).errors(), 0);
    for section in ["entity_types", "units", "resources", "entities"] {
        let (was, now) = (list(&base, section), list(&out.doc, section));
        assert_eq!(&now[..was.len()], was, "{section}: what the project had is unchanged");
    }
    assert_eq!(list(&out.doc, "resources").iter().filter(|r| text(r, "id") == "example:grain").map(|r| text(r, "unit")).collect::<Vec<_>>(), ["sack"]);
    assert!(list(&out.doc, "graphs").is_empty(), "no part of a development with a finding is in the document");

    // A step the generator cannot express takes its development out whole: half a development would be another one.
    assert!(found.iter().any(|(c, at, m)| c == "UNSUPPORTED_CONSTRUCT" && at == "developments/0/steps/1/script" && m.contains("script")), "{found:#?}");
    // A document that is not a design, or of another version, is not read as one.
    let not = generate::propose(&base, &parse(r#"{"format": "scribe.design", "format_version": 2, "nouns": [{"name": "x"}]}"#));
    assert!(not.changes.is_empty());
    assert_eq!(not.diagnostics.iter().map(|x| (text(x, "code"), text(x, "path"))).collect::<Vec<_>>(), [("UNSUPPORTED_CONSTRUCT", "format_version")]);
    // A name defined twice in the design is not resolved to either.
    let mut twice = design();
    push(&mut twice, "nouns", r#"{"name": "warehouse", "label": "Depot", "holds_resources": false}"#);
    let p2 = generate::propose(&base, &twice);
    assert!(p2.diagnostics.iter().any(|x| text(x, "code") == "INCOMPATIBLE_ASSUMPTION" && text(x, "path") == "nouns/2"), "{:?}", p2.diagnostics);
    assert!(!change_ids(&p2).iter().any(|i| i == "entity_types/example:warehouse"), "neither definition is taken");
}

/// SC-03.T3: "A user can review, accept or reject the proposed changes. Accepted content exports and runs without
/// the generation tool." SCRIBE 31: CG-002, CG-003, CG-013 to CG-018 (the refusals of CG-014 and the `generated`
/// record of CG-016), CG-020; acceptance test S-33.
#[test]
fn proposal_can_be_reviewed_rejected_or_accepted_and_runs_without_generator() {
    use scribe::studio::StudioState;
    use scribe::workspace::Project;
    let (base, design) = (base(), design());
    let dir = temp("review");
    std::fs::write(dir.join("project.json"), scribe::workspace::pretty(&base)).unwrap();
    let design_file = dir.join("design.json");
    std::fs::write(&design_file, json::encode(&design)).unwrap();
    let proposal_file = dir.join("proposal.json");
    let on_disk = || std::fs::read(dir.join("project.json")).unwrap();
    let before = on_disk();
    let scribe_cli = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    };
    let (d, df, pf) = (dir.to_str().unwrap(), design_file.to_str().unwrap(), proposal_file.to_str().unwrap());

    // ---- review: the CLI writes the proposal and lists it; the page's endpoint gives the same proposal.
    let p = generate::propose(&base, &design);
    let (code, listed, err) = scribe_cli(&["generate", d, df, "--out", pf]);
    assert_eq!(code, Some(0), "{listed}{err}");
    for line in ["+ world world_actions/example:break_in", "+ actors actions/action:break_in", "+ narrative graphs/example:response", "= entity_type example:person is the project's", "assumption ", "0 error(s)"] {
        assert!(listed.contains(line), "the review lists {line:?}:\n{listed}");
    }
    assert_eq!(parse(&std::fs::read_to_string(&proposal_file).unwrap()), p.to_value(), "the proposal the CLI wrote is the library's");
    assert_eq!(on_disk(), before, "proposing changes nothing");
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let (status, from_page) = studio.handle("POST", "/api/generate/propose", &json::encode(&Value::map([("design", design.clone())])));
    assert_eq!(status, 200, "{from_page:?}");
    assert_eq!(from_page, p.to_value(), "the page's proposal is the library's");
    assert_eq!(studio.project.doc, base);

    // ---- reject: the document is unchanged, in the library, from the CLI and from the page.
    let rejected = generate::apply(&base, &p, &Decision::Reject).unwrap();
    assert_eq!(rejected.doc, base);
    assert!(rejected.applied.is_empty());
    assert_eq!(rejected.left, change_ids(&p));
    let (code, said, err) = scribe_cli(&["generate", d, "--reject", pf]);
    assert_eq!(code, Some(0), "{said}{err}");
    assert!(said.contains("rejected") && said.contains("unchanged"), "{said}");
    assert_eq!(on_disk(), before, "a rejected proposal leaves the project file as it was");
    let (status, state) = studio.handle("POST", "/api/generate/apply", &json::encode(&Value::map([("proposal", p.to_value()), ("reject", true.into())])));
    assert_eq!(status, 200, "{state:?}");
    assert_eq!((studio.project.doc.clone(), on_disk()), (base.clone(), before.clone()));
    assert_eq!(state.get("generation").and_then(|g| g.get("applied")), Some(&Value::List(vec![])), "{:?}", state.get("generation"));

    // ---- partial acceptance: the chosen changes only, with what they need; engine validation runs on the result.
    let some = Decision::Accept(vec!["entity_types/example:warehouse".into(), "predicates/occupied".into(), "resources/example:tools".into(), "entities/warehouse:north".into()]);
    let part = generate::apply(&base, &p, &some).unwrap();
    assert_eq!(part.applied, ["entity_types/example:warehouse", "predicates/occupied", "resources/example:tools", "entities/warehouse:north"]);
    assert_eq!(part.left.len(), p.changes.len() - 4);
    assert_eq!(list(&part.doc, "entities").iter().map(|e| text(e, "id")).collect::<Vec<_>>(), ["person:mara", "warehouse:north"]);
    assert!(list(&part.doc, "actors").is_empty() && list(&part.doc, "graphs").is_empty() && part.doc.get("modules") == base.get("modules"), "nothing that was not accepted");
    assert_eq!(scribe::build(&part.doc).errors(), 0);
    // The record of where the content came from stays with the document.
    let record = &list(&part.doc, "generated")[0];
    assert_eq!((text(record, "proposal"), text(record, "input_hash")), (p.id.as_str(), json::hash(&design).as_str()));
    assert_eq!(record.get("source"), design.get("source"));
    assert_eq!(list(record, "accepted").len(), 4);
    assert_eq!(list(record, "left").len(), p.changes.len() - 4);
    assert_eq!(unread(&part.doc, "generated"), Vec::<String>::new(), "SCRIBE does not complain of the record it writes");
    assert!(list(record, "assumptions").iter().all(|a| list(a, "about").iter().any(|c| part.applied.iter().any(|x| Some(x.as_str()) == c.as_str()))), "the assumptions kept are those about what was accepted");
    // A change is not accepted without what it needs, and nothing is accepted that was not proposed.
    let refused = generate::apply(&base, &p, &Decision::Accept(vec!["entities/warehouse:north".into()])).unwrap_err();
    assert_eq!(text(&refused, "code"), "MISSING_REQUIREMENT", "{refused:?}");
    assert!(list(&refused, "needs").iter().any(|n| n.as_str() == Some("entity_types/example:warehouse")), "{refused:?}");
    assert_eq!(text(&generate::apply(&base, &p, &Decision::Accept(vec!["entities/warehouse:nowhere".into()])).unwrap_err(), "code"), "UNKNOWN_CHANGE");
    // A proposal is for the document it was made against, and is the proposal that was reviewed.
    assert_eq!(text(&generate::apply(&part.doc, &p, &Decision::AcceptAll).unwrap_err(), "code"), "STALE_PROPOSAL");
    let mut tampered = p.clone();
    set(&mut tampered.changes[0], &["entry", "label"], "Something else".into());
    assert_eq!(text(&generate::apply(&base, &tampered, &Decision::AcceptAll).unwrap_err(), "code"), "PROPOSAL_CHANGED");
    // Engine validation decides: a sealed proposal whose content the engines refuse leaves the document as it was.
    let mut wrong = p.clone();
    let k = wrong.changes.iter().position(|c| text(c, "id") == "entities/warehouse:north").unwrap();
    set(&mut wrong.changes[k], &["entry", "type"], "example:nothing".into());
    wrong.seal();
    let refused = generate::apply(&base, &wrong, &Decision::AcceptAll).unwrap_err();
    assert_eq!(text(&refused, "code"), "VALIDATION_FAILED", "{refused:?}");
    assert!(list(&refused, "diagnostics").iter().any(|x| text(x, "severity") == "error" && text(x, "path").contains("warehouse:north")), "{refused:?}");
    // The CLI accepts part of a proposal by id.
    let (code, said, err) = scribe_cli(&["generate", d, "--accept", pf, "--only", "entity_types/example:warehouse,predicates/occupied"]);
    assert_eq!(code, Some(0), "{said}{err}");
    let partly = Project::load(&dir).unwrap().doc;
    assert_eq!(list(&partly, "entity_types").len(), 2);
    assert!(list(&partly, "entities").len() == 1 && list(&partly, "generated").len() == 1);
    let (code, _, err) = scribe_cli(&["generate", d, "--accept", pf]);
    assert_eq!(code, Some(2), "the proposal was made against the document before that acceptance: {err}");
    assert!(err.contains("STALE_PROPOSAL"), "{err}");
    std::fs::write(dir.join("project.json"), &before).unwrap();

    // ---- full acceptance through the page: the document changes, is saved, and can be undone.
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let (status, state) = studio.handle("POST", "/api/generate/apply", &json::encode(&Value::map([("proposal", p.to_value()), ("accept", "all".into())])));
    assert_eq!(status, 200, "{state:?}");
    let full = generate::apply(&base, &p, &Decision::AcceptAll).unwrap();
    assert_eq!(studio.project.doc, full.doc);
    assert_eq!(Project::load(&dir).unwrap().doc, full.doc, "the accepted document is saved");
    assert_eq!(state.get("generation").and_then(|g| g.get("applied")).map(|a| a.as_list().unwrap().len()), Some(p.changes.len()));
    assert!(list(&state, "diagnostics").iter().all(|x| text(x, "severity") != "error"), "{:?}", state.get("diagnostics"));
    let (status, _) = studio.handle("POST", "/api/undo", "");
    assert_eq!((status, &studio.project.doc), (200, &base), "an acceptance is one edit, undone as one");
    let (status, refused) = studio.handle("POST", "/api/generate/apply", &json::encode(&Value::map([("proposal", tampered.to_value()), ("accept", "all".into())])));
    assert_eq!(status, 400, "{refused:?}");
    assert!(text(&refused, "error").contains("PROPOSAL_CHANGED"), "{refused:?}");
    assert_eq!(studio.project.doc, base);
    let _ = studio.handle("POST", "/api/redo", "");
    assert_eq!(studio.project.doc, full.doc);

    // ---- the accepted content exports and runs with the engines alone: nothing below calls the generator.
    let files = scribe::export(&dir, &full.doc).unwrap();
    assert!(files.len() >= 6, "{files:?}");
    let dist = dir.join("dist");
    let read = |name: &str| parse(&std::fs::read_to_string(dist.join(name)).unwrap());
    edict::WorldPackage::from_value(&read("harbour.edictpack.json")).unwrap();
    animus::content::AgentPackage::from_value(&read("harbour.animuspack.json")).unwrap();
    omen::load::content_pack(&read("harbour.cngpack.json")).unwrap();
    let mut s = blackaxiom_host::Session::open(dist.to_str().unwrap(), "harbour", 5, None, &["example:response".to_string()]).unwrap();
    s.set_action_route("performs").unwrap();
    let mut seen: Vec<String> = Vec::new();
    for tick in 2..=5 {
        let report = s.step_tick(tick, 1000).unwrap();
        seen.extend(list(&report, "world_events").iter().map(|e| text(e, "type").to_string()));
        for r in s.host_requests().as_list().unwrap().to_vec() {
            s.report_outcome(text(&r, "request_id"), true, "OK").unwrap();
        }
    }
    // The actor broke in (its goal, its belief, its action: the actors' package), the world changed (the world's
    // package), and the development answered (the narrative's package): the alarm, and the obligation disposed.
    assert_eq!(seen.iter().filter(|t| *t == "example:break_in").count(), 1, "{seen:?}");
    assert!(seen.iter().any(|t| t == "example:alarm"), "{seen:?}");
    let occupied = s.query("world", &nexus::SharedQuery::EntityAttr { entity_id: "warehouse:north".into(), key: "occupied".into() }.to_value()).unwrap();
    assert_eq!(list(&occupied, "items")[0].get("value"), Some(&Value::Bool(true)));
    let outcomes = s.telemetry();
    let records = list(&outcomes, "records");
    assert!(records.iter().any(|r| text(r, "actor") == "agent:mara" && text(r, "action") == "action:break_in" && r.get("ok") == Some(&Value::Bool(true))), "{records:?}");
    let narrative = s.query("narrative", &Value::map([])).unwrap();
    let instance = list(&narrative, "items")[0].get("instances").and_then(Value::as_map).unwrap().values().next().cloned().unwrap();
    assert_eq!(text(&instance, "graph_id"), "example:response");
    let obligations = list(&instance, "obligations");
    assert_eq!(obligations.len(), 1, "{instance:?}");
    assert_eq!((text(&obligations[0], "definition_id"), text(&obligations[0], "status"), text(&obligations[0], "disposition")), ("example:answer_break_in", "fulfilled", "answered"));
    let outcomes: Vec<(&str, &str)> = list(&instance, "occurrences").iter().map(|o| (text(o, "node_id"), text(o, "outcome"))).collect();
    assert_eq!(outcomes, [("example:raise_alarm", "raised"), ("example:stand_down", "answered")]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The section of SCRIBE's specification that governs this generator (SCRIBE 31, CG-001 to CG-020; GEN-01, GEN-06):
/// every format, design key, diagnostic code, refusal code and record the generator's source uses is named there, so
/// the contract and the code cannot drift apart in silence.
#[test]
fn the_specification_section_names_every_format_key_diagnostic_and_refusal_the_generator_uses() {
    let root = env!("CARGO_MANIFEST_DIR");
    let spec = std::fs::read_to_string(format!("{root}/SPECIFICATION.md")).unwrap().replace("\r\n", "\n");
    let start = spec.find("\n## 31. Structured content generation\n").expect("SCRIBE specification section 31, Structured content generation");
    let section = &spec[start..];
    let section = &section[..section[1..].find("\n## ").map_or(section.len(), |e| e + 1)];
    let named = |word: &str| section.contains(&format!("`{word}`"));

    // The requirement identifiers the tests of this file cite.
    for id in (1..=20).map(|n| format!("CG-{n:03}")) {
        assert!(section.contains(&format!("- {id}:")), "requirement {id} is stated in section 31");
    }
    for row in ["S-31", "S-32", "S-33"] {
        assert!(spec.contains(&format!("| {row} |")), "acceptance test {row} is in section 28");
    }

    // The formats, the generator's name and the document's record.
    for word in [generate::DESIGN_FORMAT, generate::PROPOSAL_FORMAT, generate::GENERATOR, generate::GENERATED_SECTION] {
        assert!(named(word), "section 31 names `{word}`");
    }
    assert!(section.contains(&format!("version {}", generate::DESIGN_FORMAT_VERSION)) && section.contains(&format!("version {}", generate::PROPOSAL_FORMAT_VERSION)));

    // The diagnostic codes a proposal carries.
    for code in [generate::UNRESOLVED_REFERENCE, generate::INCOMPATIBLE_ASSUMPTION, generate::UNSUPPORTED_CONSTRUCT] {
        assert!(named(code), "section 31 names the diagnostic `{code}`");
    }

    // Every refusal `apply` can give, read from the generator's source.
    let source = std::fs::read_to_string(format!("{root}/src/generate.rs")).unwrap();
    let refusals: BTreeSet<&str> = source
        .match_indices("refusal(")
        .map(|(i, m)| source[i + m.len()..].trim_start())
        .filter_map(|rest| rest.strip_prefix('"'))
        .map(|rest| &rest[..rest.find('"').unwrap()])
        .collect();
    assert!(refusals.len() >= 8, "{refusals:?}");
    for code in &refusals {
        assert!(named(code), "section 31 names the refusal `{code}`");
    }

    // Every section and key of a design the generator reads, read from its source.
    let mut keys = BTreeSet::new();
    for (i, _) in source.match_indices("entries(design, \"").chain(source.match_indices("g.readable(\"")) {
        let call = &source[i..i + source[i..].find(')').unwrap()];
        let mut words = call.split('"').skip(1).step_by(2);
        let section_name = words.next().unwrap();
        keys.insert(section_name);
        keys.extend(words);
    }
    assert!(keys.len() > 30, "{keys:?}");
    for key in &keys {
        assert!(named(key), "section 31 names the design key `{key}`");
    }
    for key in ["format", "format_version", "source", "namespace", "assumes", "profile", "event", "obligation", "as"] {
        assert!(named(key), "section 31 names `{key}`");
    }

    // The proposal's fields and a change's fields, as the proposal a design gives carries them.
    let p = generate::propose(&base(), &design()).to_value();
    for key in p.as_map().unwrap().keys().chain(list(&p, "changes")[0].as_map().unwrap().keys()).chain(list(&p, "links")[0].as_map().unwrap().keys()) {
        assert!(named(key), "section 31 names the proposal field `{key}`");
    }
    for key in p.get("provenance").and_then(Value::as_map).unwrap().keys() {
        assert!(named(key), "section 31 names the provenance field `{key}`");
    }
}

/// SC-03.T1 ("A structured input produces linked definitions in at least two engine packages without duplicate symbol
/// identities"), SCRIBE 31 CG-011, CG-019 ("In a project that imports packages, the generator shall resolve the
/// design's names against what the imports define (section 4), and shall not propose an imported definition again"),
/// and guidance AA-021/AA-022. Exercises `propose_in`, `apply_in`, and the `scribe generate` CLI against a project
/// importing `shared:base` across every reference site (unit, entity type in places/actors/developments, resource,
/// and events in actions/developments).
#[test]
fn imported_symbols_are_linked_as_import_without_duplicate_proposals() {
    let dir = temp("imports-t1");
    let base_src = dir.join("shared_base");
    std::fs::create_dir_all(&base_src).unwrap();
    let shared_base = parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "shared:base", "version": "1.0.0", "label": "Shared Base", "world_id": "base", "seed": 1, "profile": "minimal"},
  "modules": {"world": false, "narrative": false, "actors": false},
  "units": [{"id": "sack", "label": "Sack"}],
  "entity_types": [
    {"id": "shared:holder", "label": "Holder", "holds_resources": true, "attributes": [{"key": "ready", "type": "bool"}]},
    {"id": "shared:courier", "label": "Courier", "holds_resources": false, "attributes": []},
    {"id": "shared:beacon", "label": "Beacon", "holds_resources": false, "attributes": []}
  ],
  "predicates": [{"id": "ready", "type": "bool"}],
  "resources": [{"id": "shared:grain", "label": "Grain", "unit": "sack"}],
  "event_types": [
    {"id": "shared:arrived", "label": "Arrived", "fields": [{"name": "target", "kind": "entity"}]},
    {"id": "shared:cleared", "label": "Cleared", "fields": []}
  ]
}"#,
    );
    std::fs::write(base_src.join("project.json"), scribe::workspace::pretty(&shared_base)).unwrap();
    scribe::export(&base_src, &shared_base).unwrap();

    // Project importing shared:base from packages/base and owning one local unit (`crate`).
    let proj_dir = dir.join("port");
    let pkg_dst = proj_dir.join("packages/base");
    std::fs::create_dir_all(&pkg_dst).unwrap();
    for e in std::fs::read_dir(base_src.join("dist")).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), pkg_dst.join(e.file_name())).unwrap();
    }
    let proj_doc = parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:port", "version": "0.1.0", "label": "Port", "world_id": "port", "seed": 2, "profile": "minimal"},
  "modules": {"world": true, "narrative": false, "actors": false},
  "imports": [{"package": "shared:base", "version": "1.0.0", "path": "packages/base"}],
  "entity_types": [], "relationship_kinds": [],
  "units": [{"id": "crate", "label": "Crate"}],
  "resources": [], "predicates": [], "event_types": [],
  "entities": [], "relationships": [], "rules": [], "checks": [], "scenarios": [], "world_actions": [],
  "graphs": [], "trials": [], "needs": [], "goals": [], "actions": [], "archetypes": [], "actors": [], "actor_runs": [],
  "perception": [], "living_runs": []
}"#,
    );
    std::fs::write(proj_dir.join("project.json"), scribe::workspace::pretty(&proj_doc)).unwrap();

    // Design referencing every imported symbol without restatement (each of the seven reference sites has its own
    // imported symbol: unit, place entity_type, place resource, action event, actor entity_type, development event,
    // development entity_type), plus the local unit `crate`.
    let design = parse(
        r#"{
  "format": "scribe.design", "format_version": 1,
  "source": {"title": "Port arrivals", "ref": "docs/port.md"},
  "namespace": "port",
  "resources": [
    {"name": "tools", "label": "Tools", "unit": "sack"},
    {"name": "parts", "label": "Parts", "unit": "crate"}
  ],
  "places": [
    {"name": "depot", "noun": "shared:holder", "facts": {"ready": false}, "holds": {"shared:grain": 4, "tools": 1}}
  ],
  "actions": [
    {"name": "receive", "label": "Receive", "event": "shared:arrived", "target": "shared:holder",
     "requires": {"ready": false}, "sets": {"ready": true}}
  ],
  "actors": [
    {"name": "keeper", "noun": "shared:courier", "archetype": "keeper", "believes": {"depot.ready": false}}
  ],
  "goals": [
    {"name": "ready_depot", "label": "Ready the depot", "for": "keeper", "wants": {"depot.ready": true}, "urgency": 100}
  ],
  "developments": [
    {"name": "delivery", "label": "Delivery",
     "roles": [
       {"name": "site", "noun": "shared:holder", "is": "depot"},
       {"name": "signal", "noun": "shared:beacon"}
     ],
     "steps": [
       {"name": "log_arrival", "label": "Log arrival", "when": {"event": "shared:arrived"}, "with": ["site"],
        "request": {"event": "shared:cleared"}, "outcome": "logged"}
     ]}
  ]
}"#,
    );
    let design_file = dir.join("design.json");
    let proposal_file = dir.join("proposal.json");
    std::fs::write(&design_file, json::encode(&design)).unwrap();

    let p = generate::propose_in(Some(&proj_dir), &proj_doc, &design);
    assert_eq!(p.errors(), 0, "{:?}", p.diagnostics);
    let ids = change_ids(&p);
    // No imported symbol is proposed again (CG-019).
    for imported_change in [
        "units/sack",
        "entity_types/shared:holder",
        "entity_types/shared:courier",
        "entity_types/shared:beacon",
        "predicates/ready",
        "resources/shared:grain",
        "event_types/shared:arrived",
        "event_types/shared:cleared",
    ] {
        assert!(!ids.iter().any(|i| i == imported_change), "imported {imported_change} must not be re-proposed: {ids:?}");
    }
    let link = |kind: &str, id: &str| {
        p.links
            .iter()
            .find(|l| text(l, "kind") == kind && text(l, "symbol") == id)
            .cloned()
            .unwrap_or_else(|| panic!("no link for {kind} {id}: {:?}", p.links))
    };
    let strings = |v: &Value, k: &str| -> Vec<String> { list(v, k).iter().filter_map(Value::as_str).map(str::to_string).collect() };
    for (kind, id) in [
        ("unit", "sack"),
        ("entity_type", "shared:holder"),
        ("entity_type", "shared:courier"),
        ("entity_type", "shared:beacon"),
        ("resource", "shared:grain"),
        ("event", "shared:arrived"),
        ("event", "shared:cleared"),
    ] {
        let l = link(kind, id);
        assert_eq!(text(&l, "defined_by"), "import", "{kind} {id} comes from shared:base import, not project: {l:?}");
    }
    assert!(strings(&link("entity_type", "shared:holder"), "used_by").iter().any(|u| u == "entities/holder:depot"));
    assert!(strings(&link("entity_type", "shared:courier"), "used_by").iter().any(|u| u == "entities/courier:keeper"));
    assert!(strings(&link("entity_type", "shared:beacon"), "used_by").iter().any(|u| u == "graphs/port:delivery"));
    // Local project symbol still attributes to "project".
    assert_eq!(text(&link("unit", "crate"), "defined_by"), "project");

    // Review text distinguishes import vs project.
    let review = p.review();
    for line in [
        "= unit sack is the import's",
        "= entity_type shared:holder is the import's",
        "= entity_type shared:courier is the import's",
        "= entity_type shared:beacon is the import's",
        "= resource shared:grain is the import's",
        "= event shared:arrived is the import's",
        "= event shared:cleared is the import's",
        "= unit crate is the project's",
    ] {
        assert!(review.contains(line), "review missing {line:?}:\n{review}");
    }

    // CLI generate propose + accept + export through real binary.
    let scribe_cli = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    };
    let (code, out, err) = scribe_cli(&["generate", proj_dir.to_str().unwrap(), design_file.to_str().unwrap(), "--out", proposal_file.to_str().unwrap(), "--json"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(parse(&out), p.to_value(), "CLI proposal matches propose_in");

    let applied = generate::apply_in(Some(&proj_dir), &proj_doc, &p, &Decision::AcceptAll).unwrap();
    assert_eq!(duplicate_ids(&applied.doc), Vec::<String>::new());

    let (code, out, err) = scribe_cli(&["generate", proj_dir.to_str().unwrap(), "--accept", proposal_file.to_str().unwrap()]);
    assert_eq!(code, Some(0), "{out}{err}");
    let (code, out, err) = scribe_cli(&["export", proj_dir.to_str().unwrap()]);
    assert_eq!(code, Some(0), "{out}{err}");

    // Exported packages load standalone with NEXUS, EDICT, ANIMUS, OMEN without SCRIBE.
    let dist = proj_dir.join("dist");
    let read_dist = |f: &str| parse(&std::fs::read_to_string(dist.join(f)).unwrap());
    let mut vocab = nexus::Vocabulary::new();
    vocab.add_file(&read_dist("port.symbols.json")).unwrap();
    assert_eq!(vocab.get(SymbolKind::Unit, "sack").unwrap().owner, "shared:base");
    assert_eq!(vocab.get(SymbolKind::EntityType, "shared:holder").unwrap().owner, "shared:base");
    assert_eq!(vocab.get(SymbolKind::Unit, "crate").unwrap().owner, "local:port");
    edict::WorldPackage::from_value(&read_dist("port.edictpack.json")).unwrap().instantiate(false).unwrap();
    animus::content::AgentPackage::from_value(&read_dist("port.animuspack.json")).unwrap().instantiate().unwrap();
    omen::load::content_pack(&read_dist("port.cngpack.json")).unwrap();

    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-03.T2 ("Incompatible assumptions, unresolved references and unsupported constructs produce diagnostics rather
/// than silent substitutions") and SCRIBE 31 CG-008 ("The entry a finding is in shall not be proposed in any form,
/// and neither shall an entry that needs it. No default, guess or near match shall be put in its place"; GEN-06
/// README.md:252). Covers conflicting predicates (Probe P1), conflicting nouns with facts, conflicting actor-side
/// actions (Probe P2), failing actors with `noun` (Probe P3) and conflicting actors, and conflicting sole goals
/// and graphs.
#[test]
fn entries_with_findings_never_leak_partial_or_dependent_changes() {
    // ---- Probe P1: existing predicate with a differing field (`label`) conflicts with facts/0.
    {
        let mut b = base();
        push(&mut b, "predicates", r#"{"id": "occupied", "label": "Occupied", "type": "bool"}"#);
        let p = generate::propose(&b, &design());
        assert!(
            p.diagnostics.iter().any(|d| text(d, "code") == "INCOMPATIBLE_ASSUMPTION" && text(d, "path") == "facts/0"),
            "expected INCOMPATIBLE_ASSUMPTION at facts/0: {:?}",
            p.diagnostics
        );
        let ids = change_ids(&p);
        assert!(
            !p.changes.iter().any(|c| text(c, "from") == "facts/0"),
            "no change may come from conflicting facts/0: {:?}",
            p.changes
        );
        assert!(!ids.iter().any(|i| i == "predicates/occupied"), "conflicting predicate must not be proposed: {ids:?}");
        let wh = p
            .changes
            .iter()
            .find(|c| text(c, "id") == "entity_types/example:warehouse")
            .expect("warehouse itself has no finding");
        assert_eq!(
            wh.get("entry").and_then(|e| e.get("attributes")),
            Some(&Value::List(vec![])),
            "conflicting fact `occupied` must NOT appear on entity_types/example:warehouse: {wh:?}"
        );
        for dependent in [
            "entities/warehouse:north",
            "world_actions/example:break_in",
            "actions/action:break_in",
            "goals/goal:take_store",
            "archetypes/archetype:thief",
            "actors/agent:mara",
            "perception/perception:attribute",
            "modules/actors",
            "graphs/example:response",
            "modules/narrative",
        ] {
            assert!(!ids.iter().any(|i| i == dependent), "dependent {dependent} must not be proposed after facts/0 conflict: {ids:?}");
        }
        // Remaining changes apply cleanly with zero errors.
        let applied = generate::apply(&b, &p, &Decision::AcceptAll).unwrap();
        assert_eq!(scribe::build(&applied.doc).errors(), 0);
    }

    // ---- Conflicting noun with a valid fact: the fact needs its noun, so predicates/occupied must not leak.
    {
        let mut b = base();
        push(&mut b, "entity_types", r#"{"id": "example:warehouse", "label": "Warehouse", "holds_resources": false, "attributes": []}"#);
        let d = parse(
            r#"{
  "format": "scribe.design", "format_version": 1, "namespace": "example",
  "nouns": [{"name": "warehouse", "label": "Warehouse", "holds_resources": true}],
  "facts": [{"name": "occupied", "of": "warehouse", "type": "bool"}]
}"#,
        );
        let p = generate::propose(&b, &d);
        assert!(p.diagnostics.iter().any(|x| text(x, "code") == "INCOMPATIBLE_ASSUMPTION" && text(x, "path") == "nouns/0"), "{:?}", p.diagnostics);
        assert!(p.changes.is_empty(), "neither conflicting noun nor its fact's predicate may be proposed: {:?}", p.changes);
    }

    // ---- Probe P2: action whose actor-side action conflicts must not leak world_actions or modules/actors.
    {
        let mut b = base();
        push(&mut b, "actions", r#"{"id": "action:break_in", "label": "Existing Break-in", "requires": {}, "produces": {}}"#);
        let d = parse(
            r#"{
  "format": "scribe.design", "format_version": 1, "namespace": "example",
  "nouns": [{"name": "warehouse", "label": "Warehouse", "holds_resources": true}],
  "facts": [{"name": "occupied", "of": "warehouse", "type": "bool"}],
  "events": [{"name": "break_in", "label": "Break-in", "fields": ["target"]}],
  "actions": [{"name": "break_in", "label": "Break in", "event": "break_in", "target": "warehouse",
               "requires": {"occupied": false}, "sets": {"occupied": true}}]
}"#,
        );
        let p = generate::propose(&b, &d);
        assert!(
            p.diagnostics.iter().any(|x| text(x, "code") == "INCOMPATIBLE_ASSUMPTION" && text(x, "path") == "actions/0"),
            "expected INCOMPATIBLE_ASSUMPTION at actions/0: {:?}",
            p.diagnostics
        );
        let ids = change_ids(&p);
        assert!(!p.changes.iter().any(|c| text(c, "from") == "actions/0"), "zero changes from failing actions/0: {:?}", p.changes);
        for leaked in ["world_actions/example:break_in", "actions/action:break_in", "modules/actors"] {
            assert!(!ids.iter().any(|i| i == leaked), "{leaked} must not leak when actions/0 conflicts: {ids:?}");
        }
        assert!(
            !p.assumptions.iter().any(|a| matches!(text(a, "key"), "world_action" | "actor_action" | "module:actors")),
            "rolled-back action assumptions must not linger: {:?}",
            p.assumptions
        );
    }

    // ---- Probe P3: actor with `noun` and unresolved `believes` must not leak entities, archetypes, or modules/actors.
    {
        let b = base();
        let d = parse(
            r#"{
  "format": "scribe.design", "format_version": 1, "namespace": "example",
  "nouns": [{"name": "guard", "label": "Guard", "holds_resources": false}],
  "actors": [{"name": "mara", "noun": "guard", "archetype": "scout", "believes": {"missing.fact": true}}]
}"#,
        );
        let p = generate::propose(&b, &d);
        assert!(
            p.diagnostics.iter().any(|x| text(x, "code") == "UNRESOLVED_REFERENCE" && text(x, "path") == "actors/0/believes/missing.fact"),
            "expected UNRESOLVED_REFERENCE at actors/0/believes/missing.fact: {:?}",
            p.diagnostics
        );
        let ids = change_ids(&p);
        assert!(!p.changes.iter().any(|c| text(c, "from") == "actors/0"), "zero changes from failing actors/0: {:?}", p.changes);
        for leaked in ["entities/guard:mara", "archetypes/archetype:scout", "actors/agent:mara", "perception/perception:attribute", "modules/actors"] {
            assert!(!ids.iter().any(|i| i == leaked), "{leaked} must not leak when actors/0 fails: {ids:?}");
        }
        assert_eq!(ids, vec!["entity_types/example:guard"]);
    }

    // ---- Actor with `noun` whose `actors/agent:mara` conflicts must not leak entities/guard:mara, archetype, or modules/actors.
    {
        let mut b = base();
        push(&mut b, "actors", r#"{"id": "agent:mara", "archetype": "archetype:other", "entity": "person:mara", "knows": {}}"#);
        let d = parse(
            r#"{
  "format": "scribe.design", "format_version": 1, "namespace": "example",
  "nouns": [{"name": "guard", "label": "Guard", "holds_resources": false}],
  "actors": [{"name": "mara", "noun": "guard", "archetype": "scout"}]
}"#,
        );
        let p = generate::propose(&b, &d);
        assert!(p.diagnostics.iter().any(|x| text(x, "code") == "INCOMPATIBLE_ASSUMPTION" && text(x, "path") == "actors/0"), "{:?}", p.diagnostics);
        let ids = change_ids(&p);
        assert!(!p.changes.iter().any(|c| text(c, "from") == "actors/0"), "{:?}", p.changes);
        for leaked in ["entities/guard:mara", "archetypes/archetype:scout", "actors/agent:mara", "modules/actors"] {
            assert!(!ids.iter().any(|i| i == leaked), "{leaked} must not leak when actors/0 conflicts: {ids:?}");
        }
    }

    // ---- Conflicting sole goal must not leak archetypes or modules/actors.
    {
        let mut b = base();
        push(&mut b, "entity_types", r#"{"id": "example:store", "label": "Store", "holds_resources": false, "attributes": [{"key": "occupied", "type": "bool"}]}"#);
        push(&mut b, "predicates", r#"{"id": "occupied", "type": "bool"}"#);
        push(&mut b, "entities", r#"{"id": "store:1", "type": "example:store", "attrs": {"occupied": false}, "balances": {}}"#);
        push(&mut b, "goals", r#"{"id": "goal:take_store", "label": "Existing", "wants": {"store:1.occupied": true}, "urgency": 10}"#);
        let d = parse(
            r#"{
  "format": "scribe.design", "format_version": 1, "namespace": "example",
  "goals": [{"name": "take_store", "label": "Take store", "for": "thief", "wants": {"store:1.occupied": true}, "urgency": 100}]
}"#,
        );
        let p = generate::propose(&b, &d);
        assert!(p.diagnostics.iter().any(|x| text(x, "code") == "INCOMPATIBLE_ASSUMPTION" && text(x, "path") == "goals/0"), "{:?}", p.diagnostics);
        assert!(p.changes.is_empty(), "conflicting sole goal must not leak archetypes or modules/actors: {:?}", p.changes);
    }

    // ---- Conflicting sole development/graph must not leak modules/narrative.
    {
        let mut b = base();
        push(&mut b, "event_types", r#"{"id": "example:ping", "label": "Ping", "fields": []}"#);
        push(&mut b, "graphs", r#"{"id": "example:response", "label": "Existing", "version": 1, "arcs": ["main"], "obligations": [], "nodes": [], "edges": []}"#);
        let d = parse(
            r#"{
  "format": "scribe.design", "format_version": 1, "namespace": "example",
  "developments": [{"name": "response", "label": "Response", "steps": [{"name": "step1", "when": {"event": "example:ping"}, "outcome": "done"}]}]
}"#,
        );
        let p = generate::propose(&b, &d);
        assert!(p.diagnostics.iter().any(|x| text(x, "code") == "INCOMPATIBLE_ASSUMPTION" && text(x, "path") == "developments/0"), "{:?}", p.diagnostics);
        assert!(p.changes.is_empty(), "conflicting sole graph must not leak modules/narrative: {:?}", p.changes);
    }
}

/// SC-03.T3 ("A user can review, accept or reject the proposed changes. Accepted content exports and runs without the
/// generation tool") and SCRIBE 31 CG-003, CG-014, CG-017. Proves that:
/// - every change referencing a generated predicate lists `predicates/<fact>` in `requires`, so partial acceptance
///   omitting it is refused `MISSING_REQUIREMENT` (Probe P5) and never writes an unexportable project;
/// - `apply_in` refuses newly introduced unresolved references (`build.unresolved`) under `VALIDATION_FAILED`;
/// - all CG-014 refusals (`CONFLICT`, `UNSUPPORTED_CHANGE`, `NOT_A_PROJECT`) are enforced with the document unchanged;
/// - CLI `scribe generate` exits 1 when the design has findings (CG-017) and exits 2 on refusals.
#[test]
fn partial_acceptance_enforces_predicate_requirements_and_exportability_and_all_cg014_refusals() {
    let (base, design) = (base(), design());
    let p = generate::propose(&base, &design);
    assert_eq!(p.errors(), 0, "{:?}", p.diagnostics);

    // Every change that references `occupied` must list `predicates/occupied` in `requires`.
    let requires_of = |id: &str| -> Vec<String> {
        let c = p.changes.iter().find(|c| text(c, "id") == id).unwrap_or_else(|| panic!("missing change {id}"));
        list(c, "requires").iter().filter_map(Value::as_str).map(str::to_string).collect()
    };
    for consumer in [
        "entity_types/example:warehouse",
        "entities/warehouse:north",
        "world_actions/example:break_in",
        "actions/action:break_in",
        "goals/goal:take_store",
        "actors/agent:mara",
    ] {
        let reqs = requires_of(consumer);
        assert!(
            reqs.iter().any(|r| r == "predicates/occupied"),
            "{consumer} must require predicates/occupied, got requires={reqs:?}"
        );
    }

    // ---- Probe P5: partial acceptance omitting `predicates/occupied` is refused MISSING_REQUIREMENT.
    let all_except_pred: Vec<String> = change_ids(&p).into_iter().filter(|id| id != "predicates/occupied").collect();
    let refused = generate::apply_in(None, &base, &p, &Decision::Accept(all_except_pred.clone())).unwrap_err();
    assert_eq!(text(&refused, "code"), "MISSING_REQUIREMENT", "{refused:?}");
    assert!(list(&refused, "needs").iter().any(|n| n.as_str() == Some("predicates/occupied")), "{refused:?}");

    // Accepting only entity_types/example:warehouse without predicates/occupied is also refused MISSING_REQUIREMENT.
    let refused_et = generate::apply_in(None, &base, &p, &Decision::Accept(vec!["entity_types/example:warehouse".into()])).unwrap_err();
    assert_eq!(text(&refused_et, "code"), "MISSING_REQUIREMENT", "{refused_et:?}");
    assert!(list(&refused_et, "needs").iter().any(|n| n.as_str() == Some("predicates/occupied")), "{refused_et:?}");

    // Through the real CLI: `--accept --only` omitting `predicates/occupied` exits 2 and leaves project.json unchanged.
    let dir = temp("partial-p5");
    std::fs::write(dir.join("project.json"), scribe::workspace::pretty(&base)).unwrap();
    let prop_file = dir.join("proposal.json");
    std::fs::write(&prop_file, scribe::workspace::pretty(&p.to_value())).unwrap();
    let before_bytes = std::fs::read(dir.join("project.json")).unwrap();
    let scribe_cli = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    };
    let only_csv = all_except_pred.join(",");
    let (code, _, err) = scribe_cli(&["generate", dir.to_str().unwrap(), "--accept", prop_file.to_str().unwrap(), "--only", &only_csv]);
    assert_eq!(code, Some(2), "CLI must refuse partial acceptance missing predicates/occupied: {err}");
    assert!(err.contains("MISSING_REQUIREMENT") && err.contains("predicates/occupied"), "{err}");
    assert_eq!(std::fs::read(dir.join("project.json")).unwrap(), before_bytes, "refusal must leave project.json unchanged");

    // ---- Even if `requires` were stripped from a resealed proposal, `apply_in` refuses newly introduced
    // `build.unresolved` under `VALIDATION_FAILED` so no accepted project can fail `scribe export`.
    let mut stripped = p.clone();
    for c in &mut stripped.changes {
        if let Value::Map(m) = c {
            m.insert("requires".into(), Value::List(vec![]));
        }
    }
    stripped.seal();
    let refused_unres = generate::apply_in(Some(&dir), &base, &stripped, &Decision::Accept(all_except_pred)).unwrap_err();
    assert_eq!(text(&refused_unres, "code"), "VALIDATION_FAILED", "{refused_unres:?}");
    assert!(
        list(&refused_unres, "diagnostics").iter().any(|d| text(d, "message").contains("occupied")),
        "VALIDATION_FAILED diagnostics must name unresolved predicate `occupied`: {refused_unres:?}"
    );

    // Accepting the valid partial subset WITH predicates/occupied succeeds and exports cleanly.
    let valid_partial = "entity_types/example:warehouse,predicates/occupied,resources/example:tools,entities/warehouse:north";
    let (code, out, err) = scribe_cli(&["generate", dir.to_str().unwrap(), "--accept", prop_file.to_str().unwrap(), "--only", valid_partial]);
    assert_eq!(code, Some(0), "{out}{err}");
    let (code, out, err) = scribe_cli(&["export", dir.to_str().unwrap()]);
    assert_eq!(code, Some(0), "accepted partial project must export cleanly: {out}{err}");

    // ---- CG-014 refusals: CONFLICT, UNSUPPORTED_CHANGE, NOT_A_PROJECT.
    // CONFLICT: adding an entry whose id already exists in the section.
    {
        let mut conflict = p.clone();
        conflict.changes = vec![parse(
            r#"{"id": "entity_types/example:person", "op": "add", "section": "entity_types", "entry_id": "example:person",
                "package": "world", "engine": "edict", "from": "nouns/0", "requires": [],
                "entry": {"id": "example:person", "label": "Duplicate", "holds_resources": false, "attributes": []}}"#,
        )];
        conflict.seal();
        let err = generate::apply_in(None, &base, &conflict, &Decision::AcceptAll).unwrap_err();
        assert_eq!(text(&err, "code"), "CONFLICT", "{err:?}");
    }
    // CONFLICT: target section is not a map (`modules`) or `generated` is not a list.
    {
        let mut bad_generated = base.clone();
        set(&mut bad_generated, &["generated"], Value::Str("not-a-list".into()));
        let mut prop = generate::propose(&bad_generated, &design);
        prop.seal();
        let err = generate::apply_in(None, &bad_generated, &prop, &Decision::AcceptAll).unwrap_err();
        assert_eq!(text(&err, "code"), "CONFLICT", "{err:?}");
    }
    // UNSUPPORTED_CHANGE: change op is neither "add" nor "set".
    {
        let mut unsupported = p.clone();
        set(&mut unsupported.changes[0], &["op"], "delete".into());
        unsupported.seal();
        let err = generate::apply_in(None, &base, &unsupported, &Decision::AcceptAll).unwrap_err();
        assert_eq!(text(&err, "code"), "UNSUPPORTED_CHANGE", "{err:?}");
    }
    // NOT_A_PROJECT: document is not a JSON object.
    {
        let not_project = Value::List(vec![]);
        let mut prop = p.clone();
        set(&mut prop.provenance, &["base", "doc_hash"], json::hash(&not_project).as_str().into());
        prop.seal();
        let err = generate::apply_in(None, &not_project, &prop, &Decision::AcceptAll).unwrap_err();
        assert_eq!(text(&err, "code"), "NOT_A_PROJECT", "{err:?}");
    }

    // ---- CG-017: CLI `scribe generate` exits 1 when the design produces findings, leaving project.json untouched.
    std::fs::write(dir.join("project.json"), &before_bytes).unwrap();
    let bad_design = dir.join("bad_design.json");
    let bad_prop = dir.join("bad_proposal.json");
    let mut bad = design.clone();
    push(&mut bad, "places", r#"{"name": "ghost_place", "noun": "nonexistent_noun", "facts": {}}"#);
    std::fs::write(&bad_design, json::encode(&bad)).unwrap();
    let (code, out, err) = scribe_cli(&["generate", dir.to_str().unwrap(), bad_design.to_str().unwrap(), "--out", bad_prop.to_str().unwrap()]);
    assert_eq!(code, Some(1), "CLI generate with findings must exit 1 (CG-017): out={out} err={err}");
    assert!(out.contains("UNRESOLVED_REFERENCE"), "{out}");
    assert!(bad_prop.exists(), "proposal file is still written on findings");
    assert_eq!(std::fs::read(dir.join("project.json")).unwrap(), before_bytes, "proposing with findings leaves project.json unchanged");

    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-03.T3 ("A user can review, accept or reject the proposed changes. Accepted content exports and runs without the
/// generation tool"), SCRIBE 31 CG-002 ("the `modules` flags"), CG-003 ("Accepted content shall be validated by the
/// engines' own compilers, exported as other authored content is, and loaded and run by each engine without the
/// generator or the studio"), CG-007/CG-008, CG-010 ("turning on a module that the design has content for"), CG-011,
/// CG-014 (`MISSING_REQUIREMENT`, `VALIDATION_FAILED`), CG-017/CG-018, and guidance AA-016/AA-T07.
///
/// Covers every world-off template (`standalone_narrative`, `abstract_game`, `rts_campaign`, `metroidvania`,
/// `inquiry`, `settlement`), actors-only, symbols-only, and world-only projects against world+actors, pure
/// actors-only, world+narrative, pure narrative-with-request, and full three-package designs through the real
/// `scribe` CLI (`CARGO_BIN_EXE_scribe`) and `symbols::full_vocabulary` before and after acceptance.
#[test]
fn module_activation_across_world_off_templates_actors_only_and_symbols_only_projects() {
    use scribe::studio::StudioState;
    use scribe::symbols::full_vocabulary;
    use scribe::workspace::{uses, Project};
    use scribe::world::Severity;

    let scribe_cli = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    };

    // World + actors design (nouns, facts, places, events, actions, actors, goals; no developments).
    let world_actors_design = parse(
        r#"{
  "format": "scribe.design", "format_version": 1,
  "source": {"title": "Dock patrol", "ref": "docs/patrol.md"},
  "namespace": "dock",
  "nouns": [{"name": "berth", "label": "Berth", "holds_resources": false},
            {"name": "guard", "label": "Guard", "holds_resources": false}],
  "facts": [{"name": "secured", "of": "berth", "type": "bool"}],
  "places": [{"name": "east", "noun": "berth", "facts": {"secured": false}}],
  "events": [{"name": "secure_berth", "label": "Secure berth", "fields": ["target"]}],
  "actions": [{"name": "secure_berth", "label": "Secure berth", "event": "secure_berth", "target": "berth",
               "requires": {"secured": false}, "sets": {"secured": true}}],
  "actors": [{"name": "ada", "noun": "guard", "archetype": "watch", "believes": {"east.secured": false}}],
  "goals": [{"name": "secure_east", "label": "Secure east berth", "for": "watch", "wants": {"east.secured": true}, "urgency": 100}]
}"#,
    );

    // World + narrative design (nouns, facts, places, events, development with role, obligation and `request` emitting `core:emit`; no actors).
    let world_narrative_design = parse(
        r#"{
  "format": "scribe.design", "format_version": 1,
  "source": {"title": "Dock beacon", "ref": "docs/beacon.md"},
  "namespace": "beacon",
  "nouns": [{"name": "tower", "label": "Tower", "holds_resources": false}],
  "facts": [{"name": "lit", "of": "tower", "type": "bool"}],
  "places": [{"name": "point", "noun": "tower", "facts": {"lit": false}}],
  "events": [{"name": "spotted", "label": "Spotted", "fields": ["target"]},
             {"name": "signal_sent", "label": "Signal sent"}],
  "developments": [
    {"name": "watch_signal", "label": "Watch signal",
     "roles": [{"name": "post", "noun": "tower", "is": "point"}],
     "obligations": [{"name": "warn_port", "opened_by": "spot", "dispositions": ["warned"], "deadline_ticks": 15}],
     "steps": [
       {"name": "spot", "label": "Spot arrival", "when": {"event": "spotted"}, "with": ["post"],
        "request": {"event": "signal_sent"}, "outcome": "spotted"},
       {"name": "confirm", "label": "Confirm warning", "when": {"event": "signal_sent"},
        "outcome": "warned", "disposes": {"obligation": "warn_port", "as": "warned"}}
     ]}
  ]
}"#,
    );

    // Full three-package design (world + actors + narrative), self-contained for a symbols-only project.
    let full_design = parse(
        r#"{
  "format": "scribe.design", "format_version": 1,
  "source": {"title": "Harbour full", "ref": "docs/full.md"},
  "namespace": "harbour",
  "units": [{"name": "crate", "label": "Crate"}],
  "nouns": [{"name": "warehouse", "label": "Warehouse", "holds_resources": true},
            {"name": "clerk", "label": "Clerk", "holds_resources": false}],
  "facts": [{"name": "locked", "of": "warehouse", "type": "bool"}],
  "resources": [{"name": "nails", "label": "Nails", "unit": "crate"}],
  "places": [{"name": "north", "noun": "warehouse", "facts": {"locked": false}, "holds": {"nails": 3}}],
  "events": [{"name": "lock_up", "label": "Lock up", "fields": ["target"]},
             {"name": "all_clear", "label": "All clear"}],
  "actions": [{"name": "lock_up", "label": "Lock up", "event": "lock_up", "target": "warehouse",
               "requires": {"locked": false}, "sets": {"locked": true}}],
  "actors": [{"name": "mara", "noun": "clerk", "archetype": "keeper", "believes": {"north.locked": false}}],
  "goals": [{"name": "lock_north", "label": "Lock north warehouse", "for": "keeper", "wants": {"north.locked": true}, "urgency": 100}],
  "developments": [
    {"name": "closing", "label": "Closing",
     "roles": [{"name": "store", "noun": "warehouse", "is": "north"}],
     "obligations": [{"name": "report_closed", "opened_by": "locked_step", "dispositions": ["cleared"], "deadline_ticks": 10}],
     "steps": [
       {"name": "locked_step", "label": "Warehouse locked", "when": {"event": "lock_up"}, "with": ["store"],
        "request": {"event": "all_clear"}, "outcome": "locked"},
       {"name": "cleared_step", "label": "All clear confirmed", "when": {"event": "all_clear"},
        "outcome": "cleared", "disposes": {"obligation": "report_closed", "as": "cleared"}}
     ]}
  ]
}"#,
    );

    // Pure actors-only design (zero world sections; references existing entity `person:mara` and fact `ready`).
    let pure_actors_design = parse(
        r#"{
  "format": "scribe.design", "format_version": 1,
  "source": {"title": "Scout roster", "ref": "docs/scouts.md"},
  "namespace": "scout",
  "actors": [{"name": "mara", "is": "person:mara", "archetype": "scout", "believes": {"person:mara.ready": false}}],
  "goals": [{"name": "be_ready", "label": "Be ready", "for": "scout", "wants": {"person:mara.ready": true}, "urgency": 100}]
}"#,
    );

    // Pure narrative design whose step uses `request` (emitting EDICT's `core:emit`) on existing event `local:ping`.
    let pure_narrative_request_design = parse(
        r#"{
  "format": "scribe.design", "format_version": 1,
  "source": {"title": "Relay", "ref": "docs/relay.md"},
  "namespace": "relay",
  "developments": [
    {"name": "relay_signal", "label": "Relay signal",
     "steps": [
       {"name": "forward", "label": "Forward ping", "when": {"event": "local:ping"},
        "request": {"event": "local:pong"}, "outcome": "forwarded"}
     ]}
  ]
}"#,
    );

    let root = temp("world-off-modules");

    // End-to-end real-binary verification helper for one `(project_dir, design)` pair.
    let verify_flow = |label: &str, proj_dir: &std::path::Path, design_doc: &Value, expected_proposed_mods: &[&str], expect_mods: (bool, bool, bool)| {
        let before_bytes = std::fs::read(proj_dir.join("project.json")).unwrap();
        let before_doc = parse(&String::from_utf8(before_bytes.clone()).unwrap());
        let (before_vocab, _) = full_vocabulary(&before_doc);
        if !uses(&before_doc, "world") {
            assert!(!before_vocab.contains(SymbolKind::Event, "entity.attribute_set"), "{label}: before acceptance, full_vocabulary must not contain EDICT built-in entity.attribute_set");
            assert!(!before_vocab.contains(SymbolKind::Action, "core:emit"), "{label}: before acceptance, full_vocabulary must not contain EDICT built-in core:emit");
        }

        let design_file = proj_dir.join("design.json");
        let prop_file = proj_dir.join("proposal.json");
        std::fs::write(&design_file, json::encode(design_doc)).unwrap();
        let (d, df, pf) = (proj_dir.to_str().unwrap(), design_file.to_str().unwrap(), prop_file.to_str().unwrap());

        // 1. `scribe generate` WITHOUT `--accept`: exits 0, zero diagnostics, leaves project.json unchanged.
        let (code, out, err) = scribe_cli(&["generate", d, df, "--out", pf, "--json"]);
        assert_eq!(code, Some(0), "{label}: generate without --accept must exit 0:\nout={out}\nerr={err}");
        assert_eq!(std::fs::read(proj_dir.join("project.json")).unwrap(), before_bytes, "{label}: generate without --accept must leave project.json unchanged");
        let prop = parse(&out);
        assert_eq!(prop.get("summary").and_then(|s| s.get("errors")).and_then(Value::as_int), Some(0), "{label}: expected 0 errors: {prop:?}");
        assert!(list(&prop, "diagnostics").is_empty(), "{label}: expected empty diagnostics: {prop:?}");

        let changes = list(&prop, "changes");
        let change_ids: Vec<String> = changes.iter().map(|c| text(c, "id").to_string()).collect();
        let assumptions = list(&prop, "assumptions");
        for &m in expected_proposed_mods {
            let mod_id = format!("modules/{m}");
            let mc = changes.iter().find(|c| text(c, "id") == mod_id).unwrap_or_else(|| panic!("{label}: proposal must include {mod_id}; got changes={change_ids:?}"));
            assert_eq!((text(mc, "op"), text(mc, "section"), text(mc, "entry_id"), mc.get("value")), ("set", "modules", m, Some(&Value::Bool(true))), "{label}: {mc:?}");
            assert!(
                assumptions.iter().any(|a| text(a, "key") == format!("module:{m}") && list(a, "about").iter().any(|x| x.as_str() == Some(mod_id.as_str()))),
                "{label}: proposal must carry module:{m} assumption about {mod_id}: {assumptions:?}"
            );
            // Every change belonging to package `m` must list `modules/<m>` in its `requires`.
            for c in changes.iter().filter(|c| text(c, "package") == m) {
                assert!(
                    list(c, "requires").iter().any(|r| r.as_str() == Some(mod_id.as_str())),
                    "{label}: change {} (package {m}) must require {mod_id}: {c:?}",
                    text(c, "id")
                );
            }
            if m == "world" {
                if let Some(perc) = changes.iter().find(|c| text(c, "id") == "perception/perception:attribute") {
                    assert!(
                        list(perc, "requires").iter().any(|r| r.as_str() == Some("modules/world")),
                        "{label}: perception/perception:attribute uses EDICT entity.attribute_set and must require modules/world: {perc:?}"
                    );
                }
                for g in changes.iter().filter(|c| text(c, "section") == "graphs" && json::encode(c).contains("\"core:emit\"")) {
                    assert!(
                        list(g, "requires").iter().any(|r| r.as_str() == Some("modules/world")),
                        "{label}: graph {} using core:emit must require modules/world: {g:?}",
                        text(g, "id")
                    );
                }
            }
        }
        // Modules already active before generation must not be proposed again.
        for m in ["world", "actors", "narrative"] {
            if uses(&before_doc, m) {
                assert!(!change_ids.contains(&format!("modules/{m}")), "{label}: already-active module {m} must not be proposed again");
            }
        }

        // 2. `--reject` exits 0 and leaves project.json unchanged.
        let (code, _, err) = scribe_cli(&["generate", d, "--reject", pf]);
        assert_eq!(code, Some(0), "{label}: --reject failed: {err}");
        assert_eq!(std::fs::read(proj_dir.join("project.json")).unwrap(), before_bytes, "{label}: --reject must leave project.json unchanged");

        // 3. `--accept --only` leaving each proposed module change out exits 2 with MISSING_REQUIREMENT and leaves project.json unchanged.
        for &m in expected_proposed_mods {
            let mod_id = format!("modules/{m}");
            let without_mod: Vec<&str> = change_ids.iter().map(String::as_str).filter(|id| *id != mod_id).collect();
            let only_csv = without_mod.join(",");
            let (code, _, err) = scribe_cli(&["generate", d, "--accept", pf, "--only", &only_csv]);
            assert_eq!(code, Some(2), "{label}: --accept --only leaving out {mod_id} must exit 2: {err}");
            assert!(err.contains("MISSING_REQUIREMENT") && err.contains(&mod_id), "{label}: expected MISSING_REQUIREMENT naming {mod_id}, got: {err}");
            assert_eq!(std::fs::read(proj_dir.join("project.json")).unwrap(), before_bytes, "{label}: refused --accept --only must leave project.json unchanged");
        }
        // Specifically leaving `modules/world` out when accepting `perception/perception:attribute` alone (with `modules/actors` if proposed).
        if expected_proposed_mods.contains(&"world") && change_ids.iter().any(|id| id == "perception/perception:attribute") {
            let mut subset = vec!["perception/perception:attribute"];
            if expected_proposed_mods.contains(&"actors") {
                subset.push("modules/actors");
            }
            let (code, _, err) = scribe_cli(&["generate", d, "--accept", pf, "--only", &subset.join(",")]);
            assert_eq!(code, Some(2), "{label}: accepting perception:attribute without modules/world must exit 2: {err}");
            assert!(err.contains("MISSING_REQUIREMENT") && err.contains("modules/world"), "{label}: expected MISSING_REQUIREMENT naming modules/world, got: {err}");
            assert_eq!(std::fs::read(proj_dir.join("project.json")).unwrap(), before_bytes);
        }

        // 4. Full `--accept`: exits 0, activates expected modules, and `symbols::full_vocabulary` resolves EDICT built-ins.
        let (code, out, err) = scribe_cli(&["generate", d, "--accept", pf]);
        assert_eq!(code, Some(0), "{label}: --accept must exit 0:\nout={out}\nerr={err}");
        let after_doc = parse(&std::fs::read_to_string(proj_dir.join("project.json")).unwrap());
        assert_eq!((uses(&after_doc, "world"), uses(&after_doc, "actors"), uses(&after_doc, "narrative")), expect_mods, "{label}: modules after acceptance");
        let (after_vocab, after_diags) = full_vocabulary(&after_doc);
        assert!(after_diags.iter().all(|x| x.severity != Severity::Error), "{label}: full_vocabulary errors after acceptance: {after_diags:?}");
        if expect_mods.0 {
            assert!(after_vocab.contains(SymbolKind::Event, "entity.attribute_set"), "{label}: full_vocabulary must contain entity.attribute_set after accepting modules/world");
            assert!(after_vocab.contains(SymbolKind::Action, "core:emit"), "{label}: full_vocabulary must contain core:emit after accepting modules/world");
        }

        // 5. `scribe validate` and `scribe export` succeed, and every exported package loads standalone without SCRIBE.
        let (code, out, err) = scribe_cli(&["validate", d]);
        assert_eq!(code, Some(0), "{label}: validate after acceptance failed:\nout={out}\nerr={err}");
        let (code, out, err) = scribe_cli(&["export", d]);
        assert_eq!(code, Some(0), "{label}: export after acceptance failed:\nout={out}\nerr={err}");

        let dist = proj_dir.join("dist");
        let exp_name = text(after_doc.get("project").unwrap(), "world_id");
        let world_path = dist.join(format!("{exp_name}.edictpack.json"));
        let actors_path = dist.join(format!("{exp_name}.animuspack.json"));
        let narr_path = dist.join(format!("{exp_name}.cngpack.json"));
        assert_eq!(world_path.exists(), expect_mods.0, "{label}: .edictpack.json presence");
        assert_eq!(actors_path.exists(), expect_mods.1, "{label}: .animuspack.json presence");
        assert_eq!(narr_path.exists(), expect_mods.2, "{label}: .cngpack.json presence");
        assert!(dist.join(format!("{exp_name}.symbols.json")).exists(), "{label}: .symbols.json missing");
        assert!(dist.join("blackaxiom.manifest.json").exists(), "{label}: manifest missing");

        if expect_mods.0 {
            let wp = edict::WorldPackage::from_value(&parse(&std::fs::read_to_string(&world_path).unwrap())).unwrap();
            wp.check_vocabulary(&after_vocab).unwrap_or_else(|e| panic!("{label}: EDICT check_vocabulary: {e:?}"));
            wp.instantiate(false).unwrap_or_else(|e| panic!("{label}: EDICT instantiate: {e:?}"));
        }
        if expect_mods.1 {
            let ap = animus::content::AgentPackage::from_value(&parse(&std::fs::read_to_string(&actors_path).unwrap())).unwrap();
            let issues = ap.validate();
            assert!(issues.is_empty(), "{label}: ANIMUS validate: {issues:?}");
            ap.check_vocabulary(&after_vocab).unwrap_or_else(|e| panic!("{label}: ANIMUS check_vocabulary: {e:?}"));
            ap.instantiate().unwrap_or_else(|e| panic!("{label}: ANIMUS instantiate: {e:?}"));
        }
        if expect_mods.2 {
            let cp = omen::load::content_pack(&parse(&std::fs::read_to_string(&narr_path).unwrap())).unwrap();
            cp.check_vocabulary(&after_vocab).unwrap_or_else(|e| panic!("{label}: OMEN check_vocabulary: {e:?}"));
        }
    };

    // ---- A. Built-in narrative-only templates without conflicting EDICT stubs:
    // `standalone_narrative`, `abstract_game`, `rts_campaign`, `metroidvania` (world: false, narrative: true, actors: false).
    for tpl in ["standalone_narrative", "abstract_game", "rts_campaign", "metroidvania"] {
        // A1: world+actors design via real `scribe new --template <tpl>`
        let dir_wa = root.join(format!("{tpl}-world-actors"));
        let (code, out, err) = scribe_cli(&["new", dir_wa.to_str().unwrap(), "--template", tpl]);
        assert_eq!(code, Some(0), "new {tpl}: {out}{err}");
        verify_flow(&format!("{tpl}+world_actors"), &dir_wa, &world_actors_design, &["world", "actors"], (true, true, true));

        // A2: world+narrative design (with `request` emitting `core:emit`)
        let dir_wn = root.join(format!("{tpl}-world-narrative"));
        let (code, out, err) = scribe_cli(&["new", dir_wn.to_str().unwrap(), "--template", tpl]);
        assert_eq!(code, Some(0), "new {tpl}: {out}{err}");
        verify_flow(&format!("{tpl}+world_narrative"), &dir_wn, &world_narrative_design, &["world"], (true, false, true));

        // A2b: world+narrative design WITHOUT `request` (no `core:emit` and no actors: only world sections need `modules/world`)
        let world_narr_no_req = parse(
            r#"{
  "format": "scribe.design", "format_version": 1,
  "namespace": "watch",
  "nouns": [{"name": "post", "label": "Post", "holds_resources": false}],
  "facts": [{"name": "manned", "of": "post", "type": "bool"}],
  "places": [{"name": "gate", "noun": "post", "facts": {"manned": true}}],
  "events": [{"name": "sighted", "label": "Sighted"}],
  "developments": [
    {"name": "sighting", "label": "Sighting",
     "roles": [{"name": "lookout", "noun": "post", "is": "gate"}],
     "steps": [{"name": "log_sighting", "label": "Log sighting", "when": {"event": "sighted"}, "with": ["lookout"], "outcome": "logged"}]}
  ]
}"#,
        );
        let dir_wn2 = root.join(format!("{tpl}-world-narrative-noreq"));
        let (code, out, err) = scribe_cli(&["new", dir_wn2.to_str().unwrap(), "--template", tpl]);
        assert_eq!(code, Some(0), "new {tpl}: {out}{err}");
        verify_flow(&format!("{tpl}+world_narrative_noreq"), &dir_wn2, &world_narr_no_req, &["world"], (true, false, true));

        // A3: pure actors-only design (zero world sections; only perception:attribute needs EDICT's entity.attribute_set)
        let dir_pa = root.join(format!("{tpl}-pure-actors"));
        let (code, out, err) = scribe_cli(&["new", dir_pa.to_str().unwrap(), "--template", tpl]);
        assert_eq!(code, Some(0), "new {tpl}: {out}{err}");
        let mut seeded = parse(&std::fs::read_to_string(dir_pa.join("project.json")).unwrap());
        push(&mut seeded, "entity_types", r#"{"id": "example:person", "label": "Person", "holds_resources": false, "attributes": [{"key": "ready", "type": "bool"}]}"#);
        push(&mut seeded, "predicates", r#"{"id": "ready", "type": "bool"}"#);
        push(&mut seeded, "entities", r#"{"id": "person:mara", "type": "example:person", "attrs": {"ready": false}, "balances": {}}"#);
        std::fs::write(dir_pa.join("project.json"), scribe::workspace::pretty(&seeded)).unwrap();
        verify_flow(&format!("{tpl}+pure_actors"), &dir_pa, &pure_actors_design, &["world", "actors"], (true, true, true));

        // A4: pure narrative design with `request` (zero world sections; only graph `core:emit` needs EDICT)
        let dir_pn = root.join(format!("{tpl}-pure-narr-req"));
        let (code, out, err) = scribe_cli(&["new", dir_pn.to_str().unwrap(), "--template", tpl]);
        assert_eq!(code, Some(0), "new {tpl}: {out}{err}");
        let mut seeded = parse(&std::fs::read_to_string(dir_pn.join("project.json")).unwrap());
        push(&mut seeded, "event_types", r#"{"id": "local:ping", "label": "Ping", "fields": []}"#);
        push(&mut seeded, "event_types", r#"{"id": "local:pong", "label": "Pong", "fields": []}"#);
        std::fs::write(dir_pn.join("project.json"), scribe::workspace::pretty(&seeded)).unwrap();
        verify_flow(&format!("{tpl}+pure_narr_req"), &dir_pn, &pure_narrative_request_design, &["world"], (true, false, true));
    }

    // ---- B. Actors-only project (world: false, narrative: false, actors: true).
    let actors_only_doc = parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:actors_only", "version": "0.1.0", "label": "Actors only", "world_id": "actors_only", "seed": 1, "profile": "minimal"},
  "modules": {"world": false, "narrative": false, "actors": true},
  "entity_types": [{"id": "example:person", "label": "Person", "holds_resources": false, "attributes": [{"key": "ready", "type": "bool"}]}],
  "relationship_kinds": [], "units": [], "resources": [],
  "predicates": [{"id": "ready", "type": "bool"}],
  "event_types": [],
  "entities": [{"id": "person:mara", "type": "example:person", "attrs": {"ready": false}, "balances": {}}],
  "relationships": [], "rules": [], "checks": [], "scenarios": [], "world_actions": [],
  "graphs": [], "trials": [], "needs": [], "goals": [], "actions": [], "archetypes": [], "actors": [], "actor_runs": [],
  "perception": [], "living_runs": []
}"#,
    );
    for (name, design_doc, proposed_mods, after_mods) in [
        ("actors_only+world_actors", &world_actors_design, &["world"][..], (true, true, false)),
        ("actors_only+world_narrative", &world_narrative_design, &["world", "narrative"][..], (true, true, true)),
        ("actors_only+pure_actors", &pure_actors_design, &["world"][..], (true, true, false)),
    ] {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.json"), scribe::workspace::pretty(&actors_only_doc)).unwrap();
        verify_flow(name, &d, design_doc, proposed_mods, after_mods);
    }

    // ---- C. Symbols-only project (world: false, narrative: false, actors: false).
    let symbols_only_doc = parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:symbols_only", "version": "0.1.0", "label": "Symbols only", "world_id": "symbols_only", "seed": 5, "profile": "minimal"},
  "modules": {"world": false, "narrative": false, "actors": false},
  "entity_types": [], "relationship_kinds": [], "units": [], "resources": [], "predicates": [], "event_types": [],
  "entities": [], "relationships": [], "rules": [], "checks": [], "scenarios": [], "world_actions": [],
  "graphs": [], "trials": [], "needs": [], "goals": [], "actions": [], "archetypes": [], "actors": [], "actor_runs": [],
  "perception": [], "living_runs": []
}"#,
    );
    for (name, design_doc, proposed_mods, after_mods) in [
        ("symbols_only+world_actors", &world_actors_design, &["world", "actors"][..], (true, true, false)),
        ("symbols_only+world_narrative", &world_narrative_design, &["world", "narrative"][..], (true, false, true)),
        ("symbols_only+full", &full_design, &["world", "actors", "narrative"][..], (true, true, true)),
    ] {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.json"), scribe::workspace::pretty(&symbols_only_doc)).unwrap();
        verify_flow(name, &d, design_doc, proposed_mods, after_mods);
    }
    // The accepted symbols-only full project also runs in a host Session without the generator (SC-03.T3, CG-020).
    {
        let dist = root.join("symbols_only+full").join("dist");
        let mut s = blackaxiom_host::Session::open(dist.to_str().unwrap(), "symbols_only", 5, None, &["harbour:closing".to_string()]).unwrap();
        s.set_action_route("performs").unwrap();
        for tick in 2..=5 {
            s.step_tick(tick, 1000).unwrap();
            for r in s.host_requests().as_list().unwrap().to_vec() {
                s.report_outcome(text(&r, "request_id"), true, "OK").unwrap();
            }
        }
        let locked = s.query("world", &nexus::SharedQuery::EntityAttr { entity_id: "warehouse:north".into(), key: "locked".into() }.to_value()).unwrap();
        assert_eq!(list(&locked, "items")[0].get("value"), Some(&Value::Bool(true)), "exported world+actors+narrative from symbols-only project ran without generator");
        let narrative = s.query("narrative", &Value::map([])).unwrap();
        let instance = list(&narrative, "items")[0].get("instances").and_then(Value::as_map).unwrap().values().next().cloned().unwrap();
        let obs = list(&instance, "obligations");
        assert_eq!(obs.len(), 1);
        assert_eq!((text(&obs[0], "definition_id"), text(&obs[0], "status"), text(&obs[0], "disposition")), ("harbour:report_closed", "fulfilled", "cleared"));
    }

    // ---- D. World-only project (world: true, narrative: false, actors: false): `modules/world` is already active and not re-proposed.
    let world_only_doc = parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:world_only", "version": "0.1.0", "label": "World only", "world_id": "world_only", "seed": 1, "profile": "minimal"},
  "modules": {"world": true, "narrative": false, "actors": false},
  "entity_types": [], "relationship_kinds": [], "units": [], "resources": [], "predicates": [], "event_types": [],
  "entities": [], "relationships": [], "rules": [], "checks": [], "scenarios": [], "world_actions": [],
  "graphs": [], "trials": [], "needs": [], "goals": [], "actions": [], "archetypes": [], "actors": [], "actor_runs": [],
  "perception": [], "living_runs": []
}"#,
    );
    for (name, design_doc, proposed_mods, after_mods) in [
        ("world_only+world_actors", &world_actors_design, &["actors"][..], (true, true, false)),
        ("world_only+world_narrative", &world_narrative_design, &["narrative"][..], (true, false, true)),
    ] {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.json"), scribe::workspace::pretty(&world_only_doc)).unwrap();
        verify_flow(name, &d, design_doc, proposed_mods, after_mods);
    }

    // ---- E. Built-in narrative-only templates with pre-existing EDICT built-in local stubs (`inquiry`, `settlement`):
    // turning `modules.world` on without altering existing project definitions fails EDICT/vocabulary validation
    // (`entity_types/individual`, and in `settlement` also `event_types/resource.produced`, `resource.transferred`,
    // and bare `relationship_kinds/trust`), so `scribe generate` MUST NOT emit a zero-diagnostic proposal that
    // `--accept` would refuse; it reports `INCOMPATIBLE_ASSUMPTION` (exit 1) and proposes zero changes (CG-008).
    for (tpl, expected_conflict_mention) in [("inquiry", "entity_types/individual"), ("settlement", "event_types/resource.produced")] {
        for (dname, design_doc) in [("world_actors", &world_actors_design), ("world_narrative", &world_narrative_design)] {
            let dir = root.join(format!("{tpl}-{dname}-blocked"));
            let (code, out, err) = scribe_cli(&["new", dir.to_str().unwrap(), "--template", tpl]);
            assert_eq!(code, Some(0), "new {tpl}: {out}{err}");
            let before_bytes = std::fs::read(dir.join("project.json")).unwrap();
            let design_file = dir.join("design.json");
            let prop_file = dir.join("proposal.json");
            std::fs::write(&design_file, json::encode(design_doc)).unwrap();
            let (code, out, err) = scribe_cli(&["generate", dir.to_str().unwrap(), design_file.to_str().unwrap(), "--out", prop_file.to_str().unwrap(), "--json"]);
            assert_eq!(code, Some(1), "{tpl}+{dname}: incompatible world activation must exit 1 (not 0), got out={out}\nerr={err}");
            assert_eq!(std::fs::read(dir.join("project.json")).unwrap(), before_bytes);
            let prop = parse(&out);
            let diags = list(&prop, "diagnostics");
            assert!(
                diags.iter().any(|x| text(x, "code") == "INCOMPATIBLE_ASSUMPTION" && text(x, "message").contains(expected_conflict_mention)),
                "{tpl}+{dname}: expected INCOMPATIBLE_ASSUMPTION naming {expected_conflict_mention}, got: {diags:?}"
            );
            assert!(list(&prop, "changes").is_empty(), "{tpl}+{dname}: CG-008 forbids proposing any change needing the blocked world module, got: {:?}", list(&prop, "changes"));
        }

        // Pure narrative development using only an existing event (no `request` / no world entries) still succeeds
        // cleanly on `inquiry` and `settlement` without turning on `modules.world`.
        let existing_event = if tpl == "inquiry" { "example:review_requested" } else { "sim:food_shortage" };
        let pure_narr = parse(&format!(
            r#"{{
  "format": "scribe.design", "format_version": 1,
  "namespace": "note",
  "developments": [
    {{"name": "followup", "label": "Followup",
      "steps": [{{"name": "noted", "label": "Noted", "when": {{"event": "{existing_event}"}}, "outcome": "noted"}}]}}
  ]
}}"#
        ));
        let dir_ok = root.join(format!("{tpl}-pure-narr-ok"));
        let (code, out, err) = scribe_cli(&["new", dir_ok.to_str().unwrap(), "--template", tpl]);
        assert_eq!(code, Some(0), "new {tpl}: {out}{err}");
        verify_flow(&format!("{tpl}+pure_narr_no_world"), &dir_ok, &pure_narr, &[], (false, false, true));
    }
    // On `inquiry`, an actor entry referencing `inquiry`'s own `individual` noun must not leak `archetypes` or `modules/actors`.
    {
        let dir = root.join("inquiry-actor-no-leak");
        let (code, out, err) = scribe_cli(&["new", dir.to_str().unwrap(), "--template", "inquiry"]);
        assert_eq!(code, Some(0), "{out}{err}");
        let actor_on_ind = parse(
            r#"{
  "format": "scribe.design", "format_version": 1,
  "namespace": "inq",
  "actors": [{"name": "mara", "noun": "individual", "archetype": "investigator"}]
}"#,
        );
        let df = dir.join("design.json");
        std::fs::write(&df, json::encode(&actor_on_ind)).unwrap();
        let (code, out, _) = scribe_cli(&["generate", dir.to_str().unwrap(), df.to_str().unwrap(), "--json"]);
        assert_eq!(code, Some(1), "inquiry+actor(individual) must exit 1: {out}");
        let prop = parse(&out);
        assert!(list(&prop, "changes").is_empty(), "must not leak archetypes or modules/actors: {:?}", list(&prop, "changes"));
        assert!(list(&prop, "diagnostics").iter().any(|x| text(x, "code") == "INCOMPATIBLE_ASSUMPTION" && text(x, "path") == "actors/0"), "{prop:?}");
    }
    // Once `inquiry`'s local `entity_types/individual` stub is removed (relying on EDICT's built-in `individual`),
    // both world+actors and world+narrative designs activate `modules/world`, accept cleanly, and export!
    for (dname, design_doc, mods, after_mods) in [
        ("world_actors", &world_actors_design, &["world", "actors"][..], (true, true, true)),
        ("world_narrative", &world_narrative_design, &["world"][..], (true, false, true)),
    ] {
        let dir = root.join(format!("inquiry-unstubbed-{dname}"));
        let (code, out, err) = scribe_cli(&["new", dir.to_str().unwrap(), "--template", "inquiry"]);
        assert_eq!(code, Some(0), "{out}{err}");
        let mut doc = parse(&std::fs::read_to_string(dir.join("project.json")).unwrap());
        set(&mut doc, &["entity_types"], Value::List(vec![]));
        std::fs::write(dir.join("project.json"), scribe::workspace::pretty(&doc)).unwrap();
        verify_flow(&format!("inquiry_unstubbed+{dname}"), &dir, design_doc, mods, after_mods);
    }

    // ---- F. Studio HTTP API parity on `standalone_narrative` (CG-012, CG-015, CG-018): propose, accept, undo.
    {
        let dir = root.join("studio-standalone");
        let (code, out, err) = scribe_cli(&["new", dir.to_str().unwrap(), "--template", "standalone_narrative"]);
        assert_eq!(code, Some(0), "{out}{err}");
        let mut studio = StudioState::new(Project::load(&dir).unwrap());
        let (status, proposed) = studio.handle("POST", "/api/generate/propose", &json::encode(&Value::map([("design", world_actors_design.clone())])));
        assert_eq!(status, 200, "{proposed:?}");
        assert!(list(&proposed, "changes").iter().any(|c| text(c, "id") == "modules/world"), "{proposed:?}");
        let (status, applied) = studio.handle("POST", "/api/generate/apply", &json::encode(&Value::map([("proposal", proposed), ("accept", "all".into())])));
        assert_eq!(status, 200, "{applied:?}");
        assert!(uses(&studio.project.doc, "world") && uses(&studio.project.doc, "actors"));
        let (status, _) = studio.handle("POST", "/api/undo", "{}");
        assert_eq!(status, 200);
        assert!(!uses(&studio.project.doc, "world") && !uses(&studio.project.doc, "actors"), "undo restores modules flags as one edit");
    }

    let _ = std::fs::remove_dir_all(&root);
}

