//! The world package says the world as data (EDICT 75f0e59: `initial_records`; EDICT E12.2, ED-A025; AGENTS.md
//! rule 1: a package is not a list of commands for one engine). Everything the project declares as state is
//! written as records, `setup` keeps only what only a command can say, and the records come to the world the
//! setup-only export made.

use edict::{INITIAL_COLLECTIONS, WorldPackage};
use nexus::json;
use nexus::Value;
use scribe::workspace::{template, Project};
use scribe::world::compile::SETUP_ISSUER;
use scribe::world::compile;
use std::collections::BTreeMap;

fn alife() -> Value {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join("alife");
    Project::load(&dir).unwrap().doc
}

fn stock() -> Value {
    template("stock").unwrap()
}

fn package(doc: &Value) -> WorldPackage {
    let c = compile(doc);
    assert!(c.diagnostics.iter().all(|d| d.severity != scribe::world::Severity::Error), "{:?}", c.diagnostics);
    c.package.expect("the world compiles")
}

/// The collections of the initial records with their sizes, in the order their commands run.
fn collections(p: &WorldPackage) -> Vec<(&'static str, usize)> {
    p.initial.collections().map(|c| (c, p.initial.entries(c).len())).collect()
}

/// The world's state without its command receipts: everything else EDICT hashes (entities, accounts,
/// relationships, records, counters, streams, scheduled work). The receipts are keyed by the operation id, which
/// the two forms give differently (`setup:...` under `host:package_setup`; `initial:<collection>:<key>` under
/// `host:initial_records`), so the raw `state_hash()` of the two differs by construction: EDICT's own test asserts
/// it (`tests/initial_records.rs`, "the receipts hold the command ids").
fn state_without_receipts(w: &edict::World) -> Value {
    let mut v = w.state().to_value();
    if let Value::Map(m) = &mut v {
        m.remove("receipts");
    }
    v
}

/// What happened, without the ids and correlations that name the commands: every event's type, tick, subjects
/// and payload, in a fixed order (the setup list ran the records in another order: accounts with their entities).
fn history(w: &edict::World) -> Value {
    let mut h: Vec<(String, i64, Vec<String>, Value)> =
        w.events().iter().map(|e| (e.event_type.clone(), e.tick, e.subject_ids.clone(), e.payload.clone())).collect();
    h.sort();
    Value::List(h.into_iter().map(|(t, tick, s, p)| Value::map([("type", t.into()), ("tick", tick.into()), ("subject_ids", Value::List(s.into_iter().map(Value::from).collect())), ("payload", p)])).collect())
}

fn hashes(w: &edict::World) -> (String, String) {
    (json::hash(&state_without_receipts(w)), json::hash(&history(w)))
}

/// The state and the history of the setup-only export, as `scribe export` wrote it before the records (commit
/// 0fca1f6: 13 setup commands for the A-Life example and 11 for the stock template, `setup:entity:<id>`,
/// `setup:account:<id>`, ... under `host:package_setup`), hashed without the receipts and without the event
/// ids. Pinned there, so the records are held to the world that export made.
const TODAY: [(&str, &str, &str); 2] = [
    ("example:alife", "d03b1f43eca795b4a1fb82f16cfa0984039de10cf97230887a171bb5096ad271", "1470b15b487007bab67aead87717d4792ffbec5d24b9dc58e404fdc2f39a4e83"),
    ("example:stock", "3c2654452b542a332f75757f1b724cfaac134fda6721988a550e3f3df5c63ece", "8e445101f60f53848971ed7070eec6cd9c986f5083faf2299501e4a3f7b3a5a6"),
];

fn today(doc: &Value) -> (&'static str, &'static str) {
    let id = doc.get("project").and_then(|p| p.get("id")).and_then(Value::as_str).unwrap();
    let (_, state, history) = *TODAY.iter().find(|(p, _, _)| *p == id).expect("pinned");
    (state, history)
}

// ---------------------------------------------------------------------------------------------------------
// The export writes the world as records
// ---------------------------------------------------------------------------------------------------------

