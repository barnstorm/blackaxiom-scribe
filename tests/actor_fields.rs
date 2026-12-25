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

/// The document with one of its sections replaced.
fn with_section(mut doc: Value, section: &str, entries: &str) -> Value {
    if let Value::Map(m) = &mut doc {
        m.insert(section.into(), json::parse(entries).unwrap());
    }
    doc
}

/// The document with one key of one definition set.
fn with_field(mut doc: Value, section: &str, id: &str, key: &str, value: &str) -> Value {
    let Value::Map(m) = &mut doc else { panic!("a document") };
    let Some(Value::List(entries)) = m.get_mut(section) else { panic!("no {section}") };
    let Some(Value::Map(entry)) = entries.iter_mut().find(|e| e.get("id").and_then(Value::as_str) == Some(id)) else { panic!("no {id}") };
    entry.insert(key.into(), json::parse(value).unwrap());
    doc
}

/// A fact is a typed assertion (ANIMUS spec 3), and its predicate's type is declared once, in the shared names
/// (NEXUS 15). A sensor rule that teaches a fixed value of a fixed predicate must give a value of that type: the
/// text "true" on a true-or-false fact is believed as text, which equals no `true` a goal or an action waits for, so
/// the actor stands idle with nothing said. The actor package carries no types, so ANIMUS cannot see this; SCRIBE
/// holds the declaration and the rule side by side, and refuses the rule at its value. A value taken from the event
/// is not a fixed value: nothing is known of it until the event comes.
#[test]
fn a_sensor_rule_whose_fixed_value_is_not_of_the_predicates_declared_type_is_refused_at_its_value() {
    use scribe::world::Severity;
    let compiled = |declared: &str, predicate: &str, value: &str| {
        let d = with_section(doc(), "predicates", &format!(r#"[{{"id": "insulted_me", "label": "Insulted me", "type": "{declared}"}}, "undeclared_type"]"#));
        compile(&with_section(d, "perception", &format!(
            r#"[{{"id": "perception:insult", "label": "Being insulted", "event_type": "example:insulted", "subject": {{"payload": "by"}},
                "predicate": {predicate}, "value": {value}, "recipients": {{"payload": "whom"}}}}]"#
        )))
    };
    let named = r#"{"value": "insulted_me"}"#;
    let refused = |c: &scribe::actors::ActorsCompiled| c.diagnostics.iter().filter(|d| d.code == "TYPE_MISMATCH").map(|d| (d.severity, d.source, d.path.clone(), d.message.clone())).collect::<Vec<_>>();

    // The mistake: the text "true" where the predicate is declared true-or-false. An error, so nothing is exported.
    let c = compiled("bool", named, r#"{"value": "true"}"#);
    assert_eq!(
        refused(&c),
        vec![(
            Severity::Error,
            "editor",
            "perception/perception:insult/value".to_string(),
            "perception:insult teaches insulted_me = \"true\", which is text, but insulted_me is declared bool (true or false); an actor would believe the value as given, and a goal or action that waits for a bool value would never see one".to_string()
        )]
    );
    assert!(c.package.is_none(), "refused");

    // The truth value itself is taken, and the package is made.
    let c = compiled("bool", named, r#"{"value": true}"#);
    assert_eq!(refused(&c), vec![]);
    assert!(c.package.is_some(), "{:?}", c.diagnostics);

    // A value taken from the event is not a fixed value, whatever the predicate's type.
    let c = compiled("bool", named, r#"{"payload": "insulted"}"#);
    assert_eq!(refused(&c), vec![]);
    assert!(c.package.is_some(), "{:?}", c.diagnostics);
    // Neither is anything known of a predicate taken from the event, or of one declared with no type.
    assert_eq!(refused(&compiled("bool", r#"{"payload": "what"}"#, r#"{"value": "true"}"#)), vec![]);
    assert_eq!(refused(&compiled("bool", r#"{"value": "undeclared_type"}"#, r#"{"value": "true"}"#)), vec![]);
    assert_eq!(refused(&compiled("bool", r#"{"value": "not_declared"}"#, r#"{"value": "true"}"#)), vec![]);

    // Every declared type is held to, under each word the shared names take for it.
    for (declared, fits, does_not) in [
        ("boolean", "false", "0"),
        ("int", "3", "\"3\""),
        ("quantity", "3", "true"),
        ("string", "\"three\"", "3"),
        ("entity", "\"place:inn\"", "true"),
        ("list", "[\"a\"]", "\"a\""),
        ("map", "{\"a\": 1}", "[1]"),
    ] {
        assert_eq!(refused(&compiled(declared, named, &format!(r#"{{"value": {fits}}}"#))), vec![], "{fits} is {declared}");
        let found = refused(&compiled(declared, named, &format!(r#"{{"value": {does_not}}}"#)));
        assert_eq!(found.len(), 1, "{does_not} is not {declared}: {found:?}");
        assert!(found[0].3.contains(&format!("is declared {declared}")), "{}", found[0].3);
    }
    // A predicate declared to hold anything holds anything.
    assert_eq!(refused(&compiled("any", named, r#"{"value": "true"}"#)), vec![]);
}

/// A goal pursued only on a belief about the actor itself (`only_if`: `agent.<predicate>`) that nothing supplies is
/// never pursued. ANIMUS judges it (the actor package holds everything that can supply a belief), and SCRIBE shows
/// the warning at the goal's `only_if`. What the actor `knows` of itself, and a sensor rule whose subject is the
/// fixed name `agent`, each supply it.
#[test]
fn a_goal_that_waits_on_a_fact_about_the_actor_that_nothing_supplies_is_warned_at_only_if() {
    use scribe::world::Severity;
    let waiting = with_field(doc(), "goals", "goal:hunt", "only_if", r#"{"agent.sworn": true}"#);
    let warned = |d: &Value| {
        let c = compile(d);
        assert!(c.package.is_some(), "a warning refuses nothing: {:?}", c.diagnostics);
        c.diagnostics.iter().filter(|d| d.path == "goals/goal:hunt/only_if").map(|d| (d.severity, d.source, d.code.clone(), d.message.clone())).collect::<Vec<_>>()
    };
    assert_eq!(
        warned(&waiting),
        vec![(
            Severity::Warning,
            "runtime",
            "ACTOR_PACKAGE_INVALID".to_string(),
            "nothing makes agent.sworn = true and no agent starts out believing it; the goal is pursued only after an agent is told so".to_string()
        )]
    );
    // What an actor knows of itself at the start.
    assert_eq!(warned(&with_field(waiting.clone(), "actors", "agent:a", "knows", r#"{"agent.sworn": true}"#)), vec![]);
    assert_eq!(warned(&with_field(waiting.clone(), "actors", "agent:a", "knows", r#"{"agent.sworn": false}"#)).len(), 1, "knowing otherwise is not knowing it");
    // A sensor rule that teaches it of the actor it reaches.
    let sensed = |value: &str| {
        with_section(waiting.clone(), "perception", &format!(
            r#"[{{"id": "perception:oath", "label": "Taking the oath", "event_type": "example:oath", "subject": {{"value": "agent"}},
                "predicate": {{"value": "sworn"}}, "value": {{"value": {value}}}, "recipients": {{"payload": "who"}}}}]"#
        ))
    };
    assert_eq!(warned(&sensed("true")), vec![]);
    assert_eq!(warned(&sensed("false")).len(), 1, "a rule that teaches otherwise does not supply it");
}
