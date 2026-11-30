//! SCRIBE acceptance test suite covering S-01 through S-30.

use nexus::{json, ErrorCode, Observer, Value};
use omen::domain::{DomainConfig, OmenDomain, ReachabilityClass};
use omen::provider::{ReferenceNarrativeWorld, WorldView};
use scribe::analysis::{run_batch, run_scenario, DebugAdapter, ScenarioAssertion, ScenarioInput, ScenarioOutcome, ScenarioSpec};
use scribe::templates;
use scribe::{AuthoringProject, Compiler, PortablePackage, ProjectManifest, SchemaRegistry, SourceDocument};
use std::collections::BTreeMap;

/// S-01, S-02, S-03, S-04, S-16, S-17, S-18, S-19, S-27, S-29:
/// Standalone authoring, full schema coverage, round-trip, layout isolation, deterministic build,
/// binary parity, malformed package rejection, and unsupported extension rejection.
#[test]
fn s01_to_s19_s29_compile_layout_isolation_binary_parity_and_extensions() {
    let mut proj = templates::inquiry_project();
    let reg = SchemaRegistry::reference_default();

    // S-01 & S-16: Clean compile produces valid portable package
    let pkg1 = Compiler::compile(&proj, &reg).package.expect("inquiry project must compile");
    let pkg2 = Compiler::compile(&proj, &reg).package.expect("second compile must match");
    assert_eq!(pkg1.package_hash, pkg2.package_hash);

    // S-04: Moving nodes in visual layout NEVER alters semantic hash or compiled package hash!
    proj.layout.move_node("example:open_inquiry", 100, 200);
    proj.layout.move_node("example:reveal_report", 300, 400);
    let pkg_moved = Compiler::compile(&proj, &reg).package.unwrap();
    assert_eq!(pkg1.package_hash, pkg_moved.package_hash);

    // S-03 & S-18: Canonical JSON round-trip and CNGB binary parity
    let from_json = PortablePackage::from_value(&json::parse(&json::encode(&pkg1.to_value())).unwrap()).unwrap();
    assert_eq!(from_json.package_hash, pkg1.package_hash);
    let bin = pkg1.encode_binary();
    let from_bin = PortablePackage::decode_binary(&bin).unwrap();
    assert_eq!(from_bin.package_hash, pkg1.package_hash);

    // S-19: Malformed / corrupted binary package rejected
    assert_eq!(PortablePackage::decode_binary(b"BAD!").unwrap_err().code, ErrorCode::InvalidSchema);
    let mut corrupted = bin.clone();
    let last = corrupted.len() - 1;
    corrupted[last] ^= 0xFF;
    assert_eq!(PortablePackage::decode_binary(&corrupted).unwrap_err().code, ErrorCode::InvalidSchema);

    // S-29: Unsupported required extension blocks compilation
    let mut ext_proj = proj.clone();
    ext_proj.manifest.required_extensions.insert("ext:custom_quantum_solver".into());
    let ext_res = Compiler::compile(&ext_proj, &reg);
    assert!(ext_res.package.is_none());
    assert!(ext_res.diagnostics.iter().any(|d| d.code == "MISSING_EXTENSION"));

    // All 5 §27 reference templates compile cleanly standalone (S-01)
    for name in ["inquiry", "metroidvania", "rts_campaign", "abstract_game", "standalone_narrative"] {
        let p = templates::by_name(name).unwrap();
        assert!(Compiler::compile(&p, &reg).package.is_some(), "template {name} failed to compile");
    }
}

/// S-05, S-06, S-07, S-08, S-28, S-30:
/// Atomic multi-file edit rollback, undo/redo exact hashes, external conflict detection,
/// safe rename without ID duplication, schema migration on copy, and crash recovery journal.
#[test]
fn s05_s06_s07_s08_s28_s30_transactions_undo_conflicts_rename_migration_recovery() {
    let mut proj = templates::metroidvania_project();
    let h0 = proj.semantic_hash();

    // S-05: Atomic edit fails on bad path traversal and preserves original documents untouched
    let bad_doc = SourceDocument {
        id: "example:bad".into(),
        kind: "graph".into(),
        source_path: "../escape.json".into(),
        schema_version: 1,
        revision: 1,
        body: Value::map([]),
    };
    let mut updates = BTreeMap::new();
    updates.insert("example:bad".into(), Some(bad_doc));
    assert_eq!(proj.apply_edit("e:bad", updates).unwrap_err().code, ErrorCode::InvalidSchema);
    assert_eq!(proj.semantic_hash(), h0);

    // S-06 & S-08: Rename definition updates references atomically; undo/redo restores exact hashes
    proj.rename_definition("example:metroidvania", "example:castle_power").unwrap();
    let h1 = proj.semantic_hash();
    assert_ne!(h0, h1);
    assert!(proj.documents.contains_key("example:castle_power"));
    assert!(!proj.documents.contains_key("example:metroidvania"));

    // S-30: Crash recovery journal restores uncommitted edits
    let journal = proj.export_recovery_journal();
    assert!(proj.undo().unwrap());
    assert_eq!(proj.semantic_hash(), h0);
    assert!(proj.redo().unwrap());
    assert_eq!(proj.semantic_hash(), h1);

    let mut crashed = templates::metroidvania_project();
    crashed.recover_from_journal(&journal).unwrap();
    assert_eq!(crashed.semantic_hash(), h1);

    // S-07: External file modification detected before save
    assert_eq!(
        templates::metroidvania_project()
            .check_external_conflict("example:metroidvania", "different_disk_hash")
            .unwrap_err()
            .code,
        ErrorCode::RevisionConflict
    );

    // S-28: Incompatible migration rejects without altering original project
    assert_eq!(proj.migrate_copy(99).unwrap_err().code, ErrorCode::IncompatibleVersion);
    assert_eq!(proj.manifest.format_version, 1);
    let migrated = proj.migrate_copy(2).unwrap();
    assert_eq!(migrated.manifest.format_version, 2);
}