/// Rule 1: the package says what exists and what is true, each record saying what it is and naming no command.
/// The A-Life example: sites, places, people, a channel, the work on offer and the hold.
#[test]
fn the_alife_export_is_records_with_nothing_in_setup() {
    let p = package(&alife());
    assert_eq!(collections(&p), [("entities", 2), ("places", 2), ("individuals", 6), ("channels", 1), ("offers", 1), ("holds", 1)]);
    assert!(p.setup.is_empty(), "nothing here only a command can say: {:?}", p.setup);
    assert_eq!(p.to_value().get("setup"), Some(&Value::List(Vec::new())));
    let v = p.to_value();
    let records = v.get("initial_records").and_then(Value::as_map).expect("an initial_records section");
    let places = records.get("places").and_then(Value::as_list).unwrap();
    assert_eq!(places[0], Value::map([("id", "place:market".into()), ("name", "The market".into())]));
    let offers = records.get("offers").and_then(Value::as_list).unwrap();
    assert_eq!(offers[0], Value::map([("id", "offer:stall".into()), ("place", "place:market".into()), ("action", "example:trade".into()), ("capacity", 1.into())]));
    let holds = records.get("holds").and_then(Value::as_list).unwrap();
    assert_eq!(
        holds[0],
        Value::map([
            ("id", "hold:captain".into()),
            ("entity", "individual:eve".into()),
            ("holder", "example:watch".into()),
            ("refuses", Value::List(vec!["core:deactivate_individual".into()])),
            ("reason", "the watch needs its captain".into()),
        ])
    );
    // No record names a command: a record is its command's parameters, nothing more.
    for (collection, entries) in records {
        assert!(INITIAL_COLLECTIONS.iter().any(|c| c.collection == *collection), "{collection}");
        for e in entries.as_list().unwrap() {
            assert!(e.get("command").is_none() && e.get("params").is_none(), "{collection}: {e:?}");
        }
    }
    // The document round-trips through the engine's loader, and the records lower to the commands a host
    // that fills the world slot itself would read.
    let text = json::encode(&p.to_value());
    let q = WorldPackage::from_value(&json::parse(&text).unwrap()).unwrap();
    assert_eq!(q.package_hash(), p.package_hash());
    assert_eq!(q.commands().len(), 2 + 2 + 6 + 1 + 1 + 1);
}

/// The stock template: holders with what they hold, and the supply relationships. An account says what it holds
/// in its `balances`, as a ledger would.
#[test]
fn the_stock_export_is_records_with_nothing_in_setup() {
    let p = package(&stock());
    assert_eq!(collections(&p), [("entities", 3), ("accounts", 3), ("relationships", 2)]);
    assert!(p.setup.is_empty(), "nothing here only a command can say: {:?}", p.setup);
    let v = p.to_value();
    let records = v.get("initial_records").and_then(Value::as_map).unwrap();
    let accounts = records.get("accounts").and_then(Value::as_list).unwrap();
    assert_eq!(
        accounts[1],
        Value::map([("id", "account:store:north".into()), ("owner", "store:north".into()), ("balances", Value::map([("example:widget", 12.into())]))])
    );
    let entities = records.get("entities").and_then(Value::as_list).unwrap();
    assert_eq!(entities[1], Value::map([("id", "store:north".into()), ("type", "example:store".into()), ("attrs", Value::map([("region", "north".into()), ("reorder_point", 5.into())]))]));
    let relationships = records.get("relationships").and_then(Value::as_list).unwrap();
    assert_eq!(relationships[0], Value::map([("id", "rel:acme_north".into()), ("kind", "example:supplies".into()), ("from", "supplier:acme".into()), ("to", "store:north".into())]));
    let text = json::encode(&p.to_value());
    let q = WorldPackage::from_value(&json::parse(&text).unwrap()).unwrap();
    assert_eq!(q.package_hash(), p.package_hash());
}

// ---------------------------------------------------------------------------------------------------------
// The same world as the setup-only export
// ---------------------------------------------------------------------------------------------------------

/// The records instantiate to the state the setup-only export made (pinned from it), and the same things
/// happened.
#[test]
fn the_records_come_to_the_world_the_setup_only_export_made() {
    for doc in [alife(), stock()] {
        let (state, history) = today(&doc);
        let p = package(&doc);
        let w = p.instantiate(false).unwrap();
        let (s, h) = hashes(&w);
        assert_eq!(s, state, "state without receipts (computed {s})");
        assert_eq!(h, history, "history (computed {h})");
        assert_eq!(w.tick(), 1);
        w.check_invariants().unwrap();
    }
}

