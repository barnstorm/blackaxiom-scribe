//! Authoring fixtures: one capability taken from a template through create, edit, validate, save and export in the
//! studio, then loaded with the engine alone.

use nexus::{json, Value};
use scribe::studio::StudioState;
use scribe::workspace::{list, text, Project};
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-fixtures-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Inference rules, an activity and a routine (ANIMUS spec 8; addendum A4.1, A4.4) go from a template through the
/// studio (SC-01.T1): the three sections are added to a new stock project, an unrelated definition is edited through
/// `POST /api/doc`, `GET /api/state` shows no error, `POST /api/export` succeeds, the saved `project.json` still
/// holds the three sections, and the exported actor package loads with `animus` alone and instantiates with the rule
/// and the routine present.
#[test]
fn inference_rules_activity_and_routine_round_trip_through_the_studio() {
    let dir = temp_dir("round-trip");
    let mut p = Project::create(&dir, "stock").unwrap();
    let Value::Map(three) = json::parse(
        r#"{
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
        for (k, v) in &three {
            m.insert(k.clone(), v.clone());
        }
    }
    p.save_doc().unwrap();
    let mut studio = StudioState::new(Project::load(&dir).unwrap());

    // An unrelated definition edited through the studio: a goal's label.
    let mut doc = studio.project.doc.clone();
    let goal = list(&doc, "goals").iter().position(|g| text(g, "id") == "example:keep_shelves_stocked").unwrap();
    if let Value::Map(m) = &mut doc {
        if let Value::List(goals) = m.get_mut("goals").unwrap() {
            if let Value::Map(g) = &mut goals[goal] {
                g.insert("label".into(), "Keep the shelves full".into());
            }
        }
    }
    let (status, state) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    assert_eq!(status, 200, "{state:?}");

    // The page's state: no error, and nothing reported in the three sections.
    let (status, state) = studio.handle("GET", "/api/state", "");
    assert_eq!(status, 200);
    let diagnostics = |s: &Value| -> Vec<(String, String, String)> { list(s, "diagnostics").iter().map(|d| (text(d, "severity").to_string(), text(d, "path").to_string(), text(d, "message").to_string())).collect() };
    assert!(!diagnostics(&state).iter().any(|(sev, _, _)| sev == "error"), "{:?}", diagnostics(&state));
    for section in ["inference_rules", "activities", "routines"] {
        assert!(!diagnostics(&state).iter().any(|(_, path, _)| path.starts_with(section)), "{section} is reported: {:?}", diagnostics(&state));
    }

    // Export from the page, and the saved document.
    let (status, reply) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 200, "{reply:?}");
    let pack_path = list(&reply, "files").iter().find(|f| f.as_str().is_some_and(|f| f.ends_with(".animuspack.json"))).expect("the actor package is written");
    let saved = Project::load(&dir).unwrap().doc;
    for (k, v) in &three {
        assert_eq!(saved.get(k), Some(v), "the saved project.json still holds {k}");
    }

    // From here on only `animus` is used: no authoring code takes part in loading.
    let pkg = animus::AgentPackage::from_value(&json::parse(&std::fs::read_to_string(pack_path.as_str().unwrap()).unwrap()).unwrap()).unwrap();
    assert_eq!(pkg.inference_rules.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["inference:stocked"]);
    assert_eq!(pkg.inference_rules[0].confidence_factor, 800);
    assert_eq!(pkg.activities.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["activity:rounds"]);
    assert_eq!(pkg.routines.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["routine:rounds"]);
    let k = pkg.instantiate().unwrap();
    assert!(k.inference_rules.iter().any(|r| r.id == "inference:stocked"), "the rule is in the kernel");
    let rounds: Vec<_> = k.routines.values().filter(|r| r.activity_def_id == "activity:rounds").collect();
    assert_eq!(rounds.len(), 2, "one routine per store manager: {:?}", k.routines.keys().collect::<Vec<_>>());
    assert!(rounds.iter().all(|r| r.required_units == 3 && r.conflict_scope == "duty" && r.goal_refs == ["example:keep_shelves_stocked".to_string()]));
    let _ = std::fs::remove_dir_all(&dir);
}
