//! EDICT authoring in the studio (BA-CAR-001 SC-01, batch 1): every EDICT definition the world view had no form
//! for gets one, and each is taken through create, edit, validate, save and export, then loaded and run by EDICT
//! alone (SCRIBE AUT-003; section 8 "Expose all fields defined by the runtime schema"; guidance 4.1).
//!
//! The forms are the studio page's own: `tests/page/harness.js` runs `src/studio_ui.html`'s script under Node with a
//! small stand-in for the browser's document, adds each definition with the page's own "+" and fills it through the
//! controls the page renders (found by their `data-fk`), and gives back the document the page posted. The document
//! then goes through the studio's real path (`POST /api/doc`, `GET /api/state`, `POST /api/export`), and the exported
//! world package is loaded with `edict::WorldPackage::from_value` and run.

use nexus::{json, Value};
use scribe::studio::StudioState;
use scribe::workspace::{list, text, Project};
use std::collections::BTreeSet;

/// The definition of an EDICT action a world action is (`edict::ActionDef::parse` reads these keys).
const ACTION_DEF_KEYS: [&str; 12] = [
    "command",
    "required_capabilities",
    "precondition",
    "parameters",
    "effects",
    "goal_contribution",
    "expected_benefit",
    "preference",
    "resource_cost",
    "expected_risk",
    "time_cost",
    "inputs",
];

fn keys(form: &Value) -> BTreeSet<String> {
    list(form, "fields").iter().map(|f| text(f, "key").to_string()).collect()
}

fn kind_form<'a>(catalog: &'a Value, kind: &str) -> &'a Value {
    list(catalog, "kinds").iter().find(|k| text(k, "kind") == kind).unwrap_or_else(|| panic!("no form for {kind}"))
}