/// Why the pins leave the receipts out: the same commands under ids and an issuer of the author's own make the
/// same world and the same history, and a different `state_hash()`, because the receipts hold the command ids.
/// A host that fills the world slot itself reads the records; one that uses EDICT runs `commands()`.
#[test]
fn the_receipts_are_the_only_difference_between_two_command_lists() {
    let p = package(&stock());
    let a = p.instantiate(false).unwrap();
    let mut setup_only = p.clone();
    setup_only.initial = edict::InitialRecords::new();
    setup_only.setup = p.commands().into_iter().enumerate().map(|(i, mut c)| {
        c.operation_id = format!("setup:{}", i + 1);
        c.issuer_id = SETUP_ISSUER.into();
        c
    }).collect();
    let b = setup_only.instantiate(false).unwrap();
    assert_ne!(a.state_hash(), b.state_hash(), "the receipts hold the command ids");
    assert_eq!(state_without_receipts(&a), state_without_receipts(&b));
    assert_eq!(history(&a), history(&b));
    let accounts = |w: &edict::World| w.state().to_value().get("accounts").cloned().expect("the state holds its accounts");
    assert_eq!(accounts(&a), accounts(&b));
    assert_eq!(a.state().records_value(), b.state().records_value());
}

// ---------------------------------------------------------------------------------------------------------
// What only a command can say
// ---------------------------------------------------------------------------------------------------------

fn with_society(society: &str) -> Value {
    let mut doc = template("blank").unwrap();
    if let Value::Map(m) = &mut doc {
        if let Some(Value::Map(p)) = m.get_mut("project") {
            p.insert("profile".into(), "persistent_society".into());
        }
        m.insert("society".into(), json::parse(society).unwrap());
    }
    doc
}

/// A record is written as data; a change made to a record after it is created, an event emitted before the first
/// tick, and a record nobody gave an id stay commands in `setup`, after the records, in the order written.
#[test]
fn what_only_a_command_can_say_stays_in_setup() {
    let c = compile(&with_society(
        r#"[
      {"id": "setup:yard", "command": "core:create_place", "params": {"id": "place:yard", "name": "The yard"}},
      {"id": "setup:cal", "command": "core:create_individual", "params": {"id": "individual:cal", "display_name": "Cal", "place": "place:yard"}},
      {"id": "setup:swear", "command": "core:set_attr", "params": {"entity": "individual:cal", "key": "sworn", "value": true}},
      {"id": "setup:shout", "command": "core:emit", "params": {"event_type": "example:opened"}},
      {"id": "setup:nameless", "command": "core:create_place", "params": {"name": "Nowhere"}}
    ]"#,
    ));
    assert!(c.diagnostics.iter().all(|d| d.severity != scribe::world::Severity::Error), "{:?}", c.diagnostics);
    assert!(c.diagnostics.iter().any(|d| d.path == "society/setup:nameless" && d.message.contains("id")), "the nameless place is said as a command: {:?}", c.diagnostics);
    let p = c.package.unwrap();
    assert_eq!(collections(&p), [("places", 1), ("individuals", 1)]);
    let setup: Vec<(&str, &str)> = p.setup.iter().map(|i| (i.operation_id.as_str(), i.action_type.as_str())).collect();
    assert_eq!(setup, [("setup:society:setup:swear", "core:set_attr"), ("setup:society:setup:shout", "core:emit"), ("setup:society:setup:nameless", "core:create_place")]);
    assert!(p.setup.iter().all(|i| i.issuer_id == SETUP_ISSUER));
    // Lowered: the records, then the commands.
    let ids: Vec<String> = p.commands().into_iter().map(|i| i.operation_id).collect();
    assert_eq!(ids, ["initial:places:place:yard", "initial:individuals:individual:cal", "setup:society:setup:swear", "setup:society:setup:shout", "setup:society:setup:nameless"]);
    let w = p.instantiate(false).unwrap();
    assert_eq!(w.state().attr("individual:cal", "sworn"), Some(Value::Bool(true)));
    assert!(w.events().iter().any(|e| e.event_type == "example:opened"));
    assert!(w.state().rec("places", "place:1").is_some(), "the nameless place got an id from the world");
}