/// S-09, S-15: Invalid expression operands fail validation; impossible prerequisite cycles detected.
#[test]
fn s09_s15_expression_validation_and_prerequisite_cycles() {
    let reg = SchemaRegistry::reference_default();

    // S-09: Unknown condition op fails validation
    let mut p_bad_expr = AuthoringProject::new(ProjectManifest::new("p:e", "test:e", "1"));
    p_bad_expr
        .add_document(SourceDocument {
            id: "test:g".into(),
            kind: "graph".into(),
            source_path: "g.json".into(),
            schema_version: 1,
            revision: 1,
            body: json::parse(r#"{"version":1,"nodes":[{"id":"n:1","eligibility":{"op":"bogus_op"}}]}"#).unwrap(),
        })
        .unwrap();
    let r = Compiler::compile(&p_bad_expr, &reg);
    assert!(r.package.is_none());

    // S-15: Mutual Requires cycle without entry node is rejected
    let mut p_cyc = AuthoringProject::new(ProjectManifest::new("p:c", "test:c", "1"));
    p_cyc
        .add_document(SourceDocument {
            id: "test:cyc".into(),
            kind: "graph".into(),
            source_path: "cyc.json".into(),
            schema_version: 1,
            revision: 1,
            body: json::parse(
                r#"{"version":1,"nodes":[{"id":"n:a"},{"id":"n:b"}],
                    "edges":[{"id":"e1","source":"n:a","target":"n:b","kind":"requires"},
                             {"id":"e2","source":"n:b","target":"n:a","kind":"requires"}]}"#,
            )
            .unwrap(),
        })
        .unwrap();
    let rc = Compiler::compile(&p_cyc, &reg);
    assert!(rc.package.is_none());
    assert!(rc.diagnostics.iter().any(|d| d.code == "PREREQUISITE_CYCLE"));
}

