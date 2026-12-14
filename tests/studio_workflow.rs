//! The world (EDICT) authoring workflow, end to end and without the studio page:
//! define a nonspatial resource model, commit a valid transfer, refuse an invalid one, inspect the journal,
//! export the package, and load it with the runtime alone.

use scribe::workspace::{list, template, text, Project};
use scribe::studio::StudioState;
use scribe::world::{compile, Severity};
use edict::WorldPackage;
use nexus::{json, Value};
use std::path::PathBuf;

fn stock() -> Value {
    template("stock").unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Replaces the value at `path` (map keys, or list positions as numbers) inside a document.
fn set(doc: &mut Value, path: &[&str], value: Value) {
    let mut cur = doc;
    for (i, key) in path.iter().enumerate() {
        let last = i + 1 == path.len();
        cur = match cur {
            Value::Map(m) => {
                if last {
                    m.insert(key.to_string(), value);
                    return;
                }
                m.get_mut(*key).unwrap_or_else(|| panic!("no key {key}"))
            }
            Value::List(l) => {
                let n: usize = key.parse().unwrap();
                if last {
                    l[n] = value;
                    return;
                }
                &mut l[n]
            }
            _ => panic!("cannot descend into {key}"),
        };
    }
}

fn run_first(doc: &Value) -> Value {
    let c = compile(doc);
    let pkg = c.package.as_ref().unwrap_or_else(|| panic!("{:?}", c.diagnostics));
    scribe::world::run::run(pkg, doc, &list(doc, "scenarios")[0]).unwrap()
}

fn tick(report: &Value, n: usize) -> &Value {
    &list(report, "ticks")[n - 1]
}

#[test]
fn stock_model_runs_a_valid_and_a_refused_transfer_and_explains_both() {
    let doc = stock();
    let c = compile(&doc);
    assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
    assert_eq!(c.rule_order, vec!["example:flag_low_stock", "example:restock"]);
    let report = run_first(&doc);
    assert_eq!(report.get("ok"), Some(&Value::Bool(true)));

    // Tick 1 is the package's own initial state, executed by the runtime.
    // Three entities, three opening balances, four attributes, two relationships.
    assert_eq!(list(tick(&report, 1), "changes").len(), 3 + 3 + 4 + 2);

    // Tick 2: a plain accepted transfer. No rule fires because the source stays at 8.
    let t2 = tick(&report, 2);
    assert_eq!(text(&list(t2, "commands")[0], "status"), "completed");
    assert_eq!(text(&list(t2, "rules")[0], "outcome"), "condition_false");

    // Tick 3: the transfer leaves 3, the first rule signals it, the second rule restocks. Each event names its cause.
    let t3 = tick(&report, 3);
    let events = list(t3, "events");
    let types: Vec<&str> = events.iter().map(|e| text(e, "type")).collect();
    assert_eq!(types, vec!["resource.transferred", "example:low_stock", "resource.transferred", "example:restocked"]);
    assert_eq!(text(&events[0], "command"), "scenario:transfers:step:2");
    assert_eq!(text(&events[1], "rule"), "example:flag_low_stock");
    assert_eq!(text(&events[2], "rule"), "example:restock");
    assert_eq!(list(&events[2], "causes")[0], *events[1].get("id").unwrap());
    let north = list(t3, "changes").iter().find(|c| text(c, "account") == "account:store:north").unwrap();
    assert_eq!((north.get("before"), north.get("after")), (Some(&Value::Int(8)), Some(&Value::Int(13))));

    // Tick 4: refused by the runtime, with its reason; nothing changed and nothing was journalled.
    let t4 = tick(&report, 4);
    let refused = &list(t4, "commands")[0];
    assert_eq!((text(refused, "status"), text(refused, "code")), ("failed", "INSUFFICIENT_RESOURCE"));
    assert!(text(refused, "message").contains("needs 50"));
    assert!(list(t4, "events").is_empty() && list(t4, "changes").is_empty());

    for t in list(&report, "ticks") {
        assert_eq!(t.get("invariants").and_then(|i| i.get("ok")), Some(&Value::Bool(true)));
        assert!(list(t, "checks").iter().all(|c| text(c, "result") == "pass"));
        assert!(list(t, "conservation").iter().all(|c| c.get("ok") == Some(&Value::Bool(true))));
    }
}

#[test]
fn an_unmet_expectation_or_a_broken_check_fails_the_run() {
    let mut doc = stock();
    set(&mut doc, &["scenarios", "0", "steps", "2", "expect"], "completed".into());
    let report = run_first(&doc);
    assert_eq!(report.get("ok"), Some(&Value::Bool(false)));
    assert_eq!(list(report.get("summary").unwrap(), "expectations_failed"), &[Value::from("step:3")]);

    // A step that consumes stock breaks the author's "total stays at 115" check, though the engine stays healthy.
    let mut doc = stock();
    set(&mut doc, &["scenarios", "0", "steps", "2", "command"], "core:consume".into());
    set(
        &mut doc,
        &["scenarios", "0", "steps", "2", "params"],
        Value::map([("account", "account:store:south".into()), ("resource", "example:widget".into()), ("quantity", 1.into())]),
    );
    set(&mut doc, &["scenarios", "0", "steps", "2", "expect"], "completed".into());
    set(&mut doc, &["scenarios", "0", "steps", "2", "expect_code"], "".into());
    let report = run_first(&doc);
    let summary = report.get("summary").unwrap();
    assert_eq!(list(summary, "checks_failed"), &[Value::from("check:total_conserved")]);
    assert_eq!(summary.get("engine_healthy"), Some(&Value::Bool(true)));
    assert_eq!(report.get("ok"), Some(&Value::Bool(false)));
}

#[test]
fn exported_package_loads_with_the_runtime_alone() {
    let dir = temp_dir("export");
    let p = Project::create(&dir, "stock").unwrap();
    let files = scribe::export(&p.dir, &p.doc).unwrap();
    // From here on only `edict` and `nexus` are used: no authoring code takes part in loading.
    let raw = std::fs::read_to_string(&files[0]).unwrap();
    let pkg = WorldPackage::from_value(&json::parse(&raw).unwrap()).unwrap();
    let w = pkg.instantiate(false).unwrap();
    assert_eq!(w.state().accounts["account:store:north"].balance("example:widget"), 12);
    assert_eq!(w.state().relationships.len(), 2);
    assert_eq!(pkg.package_hash(), compile(&p.doc).package.unwrap().package_hash());
    let symbols = json::parse(&std::fs::read_to_string(&files[1]).unwrap()).unwrap();
    assert_eq!(symbols.get("format_version").and_then(Value::as_int), Some(2));
    let kinds: Vec<&str> = list(&symbols, "symbols").iter().map(|s| text(s, "kind")).collect();
    for expected in ["entity_type", "attribute", "resource", "unit", "relationship", "predicate", "action", "event", "capability"] {
        assert!(kinds.contains(&expected), "expected kind {expected} in {kinds:?}");
    }
    assert!(list(&symbols, "symbols").iter().all(|s| text(s, "owner") == "example:stock"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn layout_and_labels_never_change_the_package() {
    let dir = temp_dir("layout");
    let mut studio = StudioState::new(Project::create(&dir, "stock").unwrap());
    let hash = |s: &StudioState| s.state_json().get("package_hash").cloned().unwrap();
    let before = hash(&studio);
    let (status, _) = studio.handle("POST", "/api/layout", r#"{"layout":{"structure":{"example:store":[400,120]}}}"#);
    assert_eq!(status, 200);
    assert_eq!(hash(&studio), before);
    assert!(dir.join("layout.json").exists());
    // A display label on a rule is authoring metadata, not part of the rule the runtime loads.
    let mut doc = studio.project.doc.clone();
    set(&mut doc, &["rules", "0", "label"], "Renamed for readers".into());
    let body = json::encode(&Value::map([("doc", doc)]));
    assert_eq!(studio.handle("POST", "/api/doc", &body).0, 200);
    assert_eq!(hash(&studio), before);
    // A semantic edit does change it, and undo restores both the document on disk and the hash.
    let mut doc = studio.project.doc.clone();
    set(&mut doc, &["entities", "1", "balances", "example:widget"], 20.into());
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    assert_ne!(hash(&studio), before);
    studio.handle("POST", "/api/undo", "");
    assert_eq!(hash(&studio), before);
    assert_eq!(Project::load(&dir).unwrap().doc, studio.project.doc);
    let _ = std::fs::remove_dir_all(&dir);
}

fn errors_at(doc: &Value) -> Vec<(String, &'static str)> {
    compile(doc).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).map(|d| (d.path, d.source)).collect()
}

#[test]
fn diagnostics_point_at_the_definition_and_say_who_objected() {
    // The runtime rejects an unknown effect type.
    let mut doc = stock();
    set(&mut doc, &["rules", "1", "effects", "0", "type"], "core:teleport".into());
    assert_eq!(errors_at(&doc), vec![("rules/example:restock".to_string(), "runtime")]);

    // The runtime would read an undefined resource's balance as 0; the editor refuses to let that through.
    let mut doc = stock();
    set(
        &mut doc,
        &["checks", "0", "expr"],
        json::parse(r#"{"op":"ge","args":[{"balance":{"account":"account:store:north","resource":"example:gadget"}},0]}"#).unwrap(),
    );
    assert_eq!(errors_at(&doc), vec![("checks/check:total_conserved/expr".to_string(), "editor")]);

    // An opening balance on a type that holds nothing, and a relationship between the wrong types.
    let mut doc = stock();
    set(&mut doc, &["entity_types", "1", "holds_resources"], false.into());
    set(&mut doc, &["relationships", "0", "to"], "supplier:acme".into());
    let errs = errors_at(&doc);
    assert!(errs.contains(&("entities/supplier:acme/balances".to_string(), "editor")), "{errs:?}");
    assert!(errs.contains(&("relationships/rel:acme_north/to".to_string(), "editor")), "{errs:?}");
    assert!(compile(&doc).package.is_none());

    // Drafts with unresolved references are kept, reported as warnings where they are used, and still compile.
    let mut doc = stock();
    set(&mut doc, &["rules", "1", "trigger"], "example:not_declared_yet".into());
    let c = compile(&doc);
    assert!(c.package.is_some());
    assert!(c.diagnostics.iter().any(|d| d.severity == Severity::Warning && d.path == "rules/example:restock/trigger"));
}

#[test]
fn blank_template_is_a_valid_empty_world() {
    let doc = template("blank").unwrap();
    let c = compile(&doc);
    assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
    assert_eq!(c.package.unwrap().instantiate(false).unwrap().tick(), 1);
}

// ------------------------------------------------------------------------------- one project, two views

fn diag_paths(doc: &Value) -> Vec<String> {
    scribe::build(doc).diagnostics().into_iter().map(|d| d.path).collect()
}

/// The stock template's obligation says what its deadline does (OMEN 17: "An expired deadline shall trigger
/// escalation or a declared disposition"), so the template draws no finding. Without that declaration, OMEN gives
/// its `NOTHING_DECLARED` warning from its compiler and from its content validation alike, and the author sees it
/// once, at the obligation, with its code (guidance UX-009: "Show validation errors at the relevant definition and
/// field").
#[test]
fn an_obligation_whose_deadline_does_nothing_is_reported_once_at_the_obligation() {
    let doc = stock();
    let ob = &list(&list(&doc, "graphs")[0], "obligations")[0];
    assert_eq!(ob.get("deadline_disposition"), Some(&json::parse(r#"{"disposition": "escalated", "status": "broken"}"#).unwrap()));
    assert!(scribe::build(&doc).diagnostics().is_empty(), "{:?}", scribe::build(&doc).diagnostics());

    let mut doc = stock();
    if let Value::Map(m) = &mut doc {
        if let Some(Value::List(graphs)) = m.get_mut("graphs") {
            if let Value::Map(g) = &mut graphs[0] {
                if let Some(Value::List(obs)) = g.get_mut("obligations") {
                    if let Value::Map(o) = &mut obs[0] {
                        o.remove("deadline_disposition");
                    }
                }
            }
        }
    }
    let found = scribe::build(&doc).diagnostics();
    assert_eq!(found.len(), 1, "one finding, reported once: {found:?}");
    assert_eq!(found[0].path, "graphs/example:supply_incident/obligations/example:restock_due");
    assert_eq!((found[0].severity, found[0].source), (Severity::Warning, "runtime"));
    assert!(found[0].message.starts_with("NOTHING_DECLARED: obligation example:restock_due: its deadline (5 ticks after it opens)"), "{}", found[0].message);
}

#[test]
fn a_symbol_defined_once_is_used_from_both_views() {
    let doc = stock();
    assert!(diag_paths(&doc).is_empty(), "{:?}", scribe::build(&doc).diagnostics());
    let index = scribe::symbols::index(&doc);
    let low = list(&index, "defined").iter().find(|s| text(s, "id") == "example:low_stock").unwrap();
    let used: Vec<(&str, &str)> = list(low, "used_by").iter().map(|u| (text(u, "view"), text(u, "path"))).collect();
    assert!(used.contains(&("world", "rules/example:flag_low_stock")), "{used:?}");
    assert!(used.contains(&("world", "rules/example:restock")), "{used:?}");
    assert!(used.contains(&("narrative", "graphs/example:supply_incident/nodes/example:shortage_noticed")), "{used:?}");
    assert!(list(&index, "undeclared").is_empty());

    // Removing the definition is reported where each view uses it; nothing is silently kept in one view.
    let mut doc = stock();
    set(&mut doc, &["event_types"], Value::List(vec![]));
    let paths = diag_paths(&doc);
    assert!(paths.contains(&"graphs/example:supply_incident/nodes/example:shortage_noticed".to_string()), "{paths:?}");
    assert!(paths.iter().any(|p| p.starts_with("rules/example:restock")), "{paths:?}");
    let undeclared = scribe::symbols::index(&doc);
    let views: Vec<&str> = list(&undeclared, "undeclared").iter().map(|u| text(u, "view")).collect();
    assert!(views.contains(&"world") && views.contains(&"narrative"), "{views:?}");
}

#[test]
fn a_narrative_trial_follows_the_events_of_a_world_scenario() {
    let doc = stock();
    let b = scribe::build(&doc);
    let world = b.world.as_ref().unwrap().package.as_ref().unwrap();
    let narrative = b.narrative.as_ref().unwrap().package.as_ref().unwrap();
    let report = scribe::narrative::run(narrative, &doc, &list(&doc, "trials")[0], Some(world)).unwrap();
    let summary = report.get("summary").unwrap();
    assert_eq!(text(summary, "instance_status"), "resolved");
    assert_eq!(summary.get("obligations_open"), Some(&Value::Int(0)));
    let ticks = list(&report, "ticks");
    // Before the world signals low stock the first beat is blocked, and the runtime says which condition blocks it.
    let before = list(&ticks[2], "nodes").iter().find(|n| text(n, "node") == "example:shortage_noticed").unwrap();
    assert_eq!(text(before, "status"), "blocked");
    assert!(!list(before, "leaves").is_empty());
    // At tick 3 the world emits low_stock and restocked; both beats occur, in order.
    let origins: Vec<&str> = list(&ticks[3], "events").iter().map(|e| text(e, "origin")).collect();
    assert!(!origins.is_empty() && origins.iter().all(|o| *o == "world"));
    let occurred: Vec<&str> = list(&ticks[3], "occurred").iter().map(|o| text(o, "node")).collect();
    assert_eq!(occurred, vec!["example:shortage_noticed", "example:restock_confirmed"]);

    // Without the restock rule the obligation stays open: the narrative depends on what the world really does.
    let mut doc = stock();
    let rules = vec![list(&doc, "rules")[0].clone()];
    set(&mut doc, &["rules"], Value::List(rules));
    let b = scribe::build(&doc);
    let report = scribe::narrative::run(
        b.narrative.as_ref().unwrap().package.as_ref().unwrap(),
        &doc,
        &list(&doc, "trials")[0],
        b.world.as_ref().unwrap().package.as_ref(),
    )
    .unwrap();
    assert_eq!(report.get("summary").unwrap().get("obligations_open"), Some(&Value::Int(1)));
}

#[test]
fn a_project_that_uses_one_module_needs_nothing_from_the_other() {
    // Narrative only: no world is compiled, and the export holds the narrative package alone.
    let dir = temp_dir("narrative-only");
    let p = Project::create(&dir, "settlement").unwrap();
    let b = scribe::build(&p.doc);
    assert!(b.world.is_none());
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let files = scribe::export(&p.dir, &p.doc).unwrap();
    assert!(b.actors.is_none());
    assert_eq!(files.len(), 5, "readable narrative pack, binary package, the project's NEXUS symbol file, its manifest and its lock");
    assert!(files[3].ends_with(scribe::imports::MANIFEST_FILE) && files[4].ends_with(scribe::imports::LOCK_FILE), "{files:?}");
    let cngb = files.iter().find(|f| f.to_string_lossy().ends_with(".cngb")).unwrap();
    scribe::PortablePackage::decode_binary(&std::fs::read(cngb).unwrap()).unwrap();
    // The readable pack is the baseline (SCRIBE §17): OMEN loads it with no editor code, and so can a host.
    let readable = files.iter().find(|f| f.to_string_lossy().ends_with(".cngpack.json")).unwrap();
    let pack = omen::load::content_pack(&json::parse(&std::fs::read_to_string(readable).unwrap()).unwrap()).unwrap();
    assert!(!pack.graphs.is_empty(), "the readable pack holds the project's graphs");
    let sym = files.iter().find(|f| f.to_string_lossy().ends_with(".symbols.json")).unwrap();
    let mut v = nexus::Vocabulary::new();
    v.add_file(&json::parse(&std::fs::read_to_string(sym).unwrap()).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // World only: the same stock world with the narrative module turned off and its content removed.
    let mut doc = stock();
    set(&mut doc, &["modules", "narrative"], false.into());
    set(&mut doc, &["graphs"], Value::List(vec![]));
    set(&mut doc, &["trials"], Value::List(vec![]));
    let b = scribe::build(&doc);
    set(&mut doc, &["modules", "actors"], false.into());
    let b = scribe::build(&doc);
    assert!(b.narrative.is_none() && b.actors.is_none() && b.errors() == 0);
    assert_eq!(b.world.unwrap().package.unwrap().package_hash(), compile(&stock()).package.unwrap().package_hash());
}

#[test]
fn every_template_opens_without_errors() {
    for name in scribe::workspace::TEMPLATES {
        let doc = template(name).unwrap();
        let b = scribe::build(&doc);
        assert_eq!(b.errors(), 0, "{name}: {:?}", b.diagnostics());
    }
}

#[test]
fn studio_runs_trials_and_reachability_and_keeps_labels_out_of_the_narrative_package() {
    let dir = temp_dir("studio-narrative");
    let mut studio = StudioState::new(Project::create(&dir, "stock").unwrap());
    let hash = |s: &StudioState| s.state_json().get("narrative_hash").cloned().unwrap();
    let before = hash(&studio);
    let mut doc = studio.project.doc.clone();
    set(&mut doc, &["graphs", "0", "nodes", "0", "label"], "Renamed for readers".into());
    assert_eq!(studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)]))).0, 200);
    assert_eq!(hash(&studio), before);
    let (status, report) = studio.handle("POST", "/api/trial", r#"{"trial_id":"trial:incident"}"#);
    assert_eq!(status, 200, "{report:?}");
    assert_eq!(text(report.get("summary").unwrap(), "instance_status"), "resolved");
    let (status, reach) = studio.handle("POST", "/api/reach", r#"{"graph_id":"example:supply_incident","node_id":"example:restock_confirmed"}"#);
    assert_eq!(status, 200, "{reach:?}");
    assert_eq!(text(&reach, "classification"), "WitnessedReachable");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------ actors (ANIMUS)

fn actors_run(doc: &Value) -> Value {
    let b = scribe::build(doc);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let pkg = b.actors.as_ref().unwrap().package.as_ref().unwrap();
    scribe::actors::run(pkg, doc, &list(doc, "actor_runs")[0], b.world.as_ref().and_then(|w| w.package.as_ref())).unwrap()
}

fn actor<'a>(report: &'a Value, tick: usize, id: &str) -> &'a Value {
    list(&list(report, "ticks")[tick - 1], "actors").iter().find(|a| text(a, "id") == id).unwrap()
}

fn kinds(actor: &Value) -> Vec<String> {
    list(actor, "events").iter().map(|e| format!("{} {}", text(e, "kind"), if text(e, "kind") == "goal" { text(e, "goal") } else { text(e, "action") }).trim().to_string()).collect()
}

#[test]
fn actors_plan_from_what_each_one_believes_and_act_on_the_real_world() {
    let doc = stock();
    let report = actors_run(&doc);

    // Tick 1: pressure is 270, below the goal's trigger. Nobody wants anything yet.
    let north = actor(&report, 1, "manager:north");
    assert_eq!(north.get("goal"), Some(&Value::Null));
    assert_eq!(list(north, "goals")[0].get("eligible"), Some(&Value::Bool(false)));

    // Tick 2: both cross the trigger. Only north was told the supplier is unreachable, so the two plan differently.
    let (north, south) = (actor(&report, 2, "manager:north"), actor(&report, 2, "manager:south"));
    assert_eq!(kinds(north), vec!["goal example:keep_shelves_stocked", "plan", "started example:borrow_from_sister_store"]);
    assert_eq!(kinds(south), vec!["goal example:keep_shelves_stocked", "plan", "started example:order_from_supplier"]);
    assert_eq!(list(north, "learned")[0].get("after"), Some(&Value::Bool(false)));
    assert_eq!(list(south.get("plan").unwrap(), "steps").len(), 2);

    // Tick 3: south's order is a real transfer on the EDICT world, and it completed.
    let world = &list(&list(&report, "ticks")[2], "world")[0];
    assert_eq!((text(world, "actor"), text(world, "command"), text(world, "status")), ("manager:south", "core:transfer", "completed"));
    assert_eq!(kinds(actor(&report, 3, "manager:south"))[0], "finished example:order_from_supplier");

    // Tick 4: shelving satisfies the need, so the pressure drops by 300 from where it had risen to.
    let south = actor(&report, 4, "manager:south");
    assert_eq!(south.get("needs").unwrap().get("example:restock_pressure"), Some(&Value::Int(240 + 4 * 30 - 300)));
    let summary = report.get("summary").unwrap();
    assert_eq!((summary.get("actions_finished"), summary.get("actions_failed")), (Some(&Value::Int(3)), Some(&Value::Int(0))));
}

#[test]
fn a_world_refusal_or_a_missing_belief_is_explained_to_the_author() {
    // The supplier has nothing to send: the world refuses the transfer, the action fails, and the actor replans.
    let mut doc = stock();
    set(&mut doc, &["entities", "0", "balances", "example:widget"], 0.into());
    set(&mut doc, &["checks"], Value::List(vec![]));
    let report = actors_run(&doc);
    let south = actor(&report, 3, "manager:south");
    let failed = &list(south, "events")[0];
    assert_eq!(text(failed, "kind"), "failed");
    assert!(text(failed, "reason").contains("INSUFFICIENT_RESOURCE"), "{failed:?}");

    // Nobody believes a way to restock exists: the kernel has no plan, and the report says which facts are missing.
    let mut doc = stock();
    for i in ["0", "1"] {
        set(&mut doc, &["actors", i, "knows"], Value::map([("supplier.reachable", false.into()), ("sister.has_spare", false.into())]));
    }
    let report = actors_run(&doc);
    let north = actor(&report, 2, "manager:north");
    let blocked = north.get("blocked").unwrap();
    assert!(text(blocked, "verdict").starts_with("no sequence"), "{blocked:?}");
    let missing = &list(blocked, "missing")[0];
    assert_eq!(text(missing, "fact"), "store.stocked");
    let ways: Vec<&str> = list(missing, "ways").iter().map(|w| text(w, "action")).collect();
    assert_eq!(ways, vec!["example:shelve_delivery", "example:borrow_from_sister_store"]);
    assert!(kinds(north).iter().all(|k| !k.starts_with("started")));
}

#[test]
fn actor_problems_point_at_the_definition_and_exports_load_with_animus_alone() {
    let paths = |doc: &Value| -> Vec<(String, &'static str)> { scribe::build(doc).diagnostics().into_iter().map(|d| (d.path, d.source)).collect() };
    // The runtime reports a goal whose trigger is not a need, in the document's own terms.
    let mut doc = stock();
    set(&mut doc, &["goals", "0", "need"], "example:boredom".into());
    assert_eq!(paths(&doc), vec![("goals/example:keep_shelves_stocked/need".to_string(), "runtime")]);
    // The editor reports what the runtime has no notion of: a missing archetype and an unknown world command.
    let mut doc = stock();
    set(&mut doc, &["actors", "0", "archetype"], "example:nobody".into());
    set(&mut doc, &["actions", "0", "performs", "command"], "core:teleport".into());
    let found = paths(&doc);
    assert!(found.contains(&("actors/manager:north".to_string(), "editor")), "{found:?}");
    assert!(found.contains(&("actions/example:order_from_supplier/performs".to_string(), "editor")), "{found:?}");

    // Shared symbols list the actors' uses beside the other views'.
    let index = scribe::symbols::index(&stock());
    let store = list(&index, "defined").iter().find(|s| text(s, "id") == "example:store").unwrap();
    assert!(list(store, "used_by").iter().any(|u| text(u, "view") == "actors" && text(u, "path") == "archetypes/example:store_manager"));

    let dir = temp_dir("actors-export");
    let p = Project::create(&dir, "stock").unwrap();
    let files = scribe::export(&p.dir, &p.doc).unwrap();
    let pack = files.iter().find(|f| f.to_string_lossy().ends_with(".animuspack.json")).unwrap();
    // From here only `animus` is used.
    let pkg = animus::AgentPackage::from_value(&json::parse(&std::fs::read_to_string(pack).unwrap()).unwrap()).unwrap();
    let mut kernel = pkg.instantiate().unwrap();
    kernel.step(2, 1000).unwrap();
    assert_eq!(kernel.plans["manager:south"].steps, vec!["example:order_from_supplier", "example:shelve_delivery"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn studio_runs_the_cast() {
    let dir = temp_dir("studio-actors");
    let mut studio = StudioState::new(Project::create(&dir, "stock").unwrap());
    assert!(studio.state_json().get("actors_hash").unwrap().as_str().is_some());
    let (status, report) = studio.handle("POST", "/api/actors_run", r#"{"run_id":"run:supplier_outage"}"#);
    assert_eq!(status, 200, "{report:?}");
    assert_eq!(list(&report, "ticks").len(), 6);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A section with no form in the page is still part of the one document the page posts whole: a perception rule,
/// an inference rule, an activity and a routine, each authored only in `project.json`, are still in the saved file
/// after an edit made through the studio, and a world rule's label leaves the actors package as it was.
#[test]
fn an_undisplayed_field_survives_a_studio_edit() {
    let dir = temp_dir("undisplayed");
    let _ = std::fs::remove_dir_all(&dir);
    let mut p = Project::create(&dir, "stock").unwrap();
    let Value::Map(four) = json::parse(
        r#"{
          "perception": [
            {"id": "perception:attribute", "label": "Seeing a change", "event_type": "entity.attribute_set",
             "subject": {"payload": "entity"}, "predicate": {"payload": "key"}, "value": {"payload": "value"}}
          ],
          "inference_rules": [
            {"id": "inference:stocked", "label": "What is stocked was ordered",
             "premises": [{"subject": "{store}", "predicate": "stocked", "value": true}],
             "output": {"subject": "{store}", "predicate": "placed", "value": true}, "confidence_factor": 800}
          ],
          "activities": [
            {"id": "activity:rounds", "label": "Walking the aisles", "subject_archetypes": ["example:store_manager"],
             "required_capabilities": ["ordering"], "goals": ["example:keep_shelves_stocked"], "progress_units": 3, "conflict_scope": "duty"}
          ],
          "routines": [
            {"id": "routine:rounds", "label": "A daily round", "archetype": "example:store_manager",
             "activity": "activity:rounds", "interval_ticks": 5, "first_tick": 2}
          ]
        }"#,
    )
    .unwrap()
    else {
        unreachable!()
    };
    if let Value::Map(m) = &mut p.doc {
        for (k, v) in &four {
            m.insert(k.clone(), v.clone());
        }
    }
    p.save_doc().unwrap();
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let actors_hash = |s: &StudioState| s.state_json().get("actors_hash").cloned().unwrap();
    let before = actors_hash(&studio);
    assert!(before.as_str().is_some(), "the actors compile: {:?}", studio.state_json().get("diagnostics"));
    let diagnostics = |s: &StudioState| -> Vec<(String, String)> { list(&s.state_json(), "diagnostics").iter().map(|d| (text(d, "severity").to_string(), text(d, "path").to_string())).collect() };
    assert!(!diagnostics(&studio).iter().any(|(sev, _)| sev == "error"), "the four sections compile: {:?}", diagnostics(&studio));
    for section in ["perception", "inference_rules", "activities", "routines"] {
        assert!(!diagnostics(&studio).iter().any(|(_, path)| path.starts_with(section)), "{section} is reported: {:?}", diagnostics(&studio));
    }

    // An edit in the world view: the page posts the whole document with a rule's label changed.
    let mut doc = studio.project.doc.clone();
    set(&mut doc, &["rules", "1", "label"], "Restock sooner".into());
    assert_eq!(text(&list(&doc, "rules")[1], "id"), "example:restock");
    assert_eq!(studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)]))).0, 200);

    let saved = Project::load(&dir).unwrap().doc;
    for (k, v) in &four {
        assert_eq!(saved.get(k), Some(v), "the saved project.json still holds {k}");
    }
    let restock = list(&saved, "rules").iter().find(|r| text(r, "id") == "example:restock").unwrap();
    assert_eq!(text(restock, "label"), "Restock sooner");
    assert_eq!(actors_hash(&studio), before, "a world rule's label is not in the actors package");
    let _ = std::fs::remove_dir_all(&dir);
}