/// Every collection EDICT lowers from is reached: each society command that says what exists or is true is
/// written as the record of its collection, in the collection's own fields, and nothing is left to `setup`.
#[test]
fn every_record_collection_is_written_from_the_society_commands() {
    let mut doc = with_society(
        r#"[
      {"id": "setup:market", "command": "core:create_place", "params": {"id": "place:market", "name": "The market"}},
      {"id": "setup:yard", "command": "core:create_place", "params": {"id": "place:yard", "name": "The yard"}},
      {"id": "setup:link", "command": "core:link_places", "params": {"from": "place:market", "to": "place:yard", "cost": 2, "bidirectional": true}},
      {"id": "setup:ada", "command": "core:create_individual", "params": {"id": "individual:ada", "display_name": "Ada", "place": "place:market"}},
      {"id": "setup:ben", "command": "core:create_individual", "params": {"id": "individual:ben", "display_name": "Ben"}},
      {"id": "setup:guild", "command": "core:create_institution", "params": {"id": "guild:1", "name": "Guild"}},
      {"id": "setup:member", "command": "core:add_member", "params": {"institution": "guild:1", "individual": "individual:ada"}},
      {"id": "setup:office", "command": "core:create_office", "params": {"id": "office:1", "institution": "guild:1", "title": "Master"}},
      {"id": "setup:appoint", "command": "core:appoint", "params": {"office": "office:1", "individual": "individual:ada"}},
      {"id": "setup:trust", "command": "core:define_dimension", "params": {"name": "trust", "initial": 500}},
      {"id": "setup:trust_ben", "command": "core:set_dimension", "params": {"from": "individual:ben", "to": "individual:ada", "dimension": "trust", "value": 700}},
      {"id": "setup:inspected", "command": "core:define_fact", "params": {"predicate": "inspected", "cardinality": "one", "kind": "current"}},
      {"id": "setup:fact", "command": "core:assert_fact", "params": {"id": "fact:1", "subject": "place:market", "predicate": "inspected", "value": true}},
      {"id": "setup:belief", "command": "core:set_belief", "params": {"holder": "individual:ben", "fact": "fact:1", "confidence": 700}},
      {"id": "setup:goal", "command": "core:set_goal", "params": {"individual": "individual:ada", "name": "stocked"}},
      {"id": "setup:debt", "command": "core:create_commitment", "params": {"id": "commitment:1", "debtor": "individual:ada", "creditor": "individual:ben", "resource": "example:coin", "quantity": 1, "status": "accepted"}},
      {"id": "setup:grant", "command": "core:grant_authority", "params": {"id": "grant:1", "subject": "individual:ada", "action": "core:emit", "effect": "allow"}},
      {"id": "setup:talk", "command": "core:create_channel", "params": {"id": "channel:talk", "delay": 1, "reliability": 800}},
      {"id": "setup:task", "command": "core:create_external_task", "params": {"id": "task:1", "kind": "delivery"}}
    ]"#,
    );
    if let Value::Map(m) = &mut doc {
        m.insert("resources".into(), json::parse(r#"[{"id": "example:coin", "unit": "coin"}]"#).unwrap());
    }
    let p = package(&doc);
    assert!(p.setup.is_empty(), "{:?}", p.setup);
    let listed: Vec<(&str, usize)> = INITIAL_COLLECTIONS.iter().filter_map(|c| (!p.initial.entries(c.collection).is_empty()).then_some((c.collection, p.initial.entries(c.collection).len()))).collect();
    assert_eq!(
        listed,
        [
            ("places", 2),
            ("place_links", 1),
            ("individuals", 2),
            ("institutions", 1),
            ("memberships", 1),
            ("offices", 1),
            ("appointments", 1),
            ("dimensions", 1),
            ("relationship_dimensions", 1),
            ("fact_definitions", 1),
            ("facts", 1),
            ("beliefs", 1),
            ("goals", 1),
            ("commitments", 1),
            ("authority_grants", 1),
            ("channels", 1),
            ("external_tasks", 1),
        ]
    );
    // A commitment's `status` is part of its record: the engine brings it about after proposing it.
    let w = p.instantiate(false).unwrap();
    assert_eq!(w.state().rec("commitments", "commitment:1").and_then(|c| c.get("status")), Some(&Value::from("accepted")));
    assert_eq!(w.state().rec("offices", "office:1").and_then(|o| o.get("holder")), Some(&Value::from("individual:ada")));
}

/// A record written twice is refused where the second is written, and one the world refuses is reported on its
/// entry with the world's reason.
#[test]
fn a_record_written_twice_or_refused_is_reported_on_its_entry() {
    let c = compile(&with_society(
        r#"[
      {"id": "setup:yard", "command": "core:create_place", "params": {"id": "place:yard", "name": "The yard"}},
      {"id": "setup:yard_again", "command": "core:create_place", "params": {"id": "place:yard", "name": "The yard again"}}
    ]"#,
    ));
    assert!(c.diagnostics.iter().any(|d| d.path == "society/setup:yard_again" && d.message.contains("place:yard") && d.severity == scribe::world::Severity::Error), "{:?}", c.diagnostics);
    assert!(c.package.is_none());
    let c = compile(&with_society(
        r#"[{"id": "setup:ghost", "command": "core:appoint", "params": {"office": "office:none", "individual": "individual:none"}}]"#,
    ));
    assert!(c.diagnostics.iter().any(|d| d.path == "society/setup:ghost" && d.source == "runtime" && d.message.contains("initial:appointments:office:none:individual:none")), "{:?}", c.diagnostics);
}

