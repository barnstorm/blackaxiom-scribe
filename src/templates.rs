//! Reference project templates (spec 8, 27):
//! 1. Conditional inquiry, 2. Metroidvania, 3. RTS campaign, 4. Abstract game, 5. Standalone narrative.

use crate::project::{AuthoringProject, ProjectManifest, SourceDocument};
use nexus::json;

fn graph_doc(id: &str, path: &str, json_str: &str) -> SourceDocument {
    SourceDocument {
        id: id.into(),
        kind: "graph".into(),
        source_path: path.into(),
        schema_version: 1,
        revision: 1,
        body: json::parse(json_str).expect("valid template JSON"),
    }
}

pub fn inquiry_project() -> AuthoringProject {
    let mut man = ProjectManifest::new("proj:inquiry", "example:inquiry_pack", "1.0.0");
    man.required_capabilities.insert(nexus::cap::ACTION_SUBMIT.into());
    man.required_capabilities.insert(nexus::cap::PRESENTATION_DISCLOSE.into());
    let mut proj = AuthoringProject::new(man);
    proj.add_document(graph_doc(
        "example:inquiry",
        "packs/base/graphs/inquiry.json",
        r#"{
          "version": 1,
          "arcs": ["investigation"],
          "roles": [
            {"id": "example:reviewer", "entity_type": "individual", "mode": "context", "context_key": "reviewer_id"},
            {"id": "example:witness", "entity_type": "individual", "mode": "dynamic", "required_fact": "example:report_location"}
          ],
          "obligations": [
            {"id": "example:account_for_report", "open_on": "example:open_inquiry", "permitted_dispositions": ["explained", "impossible"], "deadline_ticks": 20, "closure_required": true}
          ],
          "nodes": [
            {
              "id": "example:open_inquiry", "arc_id": "investigation", "kind": "observe", "policy": "observational", "priority": 100,
              "eligibility": {"op": "event_occurred", "event_type": "example:review_requested"},
              "outcomes": [{"id": "opened", "order": 1, "effects": [{"type": "establish_assertion", "proposition": "example:inquiry_open"}]}]
            },
            {
              "id": "example:reveal_report", "arc_id": "investigation", "kind": "world_action", "priority": 60,
              "roles": ["example:reviewer", "example:witness"],
              "eligibility": {"op": "all", "args": [
                {"op": "available", "role": "example:witness"},
                {"op": "knows", "observer": "example:witness", "fact": "example:report_location"}
              ]},
              "start_effects": [{"type": "request_world_action", "action": "example:share_report", "actor": "example:witness"}],
              "outcomes": [{"id": "shared", "order": 1, "when": {"op": "request_result_is", "value": "completed"}, "effects": [{"type": "establish_assertion", "proposition": "example:report_shared"}]}]
            },
            {
              "id": "example:close_inquiry", "arc_id": "investigation", "kind": "narrative", "priority": 40,
              "eligibility": {"op": "has_assertion", "proposition": "example:report_shared"},
              "outcomes": [{"id": "explained", "order": 1, "effects": [{"type": "dispose_obligation", "obligation": "example:account_for_report", "disposition": "explained", "status": "fulfilled"}]}]
            }
          ],
          "edges": [
            {"id": "e:open_reveal", "source": "example:open_inquiry", "target": "example:reveal_report", "source_outcome": "opened", "kind": "requires"}
          ]
        }"#,
    ))
    .unwrap();
    proj
}

pub fn metroidvania_project() -> AuthoringProject {
    let mut proj = AuthoringProject::new(ProjectManifest::new("proj:metroidvania", "example:metroidvania_pack", "1.0.0"));
    proj.add_document(graph_doc(
        "example:metroidvania",
        "packs/base/graphs/generator.json",
        r#"{
          "version": 1,
          "nodes": [
            {"id": "mv:power_on", "kind": "observe", "policy": "observational", "eligibility": {"op": "fact_equals", "key": "generator_active", "value": true}, "outcomes": [{"id": "powered", "order": 1, "effects": [{"type": "establish_assertion", "proposition": "mv:gate_unlocked"}]}]},
            {"id": "mv:enter_vault", "kind": "narrative", "eligibility": {"op": "has_assertion", "proposition": "mv:gate_unlocked"}, "outcomes": [{"id": "entered", "order": 1}]}
          ],
          "edges": [{"id": "e:pow_vault", "source": "mv:power_on", "target": "mv:enter_vault", "kind": "requires"}]
        }"#,
    ))
    .unwrap();
    proj
}

pub fn rts_campaign_project() -> AuthoringProject {
    let mut proj = AuthoringProject::new(ProjectManifest::new("proj:rts", "example:rts_pack", "1.0.0"));
    proj.add_document(graph_doc(
        "example:rts_campaign",
        "packs/base/graphs/campaign.json",
        r#"{
          "version": 1,
          "nodes": [
            {"id": "rts:secure_bridge", "kind": "observe", "policy": "observational", "eligibility": {"op": "fact_equals", "key": "bridge_held", "value": true}, "outcomes": [{"id": "secured", "order": 1}]}
          ]
        }"#,
    ))
    .unwrap();
    proj
}

