//! The actor view carries what ANIMUS needs for actors with their own drives: per-archetype goals and actions,
//! preferences, goals pursued only on a belief, weighted appeal, action targets chosen from beliefs, and the
//! sensor rules that turn world events into beliefs.

use nexus::{json, Value};
use scribe::actors::compile;

fn doc() -> Value {
    json::parse(
        r#"{
        "project": {"id": "local:actors", "version": "1", "seed": 3},
        "needs": [],
        "goals": [
            {"id": "goal:hunt", "wants": {"quarry.caught": true}, "urgency": 100,
             "weights": [{"preference": "aggression", "weight": 1000}, {"belief": "quarry.worth", "weight": 500}]},
            {"id": "goal:avenge", "wants": {"insult.answered": true}, "only_if": {"self.insulted": true}}
        ],
        "actions": [
            {"id": "action:hunt", "produces": {"quarry.caught": true}},
            {"id": "action:answer", "requires": {"{who}.insulted_me": true}, "produces": {"insult.answered": true},
             "targets": [{"name": "who", "believed": "insulted_me", "equals": true}]}
        ],
        "archetypes": [
            {"id": "archetype:soldier", "goals": ["goal:hunt", "goal:avenge"], "actions": ["action:hunt", "action:answer"],
             "preferences": {"aggression": 500}},
            {"id": "archetype:clerk"}
        ],
        "actors": [
            {"id": "agent:a", "archetype": "archetype:soldier", "preferences": {"aggression": 900}},
            {"id": "agent:b", "archetype": "archetype:clerk", "profile": "archetype:soldier"}
        ],
        "perception": [
            {"id": "perception:insult", "label": "Being insulted", "event_type": "example:insulted",
             "subject": {"payload": "by"}, "predicate": {"value": "insulted_me"}, "value": {"value": true},
             "recipients": {"payload": "whom"}, "evidence_fields": ["event_id"]}
        ]
    }"#,
    )
    .unwrap()
}

#[test]
fn drives_targets_profiles_and_sensors_reach_the_actor_package() {
    let c = compile(&doc());
    assert!(c.diagnostics.iter().all(|d| d.severity != scribe::world::Severity::Error), "{:?}", c.diagnostics);
    let pkg = c.package.expect("compiles");
    let hunt = pkg.goals.iter().find(|g| g.id == "goal:hunt").unwrap();
    assert_eq!(hunt.terms.len(), 2);
    let avenge = pkg.goals.iter().find(|g| g.id == "goal:avenge").unwrap();
    assert_eq!(avenge.eligibility.get("self.insulted"), Some(&Value::Bool(true)));
    let answer = pkg.actions.iter().find(|a| a.id == "action:answer").unwrap();
    assert_eq!(answer.parameters[0].believed, "insulted_me");
    assert_eq!(pkg.profiles.len(), 1, "only an archetype that lists goals or actions is a profile");
    assert_eq!(pkg.profile_overrides.get("agent:b").map(String::as_str), Some("archetype:soldier"));
    let a = pkg.agents.iter().find(|x| x.id == "agent:a").unwrap();
    assert_eq!(a.preferences.get("aggression"), Some(&900), "the actor's own preference overrides its archetype's");
    assert_eq!(pkg.perception_rules.len(), 1);
    // The package runs: the kernel resolves agent:b to the soldier's goals through its override.
    let k = pkg.instantiate().unwrap();
    assert_eq!(k.profile_for("agent:b").0.len(), 2);
    assert!(k.perception_rules.iter().any(|r| r.id == "perception:insult"));
}