/// An opening balance the records cannot say (negative, or not a whole number) is still refused on the balance.
#[test]
fn a_bad_opening_balance_is_reported_on_the_balance() {
    let mut doc = stock();
    if let Value::Map(m) = &mut doc {
        if let Some(Value::List(entities)) = m.get_mut("entities") {
            if let Some(Value::Map(e)) = entities.get_mut(1) {
                e.insert("balances".into(), Value::Map(BTreeMap::from([("example:widget".into(), (-1).into())]).into()));
            }
        }
    }
    let c = compile(&doc);
    assert!(c.diagnostics.iter().any(|d| d.path == "entities/store:north/balances/example:widget" && d.severity == scribe::world::Severity::Error), "{:?}", c.diagnostics);
}

/// A world with no records yet writes an empty `setup` and no `initial_records` section: a package written
/// before the records keeps its shape.
#[test]
fn a_world_with_nothing_to_declare_writes_no_records() {
    let p = package(&template("blank").unwrap());
    assert!(p.initial.is_empty());
    assert!(p.setup.is_empty());
    assert!(p.to_value().get("initial_records").is_none());
}

/// The records name shared symbols where each is written, and the project's vocabulary covers them: the
/// records' references are at `initial_records/<collection>/<key>`.
#[test]
fn the_records_name_shared_symbols_and_the_vocabulary_covers_them() {
    let doc = alife();
    let p = package(&doc);
    let refs = p.references();
    let named = |kind: nexus::SymbolKind, id: &str| -> Vec<String> { refs.iter().filter(|r| r.kind == kind && r.id == id).map(|r| r.at.clone()).collect() };
    use nexus::SymbolKind::*;
    assert_eq!(named(EntityType, "example:site"), ["initial_records/entities/site:north", "initial_records/entities/site:south"]);
    // The attribute is named by the patrol action as well as by the sites' records.
    assert_eq!(named(Attribute, "trouble"), ["actions/example:patrol", "initial_records/entities/site:north", "initial_records/entities/site:south"]);
    assert_eq!(named(Action, "example:trade"), ["actions/example:trade", "initial_records/offers/offer:stall"]);
    assert_eq!(named(Action, "core:deactivate_individual"), ["initial_records/holds/hold:captain"]);
    for r in refs.iter().filter(|r| r.at.starts_with("initial_records/")) {
        let collection = r.at.split('/').nth(1).unwrap();
        assert!(INITIAL_COLLECTIONS.iter().any(|c| c.collection == collection), "{}", r.at);
    }
    let (vocab, diags) = scribe::symbols::full_vocabulary(&doc);
    assert!(diags.is_empty(), "{:?}", diags);
    assert!(vocab.check(&refs).is_empty(), "{:?}", vocab.check(&refs));
}
