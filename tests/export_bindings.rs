//! The export carries, as data, what a host needs to route an actor's action to the world without blackaxiom-link's
//! frozen action template and bindings file (D4-2; ARCHITECTURE.md 'Decisions of the project owner'): each action
//! definition's `performs` is `{command, params}` with the authored parameter mapping verbatim and a legend of the
//! placeholders it uses, and the symbol file's `bindings` is the identity map (agent id -> world entity id).

use nexus::vocabulary::{SYMBOLS_FORMAT, SYMBOLS_FORMAT_VERSION};
use nexus::{json, Symbol, SymbolKind, Value, Vocabulary};
use scribe::workspace::{list, template, text, Project};
use std::path::{Path, PathBuf};

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-bindings-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn definition<'a>(file: &'a Value, id: &str) -> &'a Value {
    let s = list(file, "symbols").iter().find(|s| text(s, "kind") == "action" && text(s, "id") == id).unwrap_or_else(|| panic!("action {id} is in the symbol file"));
    s.get("definition").unwrap()
}

fn legend_keys(def: &Value) -> Vec<String> {
    def.get("placeholders").and_then(Value::as_map).map(|m| m.keys().map(|k| k.to_string()).collect()).unwrap_or_default()
}

/// One action whose mapping uses `{target}` and `$actor`, one that goes to a world action, one with no command; one
/// actor bound to a world individual and one without an entity.
fn fixture() -> Value {
    json::parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:bindings", "version": "0.1.0", "label": "Bindings", "world_id": "bindings", "seed": 1, "profile": "persistent_society"},
  "modules": {"world": true, "narrative": false, "actors": true},
  "entity_types": [{"id": "example:site", "label": "Site", "holds_resources": false, "attributes": [{"key": "trouble", "type": "bool"}]}],
  "relationship_kinds": [], "resources": [],
  "predicates": [{"id": "offered", "type": "bool"}, {"id": "has_slot", "type": "bool"}, {"id": "ordered_to", "type": "bool"}, {"id": "duty_done", "type": "bool"}],
  "event_types": [
    {"id": "example:trade", "label": "A trade", "fields": []},
    {"id": "example:patrol", "label": "A patrol", "fields": [{"name": "target", "kind": "entity"}]}
  ],
  "entities": [{"id": "site:north", "type": "example:site", "attrs": {"trouble": true}}],
  "society": [
    {"id": "setup:market", "command": "core:create_place", "params": {"id": "place:market", "name": "The market"}},
    {"id": "setup:ada", "command": "core:create_individual", "params": {"id": "individual:ada", "display_name": "Ada", "place": "place:market"}},
    {"id": "setup:ben", "command": "core:create_individual", "params": {"id": "individual:ben", "display_name": "Ben", "place": "place:market"}}
  ],
  "offers": [{"id": "offer:stall", "label": "Work at the stall", "place": "place:market", "action": "example:trade", "capacity": 1}],
  "relationships": [], "rules": [], "checks": [], "scenarios": [],
  "world_actions": [
    {"id": "example:trade", "label": "Trade", "command": "core:emit", "inputs": [],
     "precondition": {"op": "eq", "args": [{"lit": true}, {"lit": true}]}},
    {"id": "example:patrol", "label": "Patrol a site", "command": "core:emit", "inputs": ["target"],
     "precondition": {"op": "eq", "args": [{"attr": {"entity": {"event_field": "target"}, "key": "trouble"}}, {"lit": true}]},
     "effects": [{"type": "core:set_attr", "args": {"entity": {"event_field": "target"}, "key": "trouble", "value": {"lit": false}}}]}
  ],
  "needs": [],
  "goals": [{"id": "goal:work", "label": "Take work", "wants": {"agent.has_slot": true}, "priority_class": 10, "urgency": 100},
            {"id": "goal:obey", "label": "Do what is ordered", "wants": {"agent.duty_done": true}, "priority_class": 10, "urgency": 100}],
  "actions": [
    {"id": "action:take_work", "label": "Take work that is offered",
     "requires": {"{target}.offered": true}, "produces": {"agent.has_slot": true},
     "targets": [{"name": "target", "believed": "offered", "equals": true}],
     "performs": {"command": "core:take_offer", "params": {"offer": "{target}", "individual": "$actor"}}},
    {"id": "action:patrol", "label": "Patrol where ordered",
     "requires": {"{target}.ordered_to": true}, "produces": {"agent.duty_done": true},
     "targets": [{"name": "target", "believed": "ordered_to", "equals": true}],
     "performs": {"command": "example:patrol", "params": {"target": "{target}"}}},
    {"id": "action:rest", "label": "Rest", "produces": {"agent.duty_done": true}}
  ],
  "archetypes": [{"id": "archetype:worker", "label": "Worker", "goals": ["goal:work", "goal:obey"], "actions": ["action:take_work", "action:patrol", "action:rest"]}],
  "actors": [
    {"id": "agent:ada", "archetype": "archetype:worker", "entity": "individual:ada", "knows": {"offer:stall.offered": true}},
    {"id": "agent:bod", "archetype": "archetype:worker", "knows": {}}
  ],
  "actor_runs": []
}"#,
    )
    .unwrap()
}