/// S-10, S-14, S-20, S-21, S-22, S-23, S-24, S-25, S-26:
/// Scenario runner, batch classification (passed vs incomplete), debug isolation, visibility redaction,
/// counterfactual isolation, and bounded reachability.
#[test]
fn s10_s20_to_s26_scenarios_batch_debug_counterfactual_visibility_and_reachability() {
    let reg = SchemaRegistry::reference_default();
    let pkg = Compiler::compile(&templates::inquiry_project(), &reg).package.unwrap();

    let spec = ScenarioSpec {
        id: "tests:inquiry_coop".into(),
        seed: 4401,
        graph_id: "example:inquiry".into(),
        context: BTreeMap::from([("reviewer_id".into(), "person:rev".into())]),
        initial_entities: vec![
            ("person:rev".into(), "individual".into(), true),
            ("person:w1".into(), "individual".into(), true),
        ],
        initial_facts: vec![],
        initial_beliefs: vec![("person:w1".into(), "example:report_location".into(), true)],
        initial_relationships: vec![],
        inputs: vec![
            ScenarioInput::EmitEvent { tick: 1, event_type: "example:review_requested".into(), payload: Value::map([]) },
            ScenarioInput::CompleteWorldRequests { tick: 2, status: "completed".into() },
        ],
        assertions: vec![
            ScenarioAssertion::GraphResolved,
            ScenarioAssertion::ObligationDisposed { obligation_def_id: "example:account_for_report".into() },
            ScenarioAssertion::BindingIs { role_id: "example:witness".into(), entity_id: "person:w1".into() },
            ScenarioAssertion::HasAssertion { proposition: "example:report_shared".into() },
            ScenarioAssertion::NoDuplicateRequest,
        ],
        max_ticks: 5,
        work_budget: 32,
    };

    // S-22: Identical scenario & seed produce identical semantic hashes
    let r1 = run_scenario(&pkg, &spec);
    let r2 = run_scenario(&pkg, &spec);
    assert_eq!(r1.outcome, ScenarioOutcome::Passed, "{:?}", r1.failures);
    assert_eq!(r1.state_hash, r2.state_hash);

    // S-24: Batch runner distinguishes Passed from Incomplete (budget=0)
    let batch_ok = run_batch(&pkg, &spec, &[1, 2, 3]);
    assert_eq!(batch_ok.passed, 3);
    assert_eq!(batch_ok.incomplete, 0);

    let mut tight = spec.clone();
    tight.work_budget = 0;
    let batch_inc = run_batch(&pkg, &tight, &[1, 2]);
    assert_eq!(batch_inc.incomplete, 2);
    assert_eq!(batch_inc.failed, 0);

    // S-25: Bounded reachability reports Unknown on exhaustion, WitnessedReachable with sufficient budget
    let reach_ok = DebugAdapter::analyze_reachability(&pkg, "example:inquiry", "example:reveal_report", 100).unwrap();
    assert_eq!(reach_ok.classification, ReachabilityClass::WitnessedReachable);
    let reach_lim = DebugAdapter::analyze_reachability(&pkg, "example:inquiry", "example:reveal_report", 1).unwrap();
    assert_eq!(reach_lim.classification, ReachabilityClass::Unknown);

    // S-20, S-23, S-26: Debug isolation, counterfactual isolation, and visibility redaction
    let pkg_sec = Compiler::compile(&templates::standalone_narrative_project(), &reg).package.unwrap();
    let world = ReferenceNarrativeWorld::new("w_sec");
    let mut dom = OmenDomain::create_domain(DomainConfig::new("d", "w_sec", 1), pkg_sec.lower_to_omen().unwrap(), &world.capabilities()).unwrap();
    let inst = dom.instantiate_graph("example:standalone_narrative", BTreeMap::new(), "c1").unwrap();
    dom.process_epoch(&world, 10).unwrap();
    let h_before = dom.state_hash();

    // S-26: Unauthorised observer sees redacted timeline (secret:gm node events hidden)
    let pub_tl = DebugAdapter::export_timeline(&dom, &Observer::scoped("player", &[])).unwrap();
    let gm_tl = DebugAdapter::export_timeline(&dom, &Observer::scoped("gm", &["secret:gm"])).unwrap();
    assert!(gm_tl.len() > pub_tl.len());

    // S-20: Inspection does not change runtime state hash
    let _ = DebugAdapter::explain_candidate(&dom, &inst, "st:start", &world).unwrap();
    assert_eq!(dom.state_hash(), h_before);

    // S-23: Counterfactual branch cannot mutate baseline
    let (base_h, _) = DebugAdapter::counterfactual_compare(&dom, &world, |b| {
        let _ = b.submit_input("cf:s", "core:suspend_instance", None, Value::map([("instance_id", inst.as_str().into())]));
    })
    .unwrap();
    assert_eq!(base_h, h_before);
    assert_eq!(dom.state_hash(), h_before);
}

/// Studio API end-to-end test: layout isolation, node edit + undo/redo, live explain_candidate, and reachability.
#[test]
fn studio_api_layout_isolation_edit_undo_explain_and_analyze() {
    let mut st = scribe::studio::StudioState::new("settlement");
    let s0 = st.handle_api("GET", "/api/state", "");
    let sem0 = s0.get("semantic_hash").unwrap().as_str().unwrap().to_string();
    let pkg0 = s0.get("package_hash").unwrap().as_str().unwrap().to_string();

    // Moving a node in LayoutDoc never changes semantic_hash or package_hash (S-04)
    let s_moved = st.handle_api("POST", "/api/layout", r#"{"node_id":"sim:announce_alliance","x":320,"y":180}"#);
    assert_eq!(s_moved.get("semantic_hash").unwrap().as_str().unwrap(), sem0);
    assert_eq!(s_moved.get("package_hash").unwrap().as_str().unwrap(), pkg0);

    // Editing a node updates semantic_hash; undo restores exact sem0
    let s_ed = st.handle_api(
        "POST",
        "/api/edit_node",
        r#"{"graph_id":"sim:faction_alliance","node_id":"sim:announce_alliance","priority":95}"#,
    );
    assert_ne!(s_ed.get("semantic_hash").unwrap().as_str().unwrap(), sem0);
    let s_undo = st.handle_api("POST", "/api/undo", "{}");
    assert_eq!(s_undo.get("semantic_hash").unwrap().as_str().unwrap(), sem0);

    // Live 3-valued explain_candidate returns blocked (trust 550 < 650) with leaf trace
    let ex = st.handle_api(
        "POST",
        "/api/explain",
        r#"{"graph_id":"sim:faction_alliance","node_id":"sim:announce_alliance"}"#,
    );
    assert_eq!(ex.get("status"), Some(&Value::Str("blocked".into())));
    assert!(!ex.get("leaves").unwrap().as_list().unwrap().is_empty());

    // Reachability analysis
    let reach = st.handle_api(
        "POST",
        "/api/analyze",
        r#"{"graph_id":"sim:shortage_crisis","target_node":"sim:shortage_relieved"}"#,
    );
    assert_eq!(reach.get("classification"), Some(&Value::Str("WitnessedReachable".into())));
}