pub fn abstract_game_project() -> AuthoringProject {
    let mut proj = AuthoringProject::new(ProjectManifest::new("proj:abstract", "example:abstract_pack", "1.0.0"));
    proj.add_document(graph_doc(
        "example:abstract_game",
        "packs/base/graphs/turns.json",
        r#"{
          "version": 1,
          "nodes": [
            {"id": "ag:round_step", "kind": "narrative", "repeat": {"max_count": 3, "cooldown_ticks": 1}, "eligibility": {"op": "tick_at_least", "tick": 1}, "outcomes": [{"id": "advanced", "order": 1}]}
          ]
        }"#,
    ))
    .unwrap();
    proj
}

pub fn standalone_narrative_project() -> AuthoringProject {
    let mut proj = AuthoringProject::new(ProjectManifest::new("proj:standalone", "example:standalone_pack", "1.0.0"));
    proj.add_document(graph_doc(
        "example:standalone_narrative",
        "packs/base/graphs/story.json",
        r#"{
          "version": 1,
          "nodes": [
            {"id": "st:start", "kind": "narrative", "visibility_policy": "secret:gm", "eligibility": {"op": "lit", "value": "true"}, "outcomes": [{"id": "done", "order": 1}]}
          ]
        }"#,
    ))
    .unwrap();
    proj
}

pub fn settlement_project() -> AuthoringProject {
    let mut man = ProjectManifest::new("proj:settlement", "sim:settlement_pack", "1.0.0");
    man.required_capabilities.insert(nexus::cap::STATE_QUERY.into());
    man.required_capabilities.insert(nexus::cap::HISTORY_READ.into());
    let mut proj = AuthoringProject::new(man);

    proj.add_document(graph_doc(
        "sim:shortage_crisis",
        "packs/settlement/graphs/shortage_crisis.json",
        r#"{
          "version": 1,
          "arcs": ["crisis"],
          "obligations": [
            {"id": "sim:relieve_shortage", "open_on": "sim:detect_shortage", "permitted_dispositions": ["relieved", "escalated"], "deadline_ticks": 15, "closure_required": true}
          ],
          "nodes": [
            {
              "id": "sim:detect_shortage", "arc_id": "crisis", "kind": "observe", "policy": "observational", "priority": 100,
              "eligibility": {"op": "event_occurred", "event_type": "sim:food_shortage"},
              "outcomes": [{"id": "detected", "order": 1, "effects": [{"type": "establish_assertion", "proposition": "sim:shortage_active", "perspective": "settlement"}]}]
            },
            {
              "id": "sim:shortage_relieved", "arc_id": "crisis", "kind": "narrative", "priority": 50,
              "eligibility": {"op": "all", "args": [
                {"op": "has_assertion", "proposition": "sim:shortage_active"},
                {"op": "event_occurred", "event_type": "resource.produced"}
              ]},
              "outcomes": [{"id": "relieved", "order": 1, "effects": [{"type": "dispose_obligation", "obligation": "sim:relieve_shortage", "disposition": "relieved", "status": "fulfilled"}]}]
            }
          ]
        }"#,
    ))
    .unwrap();

    proj.add_document(graph_doc(
        "sim:trade_charter",
        "packs/settlement/graphs/trade_charter.json",
        r#"{
          "version": 1,
          "arcs": ["trade"],
          "roles": [{"id": "sim:sponsor", "entity_type": "individual", "mode": "dynamic"}],
          "nodes": [
            {
              "id": "sim:ratify_charter", "arc_id": "trade", "kind": "narrative", "priority": 60,
              "roles": ["sim:sponsor"],
              "eligibility": {"op": "event_occurred", "event_type": "resource.transferred"},
              "outcomes": [{"id": "ratified", "order": 1, "effects": [{"type": "establish_assertion", "proposition": "sim:charter_active", "perspective": "merchants"}]}]
            }
          ]
        }"#,
    ))
    .unwrap();

    proj.add_document(graph_doc(
        "sim:faction_alliance",
        "packs/settlement/graphs/faction_alliance.json",
        r#"{
          "version": 1,
          "arcs": ["diplomacy"],
          "roles": [
            {"id": "sim:envoy_a", "entity_type": "individual", "mode": "fixed", "entity": "person:1"},
            {"id": "sim:envoy_b", "entity_type": "individual", "mode": "fixed", "entity": "person:2"}
          ],
          "nodes": [
            {
              "id": "sim:announce_alliance", "arc_id": "diplomacy", "kind": "disclose", "priority": 70,
              "roles": ["sim:envoy_a", "sim:envoy_b"],
              "eligibility": {"op": "relationship_at_least", "source": "sim:envoy_a", "target": "sim:envoy_b", "dimension": "trust", "value": 650},
              "start_effects": [{"type": "request_disclosure", "audience": "audience:settlement", "content": "sim:alliance_treaty", "parameters": {"treaty": "Merchants-Foresters Compact"}}],
              "outcomes": [{"id": "announced", "order": 1, "when": {"op": "request_result_is", "value": "completed"}, "effects": [{"type": "establish_assertion", "proposition": "sim:alliance_signed", "perspective": "settlement"}]}]
            }
          ]
        }"#,
    ))
    .unwrap();

    proj
}

pub fn by_name(name: &str) -> Option<AuthoringProject> {
    match name {
        "inquiry" => Some(inquiry_project()),
        "metroidvania" => Some(metroidvania_project()),
        "rts_campaign" => Some(rts_campaign_project()),
        "abstract_game" => Some(abstract_game_project()),
        "standalone_narrative" => Some(standalone_narrative_project()),
        "settlement" => Some(settlement_project()),
        _ => None,
    }
}