#[test]
fn an_action_definition_carries_its_parameter_mapping_and_the_file_carries_the_identity_map() {
    let doc = fixture();
    let b = scribe::build(&doc);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    assert!(b.unresolved.is_empty(), "{:?}", b.unresolved);

    let dir = temp_dir("fixture");
    let files = scribe::export(&dir, &doc).expect("export succeeds");
    let sym_path = files.iter().find(|f| f.to_string_lossy().ends_with(".symbols.json")).expect("the symbol file is written");
    let file = json::parse(&std::fs::read_to_string(sym_path).unwrap()).unwrap();
    assert_eq!(file.get("format").and_then(Value::as_str), Some(SYMBOLS_FORMAT));
    assert_eq!(file.get("format_version").and_then(Value::as_int), Some(SYMBOLS_FORMAT_VERSION));

    // 1. The identity map, as data: agent id -> world entity id. An actor with no entity is not in it.
    let bindings = file.get("bindings").and_then(Value::as_map).expect("the symbol file carries bindings");
    assert_eq!(bindings.len(), 1, "{bindings:?}");
    assert_eq!(bindings.get("agent:ada").and_then(Value::as_str), Some("individual:ada"));

    // 2. The parameter mapping, verbatim: data, not a formula.
    let take = definition(&file, "action:take_work");
    let mapping = json::parse(r#"{"command": "core:take_offer", "params": {"offer": "{target}", "individual": "$actor"}}"#).unwrap();
    assert_eq!(take.get("performs"), Some(&mapping));
    // The placeholders keep their meaning as references, documented in the definition: each one this mapping uses.
    assert_eq!(legend_keys(take), vec!["$actor".to_string(), "{target}".to_string()], "{:?}", take.get("placeholders"));
    let legend = take.get("placeholders").and_then(Value::as_map).unwrap();
    assert!(legend["{target}"].as_str().unwrap().contains("parameter `target`"), "{:?}", legend);
    assert!(legend["$actor"].as_str().unwrap().contains("bindings"), "{:?}", legend);
    // A world action's mapping is carried the same way, and the legend lists only what the mapping uses.
    let patrol = definition(&file, "action:patrol");
    assert_eq!(patrol.get("performs"), Some(&json::parse(r#"{"command": "example:patrol", "params": {"target": "{target}"}}"#).unwrap()));
    assert_eq!(legend_keys(patrol), vec!["{target}".to_string()]);
    // An action with no command has no mapping and no legend.
    let rest = definition(&file, "action:rest");
    assert!(rest.get("performs").is_none(), "{rest:?}");
    assert!(rest.get("placeholders").is_none(), "{rest:?}");

    // 3. The file round-trips through NEXUS's Vocabulary: the definitions come back as written (NEXUS's reader
    //    takes no notice of the data beside the symbols), and the project's own vocabulary, the one the engines
    //    check their references against, holds the same definition.
    let mut v = Vocabulary::new();
    v.add_file(&file).expect("NEXUS loads the symbol file");
    assert_eq!(v.get(SymbolKind::Action, "action:take_work").unwrap().definition.get("performs"), Some(&mapping));
    let (project_vocab, diags) = scribe::symbols::project_vocabulary(&doc);
    assert!(diags.is_empty(), "{:?}", diags);
    assert_eq!(project_vocab.get(SymbolKind::Action, "action:take_work").unwrap().definition.get("performs"), Some(&mapping));
    // The uses of the mapping are still indexed (the offer's resource and the event types it names).
    assert!(b.vocabulary.is_empty(), "{:?}", b.vocabulary);

    // 4. The bundle carries the same symbol file and no separate bindings document: the mapping and the identity map
    //    are in the file once, and a reader that meets no `bindings` key reads them there.
    let bundle = scribe::bundle::export(&b, &doc, None).expect("bundle succeeds");
    let symbols = bundle.get("symbols").unwrap();
    assert_eq!(symbols.get("bindings"), file.get("bindings"));
    assert_eq!(definition(symbols, "action:take_work").get("performs"), Some(&mapping));
    assert!(bundle.get("bindings").is_none(), "no second copy of performs or of the identity map");
    assert_eq!(bundle.get("promotions"), Some(&Value::List(vec![])), "no promotion rule is declared here");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_alife_export_carries_the_mappings_and_the_identity_map() {
    let p = Project::load(Path::new("examples/alife")).expect("load alife");
    let b = scribe::build(&p.doc);
    assert_eq!(b.errors(), 0, "errors: {:?}", b.diagnostics());
    assert!(b.unresolved.is_empty(), "unresolved: {:?}", b.unresolved);

    let dir = temp_dir("alife");
    let files = scribe::export(&dir, &p.doc).expect("export succeeds");
    let sym_path = files.iter().find(|f| f.to_string_lossy().ends_with("alife.symbols.json")).expect("alife symbols");
    let file = json::parse(&std::fs::read_to_string(sym_path).unwrap()).unwrap();

    // Every actor that stands for a world individual is in the identity map.
    let bindings = file.get("bindings").and_then(Value::as_map).unwrap();
    assert_eq!(bindings.len(), 5, "{bindings:?}");
    for (agent, entity) in [("agent:ada", "individual:ada"), ("agent:ben", "individual:ben"), ("agent:cal", "individual:cal"), ("agent:gil", "individual:gil"), ("agent:eve", "individual:eve")] {
        assert_eq!(bindings.get(agent).and_then(Value::as_str), Some(entity), "{agent}");
    }

    // The mappings are the authored ones, verbatim.
    assert_eq!(definition(&file, "action:take_work").get("performs"), Some(&json::parse(r#"{"command": "core:take_offer", "params": {"offer": "{target}", "individual": "$actor"}}"#).unwrap()));
    assert_eq!(definition(&file, "action:trade").get("performs"), Some(&json::parse(r#"{"command": "example:trade", "params": {}}"#).unwrap()));
    assert_eq!(definition(&file, "action:patrol").get("performs"), Some(&json::parse(r#"{"command": "example:patrol", "params": {"target": "{target}"}}"#).unwrap()));
    let tell = definition(&file, "action:tell");
    assert_eq!(tell.get("performs"), Some(&json::parse(r#"{"command": "core:transmit_information", "params": {"channel": "channel:talk", "sender": "$actor", "recipient": "{hearer}", "fact": "{news}", "confidence": 900}}"#).unwrap()));
    assert_eq!(legend_keys(tell), vec!["$actor".to_string(), "{hearer}".to_string(), "{news}".to_string()]);
    assert!(legend_keys(definition(&file, "action:trade")).is_empty());

    // And the whole file still loads as a vocabulary.
    let mut v = Vocabulary::new();
    v.add_file(&file).expect("NEXUS loads the alife symbol file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_symbol_file_written_before_this_change_still_loads() {
    // Before: `performs` was the command's name alone, and the file had no `bindings`.
    let mut old = Vocabulary::new();
    old.define(Symbol::new(SymbolKind::Action, "action:take_work", "example:old", "1", json::parse(r#"{"performs": "core:take_offer"}"#).unwrap()).unwrap()).unwrap();
    let file = old.to_file("example:old", "1");
    assert!(file.get("bindings").is_none());
    let mut v = Vocabulary::new();
    v.add_file(&file).expect("an old symbol file loads");
    assert_eq!(v.get(SymbolKind::Action, "action:take_work").unwrap().definition.get("performs").and_then(Value::as_str), Some("core:take_offer"));
}

#[test]
fn the_account_placeholder_is_legended_where_a_mapping_uses_it() {
    let doc = template("stock").unwrap();
    let file = scribe::symbols::symbol_file(&doc);
    let order = definition(&file, "example:order_from_supplier");
    assert_eq!(order.get("performs").and_then(|p| p.get("params")).and_then(|p| p.get("to")).and_then(Value::as_str), Some("$account"));
    assert_eq!(legend_keys(order), vec!["$account".to_string()]);
    let legend = order.get("placeholders").and_then(Value::as_map).unwrap();
    assert!(legend["$account"].as_str().unwrap().contains("account:"), "{:?}", legend);
    // A project with no actor standing for a world entity still has the map, empty.
    let blank = template("blank").unwrap();
    let blank_file = scribe::symbols::symbol_file(&blank);
    assert_eq!(blank_file.get("bindings"), Some(&Value::Map(Default::default())));
}