/// SC-01 (inventory of each supported runtime schema): the form catalogue the page renders covers every field EDICT
/// reads for each definition of this batch, and the society forms are EDICT's own command signatures, parameter
/// for parameter, so no parameter has a form that EDICT does not read and none EDICT reads lacks one.
#[test]
fn the_form_catalogue_covers_every_field_edict_reads() {
    let catalog = scribe::forms::catalog();

    // World actions: every key of EDICT's action definition, the score terms among them.
    let wa = kind_form(&catalog, "world_action");
    assert_eq!(text(wa, "section"), "world_actions");
    let have = keys(wa);
    for k in ACTION_DEF_KEYS {
        assert!(have.contains(k), "the world action form has no field for {k}: {have:?}");
    }
    // Projections and end conditions: EDICT's ProjectionDef reads expr; ConditionDef reads when and terminal.
    assert_eq!(keys(kind_form(&catalog, "projection")), BTreeSet::from(["expr".to_string()]));
    assert_eq!(text(kind_form(&catalog, "projection"), "section"), "projections");
    assert_eq!(keys(kind_form(&catalog, "end_condition")), BTreeSet::from(["when".to_string(), "terminal".to_string()]));
    assert_eq!(text(kind_form(&catalog, "end_condition"), "section"), "conditions");
    // The resource fields the resource inspector had no control for (EDICT ResourceDef::from_value).
    let res: BTreeSet<&str> = list(&catalog, "resource_fields").iter().map(|f| text(f, "key")).collect();
    assert_eq!(res, BTreeSet::from(["expiry_ticks", "conserved", "conserved_total"]));
    // The intent order, with EDICT's two values.
    let order = list(&catalog, "settings").iter().find(|f| text(f, "key") == "intent_order").expect("an intent order setting");
    let values: Vec<&str> = list(order, "options").iter().map(|o| o.as_list().unwrap()[0].as_str().unwrap()).collect();
    assert_eq!(values, ["stable", "rotating"]);

    // Society: one form per command, its fields EDICT's own parameters (key, required, kind) in EDICT's order.
    let society = catalog.get("society").expect("society forms");
    assert_eq!(text(society, "section"), "society");
    let commands = list(society, "commands");
    for spec in edict::schema::SOCIETY_COMMANDS.iter().chain(edict::schema::CORE_COMMANDS.iter()) {
        let general = edict::INITIAL_COLLECTIONS.iter().any(|c| c.command == spec.command && ["collections", "active_rules", "windows"].contains(&c.collection));
        let form = commands.iter().find(|c| text(c, "command") == spec.command);
        if general {
            assert!(form.is_none(), "{} is Addendum 01's, a later batch", spec.command);
            continue;
        }
        let form = form.unwrap_or_else(|| panic!("no form for {}", spec.command));
        let fields: Vec<(String, bool, String)> = list(form, "fields")
            .iter()
            .map(|f| (text(f, "key").to_string(), f.get("required").and_then(Value::as_bool).unwrap(), text(f, "param_kind").to_string()))
            .collect();
        let expected: Vec<(String, bool, String)> = spec.params.iter().map(|p| (format!("params.{}", p.name), p.required, p.kind.to_string())).collect();
        assert_eq!(fields, expected, "{}", spec.command);
        // Every parameter kind has its own control; none falls back to a plain value it is not.
        for f in list(form, "fields") {
            let kind = text(f, "param_kind");
            let ty = text(f, "type");
            if kind != "value" {
                assert_ne!(ty, "value", "{} {}: kind {kind} has no control of its own", spec.command, text(f, "key"));
            }
        }
    }
    // The record collections the brief lists, each under its own group with its EDICT command, and the setup group.
    let groups: Vec<(&str, &str)> = list(society, "groups").iter().map(|g| (text(g, "collection"), text(g, "command"))).collect();
    for collection in [
        "places",
        "place_links",
        "individuals",
        "institutions",
        "memberships",
        "offices",
        "appointments",
        "dimensions",
        "relationship_dimensions",
        "fact_definitions",
        "facts",
        "beliefs",
        "goals",
        "commitments",
        "authority_grants",
        "channels",
        "external_tasks",
    ] {
        let command = edict::INITIAL_COLLECTIONS.iter().find(|c| c.collection == collection).unwrap().command;
        assert!(groups.contains(&(collection, command)), "no group for {collection} ({command}): {groups:?}");
        let form = commands.iter().find(|c| text(c, "command") == command).unwrap();
        assert_eq!(text(form, "collection"), collection);
    }
    assert!(!text(society, "setup_title").is_empty());

    // The shared symbol kinds of the brief, each in its section, with a field for every name NEXUS's symbol
    // definition of that kind refers to (`nexus::vocabulary` DEFINITION_REFS and DEFINITION_FIELD_LISTS).
    for (kind, section, refs) in [
        ("unit", "units", &[][..]),
        ("predicate", "predicates", &["type", "subject", "unit"][..]),
        ("capability", "capabilities", &[][..]),
        ("result_type", "result_types", &["fields"][..]),
        ("time_type", "time_types", &["unit"][..]),
        ("authority_scope", "authority_scopes", &[][..]),
        ("observer_policy", "observer_policies", &[][..]),
        ("transition", "transitions", &["of"][..]),
        ("host_action", "host_actions", &["parameters", "actor", "result", "authority", "capabilities"][..]),
    ] {
        let form = kind_form(&catalog, kind);
        assert_eq!(text(form, "section"), section);
        let have = keys(form);
        for r in refs {
            assert!(have.contains(*r), "{kind} has no field for {r}");
        }
    }

    // The page receives exactly this catalogue.
    let dir = std::env::temp_dir().join(format!("scribe-edict-catalog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let p = Project::create(&dir, "blank").unwrap();
    let mut studio = StudioState::new(p);
    let (status, state) = studio.handle("GET", "/api/state", "");
    assert_eq!(status, 200);
    assert_eq!(state.get("forms"), Some(&catalog));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = json::encode(&catalog);
}