/// Inference rules (ANIMUS spec 8: a rule declares its premises, its output and its confidence factor) are
/// authored in the actors view's `inference_rules` section and reach the actor package; a malformed rule is
/// reported where it stands.
#[test]
fn inference_rules_reach_the_actor_package_and_a_bad_one_is_reported() {
    let rule = json::parse(r#"{"id": "inference:heard_it", "label": "Hearing of an insult makes it mine",
        "premises": [{"subject": "{who}", "predicate": "insulted_me", "value": true}],
        "output": {"subject": "{who}", "predicate": "angry", "value": true}, "confidence_factor": 800}"#).unwrap();
    let mut doc = doc();
    if let Value::Map(m) = &mut doc {
        m.insert("inference_rules".into(), Value::List(vec![rule.clone()]));
    }
    let c = compile(&doc);
    assert!(c.diagnostics.iter().all(|d| d.severity != scribe::world::Severity::Error), "{:?}", c.diagnostics);
    let pkg = c.package.expect("compiles");
    assert_eq!(pkg.inference_rules.len(), 1);
    assert_eq!(pkg.inference_rules[0].id, "inference:heard_it");
    assert_eq!(pkg.inference_rules[0].confidence_factor, 800);
    let k = pkg.instantiate().unwrap();
    assert!(k.inference_rules.iter().any(|r| r.id == "inference:heard_it"));
    // A rule with no output is refused at its place in the section.
    let mut bad = doc.clone();
    if let Value::Map(m) = &mut bad {
        let mut broken = rule.clone();
        if let Value::Map(b) = &mut broken {
            b.remove("output");
        }
        m.insert("inference_rules".into(), Value::List(vec![broken]));
    }
    let c = compile(&bad);
    assert!(c.package.is_none(), "refused");
    let d = c.diagnostics.iter().find(|d| d.path.starts_with("inference_rules")).unwrap_or_else(|| panic!("{:?}", c.diagnostics));
    assert!(d.message.contains("output"), "{}", d.message);
}


/// Activities and routines are authored in the actors view's `activities` and `routines` sections (addendum A4.1,
/// A4.4) and reach the actor package: a routine names an archetype or an actor and the activity it repeats; a
/// kernel built from the package registers one routine per actor named. A routine that names an activity the
/// project does not define is refused at its entry, and so is an activity that serves an undefined goal.
#[test]
fn activities_and_routines_reach_the_actor_package_and_register_per_actor() {
    let mut doc = doc();
    if let Value::Map(m) = &mut doc {
        m.insert("activities".into(), Value::List(vec![json::parse(r#"{"id": "activity:patrol", "subject_archetypes": ["archetype:soldier"], "required_capabilities": ["fight"], "goals": ["goal:hunt"], "progress_units": 3, "conflict_scope": "duty"}"#).unwrap()]));
        m.insert("routines".into(), Value::List(vec![json::parse(r#"{"id": "routine:rounds", "archetype": "archetype:soldier", "activity": "activity:patrol", "interval_ticks": 5, "first_tick": 2}"#).unwrap()]));
    }
    let c = compile(&doc);
    assert!(c.diagnostics.iter().all(|d| d.severity != scribe::world::Severity::Error), "{:?}", c.diagnostics);
    let pkg = c.package.expect("compiles");
    assert_eq!(pkg.activities.len(), 1);
    assert_eq!(pkg.activities[0].required_capabilities, vec!["fight".to_string()]);
    assert_eq!(pkg.routines.len(), 1);
    let k = pkg.instantiate().unwrap();
    let patrol_routines: Vec<_> = k.routines.values().filter(|r| r.activity_def_id == "activity:patrol").collect();
    // One per actor of that archetype: agent:a is a soldier; agent:b is a clerk with the soldier's profile, and a
    // routine names archetypes, not profiles.
    assert_eq!(patrol_routines.len(), 1, "{:?}", k.routines.keys().collect::<Vec<_>>());
    assert_eq!(patrol_routines[0].subject_id, "agent:a");
    assert!(patrol_routines.iter().all(|r| r.goal_refs == vec!["goal:hunt".to_string()] && r.required_units == 3 && r.conflict_scope == "duty"));
    // A routine naming an activity the project does not define is refused at its entry.
    let mut bad = doc.clone();
    if let Value::Map(m) = &mut bad {
        m.insert("routines".into(), Value::List(vec![json::parse(r#"{"id": "routine:rounds", "archetype": "archetype:soldier", "activity": "activity:none", "interval_ticks": 5}"#).unwrap()]));
    }
    let c = compile(&bad);
    assert!(c.package.is_none(), "refused");
    let d = c.diagnostics.iter().find(|d| d.path.starts_with("routines")).unwrap_or_else(|| panic!("{:?}", c.diagnostics));
    assert!(d.message.contains("activity:none"), "{}", d.message);
    // And an activity serving a goal the project does not define.
    let mut bad = doc.clone();
    if let Value::Map(m) = &mut bad {
        m.insert("activities".into(), Value::List(vec![json::parse(r#"{"id": "activity:patrol", "goals": ["goal:none"], "progress_units": 3}"#).unwrap()]));
    }
    let c = compile(&bad);
    assert!(c.package.is_none(), "refused");
    let d = c.diagnostics.iter().find(|d| d.path.starts_with("activities")).unwrap_or_else(|| panic!("{:?}", c.diagnostics));
    assert!(d.message.contains("goal:none"), "{}", d.message);
}
