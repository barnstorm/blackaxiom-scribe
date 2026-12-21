//! ANIMUS authoring in the studio (BA-CAR-001 SC-01, batch 2): every ANIMUS definition the actors view had no form
//! for gets one, and each is taken through create, edit, validate, save and export, then loaded and run by ANIMUS
//! alone (SCRIBE AUT-003; guidance 4.2: "an actor composer, capability and action catalog, motivation editor, belief
//! inspector, goal and activity editor, decision profile editor").
//!
//! The forms are the studio page's own: `tests/page/harness.js` runs `src/studio_ui.html`'s script under Node with a
//! small stand-in for the browser's document, adds each definition with the page's own "+" and fills it through the
//! controls the page renders (found by their `data-fk`), and gives back the document the page posted. The document
//! then goes through the studio's real path (`POST /api/doc`, `GET /api/state`, `POST /api/export`), and the exported
//! actor package is loaded with `animus::AgentPackage::from_value`, instantiated and stepped. Where a world is needed
//! it is a small world of this file's own behind ANIMUS's provider contract (`animus::WorldProvider`), not EDICT.

use animus::content::{perception_from_value, perception_to_value, ActivityDefinition, AgentPackage, AgentSpec, DecisionProfile, RoutineSpec};
use animus::motivation::{AgentActionDef, GoalDef, TemporalConstraint};
use animus::InferenceRule;
use nexus::{json, Value};
use scribe::studio::StudioState;
use scribe::workspace::{list, text, Project};
use std::collections::BTreeSet;

fn v(t: &str) -> Value {
    json::parse(t).unwrap()
}

fn keys_of(v: &Value) -> BTreeSet<String> {
    v.as_map().map(|m| m.keys().map(|k| k.to_string()).collect()).unwrap_or_default()
}

/// The top-level keys a list of form fields writes (`output.subject` writes `output`).
fn field_keys(fields: &[Value]) -> BTreeSet<String> {
    fields.iter().map(|f| text(f, "key").split('.').next().unwrap().to_string()).collect()
}

fn kind_form<'a>(catalog: &'a Value, kind: &str) -> &'a Value {
    list(catalog, "kinds").iter().find(|k| text(k, "kind") == kind).unwrap_or_else(|| panic!("no form for {kind}"))
}

fn set_of(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// SC-01 (inventory of each supported runtime schema): the form catalogue the page renders covers every field ANIMUS
/// reads for each definition the actors view had no form for, and writes none that ANIMUS does not read. The keys
/// ANIMUS reads are taken from ANIMUS itself: a definition with every field set, parsed by its own loader and written
/// back by its own writer. A field the existing inspectors already edit is named with the document key it uses and
/// the package key `actors::compile` writes it to.
#[test]
fn the_form_catalogue_covers_every_field_animus_reads() {
    let catalog = scribe::forms::catalog();

    // Sensor rules (spec 8): every key of ANIMUS's sensor rule is a field of the form, and nothing else.
    let rule = perception_from_value(&v(r#"{"id": "p", "event_type": "e", "subject": {"payload": "who"}, "predicate": {"value": "p"}, "value": {"value": true},
        "confidence": 500, "confidence_from": "c", "recipients": {"payload": "w"}, "expires_after": 3, "evidence_fields": ["x"], "repeat": "ignore"}"#))
    .unwrap();
    let form = kind_form(&catalog, "perception_rule");
    let mut written = field_keys(list(form, "fields"));
    written.insert("id".into());
    assert_eq!(written, keys_of(&perception_to_value(&rule)), "sensor rule");
    assert_eq!((text(form, "section"), text(form, "view"), text(form, "module")), ("perception", "actors", "actors"));

    // Learning rules (A8). The picture of what the numbers come to is drawn, not written.
    let learning = animus::LearningRule::from_value(&v(r#"{"id": "l", "event_type": "e", "subject": {"payload": "who"}, "predicate": {"value": "p"}, "value": {"value": true}, "rate": 5}"#)).unwrap();
    let form = kind_form(&catalog, "learning_rule");
    let mut written = field_keys(list(form, "fields"));
    assert!(written.remove("curve"));
    written.insert("id".into());
    assert_eq!(written, keys_of(&learning.to_value()), "learning rule");

    // Inference rules (spec 8): premises, output (subject, predicate, value) and the confidence factor.
    let inference = InferenceRule::from_value(&v(r#"{"id": "i", "premises": [{"subject": "a", "predicate": "b", "value": 1}], "output": {"subject": "a", "predicate": "c", "value": 2}, "confidence_factor": 700}"#)).unwrap();
    let form = kind_form(&catalog, "inference_rule");
    let mut written = field_keys(list(form, "fields"));
    written.insert("id".into());
    let full = inference.to_value();
    assert_eq!(written, keys_of(&full), "inference rule");
    let output: BTreeSet<String> = list(form, "fields").iter().filter_map(|f| text(f, "key").strip_prefix("output.").map(str::to_string)).collect();
    assert_eq!(output, keys_of(full.get("output").unwrap()), "the conclusion's parts");
    let premise = list(form, "fields").iter().find(|f| text(f, "key") == "premises").unwrap();
    assert_eq!(field_keys(list(premise, "cols")), keys_of(&list(&full, "premises")[0]), "a premise's parts");

    // Activities (A4.1): every field of the definition, with none left at its default so each is written.
    let activity = ActivityDefinition::from_value(&v(r#"{"id": "a", "version": 2, "subject_archetypes": ["x"], "required_capabilities": ["c"], "goals": ["g"], "progress_units": 3, "conflict_scope": "s", "interruptible": false}"#)).unwrap();
    let mut written = field_keys(list(kind_form(&catalog, "activity"), "fields"));
    written.insert("id".into());
    assert_eq!(written, keys_of(&activity.to_value()), "activity");

    // Routines (A4.4). `actor` and `archetype` are exclusive, so the routine's keys are taken from one of each.
    let by_archetype = RoutineSpec::from_value(&v(r#"{"id": "r", "archetype": "x", "activity": "a", "interval_ticks": 2, "first_tick": 3, "required_units": 4, "max_overlap": 2, "conflict_scope": "s"}"#)).unwrap();
    let by_actor = RoutineSpec::from_value(&v(r#"{"id": "r", "actor": "y", "activity": "a"}"#)).unwrap();
    let mut read = keys_of(&by_archetype.to_value());
    read.extend(keys_of(&by_actor.to_value()));
    let mut written = field_keys(list(kind_form(&catalog, "routine"), "fields"));
    written.insert("id".into());
    assert_eq!(written, read, "routine");

    // Decision profiles (A6.1, A9): the four bindings, the version and both stages, each stage's three parts.
    let profile = DecisionProfile::from_value(&v(r#"{"id": "d", "version": 2, "archetype": "x", "agent": "y", "group": "z", "fidelity": "individual",
        "goal": {"provider": "reference", "budget": 5, "version": "1"}, "plan": {"provider": "host:p", "budget": 9, "version": "2"}}"#))
    .unwrap();
    let full = profile.to_value();
    let form = kind_form(&catalog, "decision_profile");
    let mut written = field_keys(list(form, "fields"));
    written.insert("id".into());
    assert_eq!(written, keys_of(&full), "decision profile");
    for stage in ["goal", "plan"] {
        let f = list(form, "fields").iter().find(|f| text(f, "key") == stage).unwrap();
        assert_eq!(text(f, "type"), "group");
        assert_eq!(field_keys(list(f, "fields")), keys_of(full.get(stage).unwrap()), "the {stage} stage");
        // A stage added in the page is one ANIMUS loads as it is.
        assert!(DecisionProfile::from_value(&Value::map([("id", "d".into()), (stage, f.get("make").unwrap().clone())])).is_ok());
    }

    // Goals (spec 9.2): what the goal inspector edited before, and what this batch adds, together write every key of
    // ANIMUS's goal definition. Document key -> package key.
    let goal = GoalDef::from_value(&v(r#"{"id": "g", "priority_class": 1, "urgency": 1, "preference": 1, "obligation": 1, "expected_benefit": 1, "estimated_cost": 1, "risk": 1,
        "desired_state": {"a.b": true}, "min_commitment_ticks": 1, "interruptible": false, "need_trigger": {"need": "n", "min": 1},
        "eligibility": {"a.c": true}, "terms": [{"input": {"need": "n"}, "weight": 1}]}"#))
    .unwrap();
    let before = [
        ("id", "id"), ("priority_class", "priority_class"), ("urgency", "urgency"), ("preference", "preference"), ("obligation", "obligation"),
        ("expected_benefit", "expected_benefit"), ("estimated_cost", "estimated_cost"), ("risk", "risk"), ("wants", "desired_state"),
        ("min_commitment_ticks", "min_commitment_ticks"), ("need", "need_trigger"),
    ];
    let added = [("interruptible", "interruptible"), ("only_if", "eligibility"), ("weights", "terms")];
    let fields = list(catalog.get("actor_fields").unwrap(), "goal");
    // The execution window: every key of ANIMUS's `TemporalConstraint`, which the kernel takes from a host
    // (`set_goal_temporal`), so the actor bindings carry it under the same keys.
    let window = keys_of(&TemporalConstraint { earliest_tick: Some(1), deadline_tick: Some(2) }.to_value());
    assert_eq!(window, set_of(&["earliest_tick", "deadline_tick"]));
    assert_eq!(field_keys(fields), added.iter().map(|(d, _)| d.to_string()).chain(window.iter().cloned()).collect(), "the goal inspector's new fields");
    assert_eq!(before.iter().chain(added.iter()).map(|(_, p)| p.to_string()).collect::<BTreeSet<_>>(), keys_of(&goal.to_value()), "goal");

    // Actions (spec 10.1). `retry_after` writes the package's per-action failure cooldown.
    let action = AgentActionDef::from_value(&v(r#"{"id": "a", "preconditions": {"a.b": true}, "predicted_effects": {"a.c": true}, "cost": 2, "duration_ticks": 2,
        "required_capabilities": ["c"], "required_reservations": ["r"], "interruptible": false, "parameters": [{"name": "t", "believed": "b"}]}"#))
    .unwrap();
    let before = [("id", "id"), ("requires", "preconditions"), ("produces", "predicted_effects"), ("cost", "cost"), ("duration_ticks", "duration_ticks"), ("capabilities", "required_capabilities"), ("targets", "parameters")];
    let added = [("interruptible", "interruptible"), ("reservations", "required_reservations")];
    let fields = list(catalog.get("actor_fields").unwrap(), "action");
    assert_eq!(field_keys(fields), set_of(&["interruptible", "reservations", "retry_after"]), "the action inspector's new fields");
    assert_eq!(before.iter().chain(added.iter()).map(|(_, p)| p.to_string()).collect::<BTreeSet<_>>(), keys_of(&action.to_value()), "action");

    // Actors (spec 7.1). Capabilities are the archetype's; `profile` writes the package's profile overrides, and
    // `sees` the actor bindings for a host (ANIMUS's agent has no field for it).
    let agent = AgentSpec::from_value(&v(r#"{"id": "a", "archetype": "x", "location": "p", "needs": {"n": 1}, "capabilities": ["c"], "memberships": ["g"], "preferences": {"q": 1},
        "beliefs": [{"subject": "a", "predicate": "b"}]}"#))
    .unwrap();
    let before = [("id", "id"), ("archetype", "archetype"), ("knows", "beliefs"), ("archetype.capabilities", "capabilities")];
    let added = [("location", "location"), ("needs", "needs"), ("preferences", "preferences"), ("groups", "memberships")];
    let fields = list(catalog.get("actor_fields").unwrap(), "actor");
    assert_eq!(field_keys(fields), set_of(&["location", "needs", "preferences", "groups", "profile", "sees"]), "the actor inspector's new fields");
    assert_eq!(before.iter().chain(added.iter()).map(|(_, p)| p.to_string()).collect::<BTreeSet<_>>(), keys_of(&agent.to_value()), "actor");

    // Archetypes as profiles (A6.1): an archetype's goals and actions are the profile's.
    let fields = list(catalog.get("actor_fields").unwrap(), "archetype");
    assert_eq!(field_keys(fields), set_of(&["goals", "actions", "preferences"]));

    // Kernel settings (spec 9.2, 10.2, 20).
    assert_eq!(field_keys(list(&catalog, "actor_settings")), set_of(&["goal_hysteresis", "failure_cooldown_ticks", "max_planning_expansions"]));

    // Every section of the package is authored somewhere: a package with every section set, as ANIMUS writes it.
    let mut pkg = AgentPackage::new("p", "1", 1);
    pkg.failure_cooldown_ticks = 9;
    let full = v(&json::encode(&pkg.to_value()));
    let mut sections = keys_of(&full);
    for k in ["profiles", "profile_overrides", "perception_rules", "learning_rules", "action_failure_cooldowns", "belief_decay", "fidelity", "collectives", "activities", "routines", "decision_profiles"] {
        sections.insert(k.into()); // written only when present
    }
    let authored_in: &[(&str, &str)] = &[
        ("format", "the format"), ("format_version", "the format"), ("package_hash", "the format"),
        ("package_id", "project"), ("version", "project"), ("seed", "project"),
        ("goal_hysteresis", "actor_settings"), ("failure_cooldown_ticks", "actor_settings"), ("max_planning_expansions", "actor_settings"),
        ("need_rules", "needs"), ("goals", "goals"), ("actions", "actions"), ("agents", "actors"),
        ("inference_rules", "form inference_rule"), ("perception_rules", "form perception_rule"), ("learning_rules", "form learning_rule"), ("activities", "form activity"), ("routines", "form routine"),
        ("decision_profiles", "form decision_profile"), ("profiles", "archetypes"), ("profile_overrides", "actors"), ("action_failure_cooldowns", "actions"),
        ("belief_decay", "life"), ("fidelity", "life"), ("collectives", "life"),
    ];
    assert_eq!(sections, authored_in.iter().map(|(k, _)| k.to_string()).collect::<BTreeSet<_>>(), "a section of the package with no place to author it");

    // The studio sends exactly this catalogue to the page.
    let dir = std::env::temp_dir().join(format!("scribe-animus-catalog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert_eq!(state.get("forms"), Some(&catalog));
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ the page, driven

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-animus-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// A step of the page harness (`tests/page/harness.js`).
fn step(pairs: &[(&str, &str)]) -> Value {
    Value::Map(pairs.iter().map(|(k, v)| (k.into(), Value::from(*v))).collect())
}
fn add(group: &str) -> Value {
    step(&[("do", "add"), ("group", group)])
}
fn set(fk: &str, value: &str) -> Value {
    step(&[("do", "set"), ("fk", fk), ("value", value)])
}
fn click(fk: &str) -> Value {
    step(&[("do", "click"), ("fk", fk)])
}
fn view(label: &str) -> Value {
    step(&[("do", "view"), ("label", label)])
}
fn pick(kind: &str, id: &str) -> Value {
    Value::map([("do", "pick".into()), ("sel", Value::map([("kind", kind.into()), ("id", id.into())]))])
}
fn package() -> Value {
    step(&[("do", "package")])
}
fn see(text: &str) -> Value {
    step(&[("do", "see"), ("text", text)])
}
const ACTORS: &str = "Goals & actions";

/// Runs the studio page's script under Node on the studio's current state, does `steps` on its controls, and posts
/// the document the page ended with to the studio (`POST /api/doc`, as the page does). Returns the studio's state.
fn drive(studio: &mut StudioState, steps: Vec<Value>) -> Value {
    drive_page(studio, steps).0
}

/// As `drive`, and also gives back what the harness reports of the page itself (its own forms under `life`).
fn drive_page(studio: &mut StudioState, steps: Vec<Value>) -> (Value, Value) {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (_, state) = studio.handle("GET", "/api/state", "");
    let dir = temp_dir(&format!("page-{}", RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    let (state_path, steps_path, out_path) = (dir.join("state.json"), dir.join("steps.json"), dir.join("out.json"));
    std::fs::write(&state_path, json::encode(&state)).unwrap();
    std::fs::write(&steps_path, json::encode(&Value::List(steps))).unwrap();
    let root = env!("CARGO_MANIFEST_DIR");
    let out = std::process::Command::new("node")
        .arg(format!("{root}/tests/page/harness.js"))
        .arg(format!("{root}/src/studio_ui.html"))
        .args([&state_path, &steps_path, &out_path])
        .output()
        .expect("the page tests run the studio page under Node.js, which must be on the PATH");
    let result = std::fs::read_to_string(&out_path).ok().and_then(|t| json::parse(&t).ok()).unwrap_or(Value::Null);
    assert!(out.status.success(), "the page could not do a step: {}\n{}", String::from_utf8_lossy(&out.stderr), json::encode(&result));
    assert!(list(&result, "toasts").is_empty(), "the page refused something: {:?}", list(&result, "toasts"));
    let doc = result.get("doc").cloned().expect("the page's document");
    let (status, state) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    assert_eq!(status, 200, "{state:?}");
    let _ = std::fs::remove_dir_all(&dir);
    (state, result)
}

fn diagnostics(state: &Value) -> Vec<(String, String, String)> {
    list(state, "diagnostics").iter().map(|d| (text(d, "severity").to_string(), text(d, "path").to_string(), text(d, "message").to_string())).collect()
}

/// `GET /api/state` shows no error and no warning from the actors, then `POST /api/export`; returns the actor
/// package as ANIMUS alone reads it, and the export's actor bindings (for a host).
fn validate_and_export(studio: &mut StudioState) -> (AgentPackage, Value) {
    let (_, state) = studio.handle("GET", "/api/state", "");
    let errors: Vec<_> = diagnostics(&state).into_iter().filter(|(s, _, _)| s == "error").collect();
    assert!(errors.is_empty(), "{errors:?}");
    let (status, reply) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 200, "{reply:?} {:?}", diagnostics(&state));
    let file = |end: &str| list(&reply, "files").iter().filter_map(Value::as_str).find(|f| f.ends_with(end)).unwrap_or_else(|| panic!("{end} is written: {reply:?}")).to_string();
    let read = |path: String| json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    // From here on only ANIMUS reads the package.
    let pkg = AgentPackage::from_value(&read(file(".animuspack.json"))).expect("ANIMUS loads the exported package");
    (pkg, read(file(".actorbindings.json")))
}

/// A project made with the blank template, with the shared names the fixture needs declared in the page: predicates,
/// capabilities, event types and observer policies (the world view's forms; ANIMUS checks its package against them).
fn studio_with_names(name: &str, predicates: &[&str], capabilities: &[&str], events: &[&str], policies: &[&str]) -> (std::path::PathBuf, StudioState) {
    let dir = temp_dir(name);
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let mut steps = vec![view("Structure")];
    for p in predicates {
        steps.extend([add("Predicates"), set("id", p)]);
    }
    for c in capabilities {
        steps.extend([add("Capabilities"), set("id", c)]);
    }
    for e in events {
        steps.extend([add("Event types"), set("id", e)]);
    }
    for p in policies {
        steps.extend([add("Observer policies"), set("id", p)]);
    }
    drive(&mut studio, steps);
    (dir, studio)
}

/// An archetype made in the page's roster, with its actors.
fn archetype_steps(id: &str, capabilities: &str, actors: &[&str]) -> Vec<Value> {
    let mut steps = vec![view(ACTORS), add("Roster"), set("id", id), set("ar.caps", capabilities)];
    for a in actors {
        steps.extend([pick("archetype", id), click("ar.addActor"), set("ac.id", a)]);
    }
    steps
}

// ------------------------------------------------------------------------------------------------ a world for ANIMUS

/// A world of this file's own, reached by ANIMUS only through its provider contract (`animus::WorldProvider`): it
/// publishes the events a test gives it and takes every command. It stands for whatever fills the world slot.
#[derive(Clone, Default)]
struct TestWorld(std::sync::Arc<std::sync::Mutex<Vec<nexus::Event>>>);

impl TestWorld {
    fn publish(&self, tick: i64, event_type: &str, subject: &str, payload: Value) {
        self.publish_under(tick, event_type, subject, payload, nexus::provider::PUBLIC_POLICY);
    }
    /// An event the world publishes under one visibility policy: only an observer holding it may read it (NEXUS 8).
    fn publish_under(&self, tick: i64, event_type: &str, subject: &str, payload: Value, visibility: &str) {
        let mut events = self.0.lock().unwrap();
        let seq = events.len() as u64 + 1;
        events.push(nexus::Event {
            event_id: format!("test:ev:{seq}"),
            source: "test:world".into(),
            sequence: seq,
            tick,
            event_type: event_type.into(),
            actor_id: None,
            subject_ids: vec![subject.into()],
            payload,
            cause_event_ids: vec![],
            correlation_id: None,
            visibility: visibility.into(),
            schema_version: 1,
        });
    }
}

impl animus::WorldProvider for TestWorld {
    fn describe(&self) -> animus::world_provider::ProviderInfo {
        animus::world_provider::ProviderInfo { id: "test:world".into(), read_only: false, supports_cancel: false, authority_scopes: vec![] }
    }
    fn snapshot(&self) -> nexus::Result<animus::WorldSnapshot> {
        Ok(animus::WorldSnapshot { revision: "r0".into(), cursor: 0, watermark: 1_000_000, facts: vec![] })
    }
    fn watermark(&self) -> i64 {
        1_000_000
    }
    fn poll_events(&self, after: u64, limit: usize) -> nexus::Result<Vec<nexus::Event>> {
        Ok(self.0.lock().unwrap().iter().filter(|e| e.sequence > after).take(limit).cloned().collect())
    }
    fn query(&self, _query: &Value) -> nexus::Result<Value> {
        Ok(Value::Null)
    }
    fn validate(&self, _command_type: &str, _params: &Value) -> nexus::Result<bool> {
        Ok(true)
    }
    fn submit(&mut self, command_id: &str, _command_type: &str, _params: &Value) -> nexus::Result<nexus::Receipt> {
        Ok(nexus::Receipt::new(command_id, nexus::Status::Accepted))
    }
    fn status(&self, command_id: &str) -> nexus::Result<nexus::Receipt> {
        Ok(nexus::Receipt::new(command_id, nexus::Status::Accepted))
    }
    fn boxed_clone(&self) -> Box<dyn animus::WorldProvider> {
        Box::new(self.clone())
    }
}

/// What `actor` believes of `subject.predicate`: (value, confidence, expiry tick).
fn belief(k: &animus::AnimusKernel, actor: &str, subject: &str, predicate: &str) -> Option<(Value, i64, Option<i64>)> {
    k.beliefs[actor].belief(subject, predicate).map(|b| (b.value, b.confidence, b.expiry_tick))
}

#[test]
fn malformed_learning_cannot_disappear_during_export() {
    for bad in [r#"{"id":"learning:bell"}"#, "true", "null", r#""bell""#] {
        let mut doc = v(r#"{"modules":{"actors":true}}"#);
        if let Value::Map(fields) = &mut doc {
            fields.insert("learning".into(), v(bad));
        }
        let result = scribe::actors::compile(&doc);
        assert!(result.diagnostics.iter().any(|d| d.path == "learning" && d.code == "INVALID_FIELD"), "{bad}: {:?}", result.diagnostics);
        assert!(result.errors() > 0);
    }
}

/// Addendum A8, made in the page: the bell comes to mean food when the two happen together, and the link weakens when
/// they happen apart. The numbers are turned on the knobs, the picture says what they come to by the arithmetic
/// ANIMUS uses, and ANIMUS alone runs the exported package to the same numbers. A rule that could never move its
/// estimate is refused at the rule.
#[test]
fn a_learning_rule_is_made_in_the_page_and_runs_on_animus_alone() {
    let (dir, mut studio) = studio_with_names("learning", &["ringing", "means_food"], &[], &["local:rang", "local:fed"], &[]);
    let mut steps = archetype_steps("local:dog", "", &["agent:a"]);
    steps.extend([
        add("Sensor rules"),
        set("id", "perception:ring"),
        set("fm.event_type", "local:rang"),
        set("fm.predicate.v", "ringing"),
        set("fm.expires_after", "2"),
        add("Learning rules"),
        set("id", "learning:bell"),
        set("fm.event_type", "local:fed"),
        set("fm.subject.k", "payload"),
        set("fm.subject.v", "near"),
        set("fm.predicate.value", "means_food"),
        see("evidence against"),
        click("fm.given.add"),
        set("fm.given.0.k", "{subject}.ringing"),
        see("Happening apart teaches nothing."),
        set("fm.otherwise", "0"),
        set("fm.rate.knob", "300"),
        set("fm.initial.knob", "100"),
        see("apart"),
        see("Half way up after 2 lessons. It settles at 997"),
        see("Without lessons it stays as it is."),
    ]);
    drive(&mut studio, steps);
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(
        pkg.learning_rules.iter().map(|r| r.to_value()).collect::<Vec<_>>(),
        [v(r#"{"id": "learning:bell", "event_type": "local:fed", "subject": {"payload": "near"}, "predicate": {"value": "means_food"}, "value": {"value": true}, "recipients": "visible",
            "given": {"{subject}.ringing": true}, "otherwise": 0, "rate": 300, "min": 0, "max": 1000, "initial": 100, "keep_evidence_ticks": 100, "evidence_fields": []}"#)]
    );
    let rule = pkg.learning_rules[0].arithmetic();
    let ups: Vec<i64> = std::iter::successors(Some(100), |x| rule.step(*x, 1000).ok()).take(400).collect();
    assert_eq!((ups.iter().position(|x| *x >= 550), ups[399]), (Some(2), 997), "the picture and the engine agree");

    let mut k = pkg.instantiate().unwrap();
    let world = TestWorld::default();
    k.register_provider(Box::new(world.clone())).unwrap();
    let near = || Value::map([("near", "bell:1".into())]);
    world.publish(1, "local:rang", "bell:1", v("{}"));
    world.publish(1, "local:fed", "dish:1", near());
    k.step(1, 100).unwrap();
    assert_eq!(belief(&k, "agent:a", "bell:1", "means_food"), Some((ups[1].into(), 1000, None)), "together");
    k.step(8, 100).unwrap();
    world.publish(9, "local:fed", "dish:1", near());
    k.step(9, 100).unwrap();
    assert_eq!(belief(&k, "agent:a", "bell:1", "means_food"), Some((rule.step(ups[1], 0).unwrap().into(), 1000, None)), "apart");

    // The fading knob opens or makes the fading rule of this estimate; a step too small to move it is refused.
    drive(&mut studio, vec![view(ACTORS), pick("learning_rule", "learning:bell"), click("fm.curve.fade"), pick("learning_rule", "learning:bell"), see("Without lessons it is forgotten after 100 ticks"), set("fm.max", "3"), set("fm.initial", "0"), see("Evidence for it no longer moves it from 0.")]);
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert!(diagnostics(&state).iter().any(|(s, path, _)| s == "error" && path == "learning/learning:bell/rate"), "{:?}", diagnostics(&state));
    let _ = std::fs::remove_dir_all(dir);
}

/// SC-01.T1 and T2 for sensor rules and inference rules (ANIMUS spec 8: "Implement sensor providers"; "An inference
/// rule must declare its input predicates, output predicate, and confidence calculation"). Both are added with the
/// page's "+" in the actors view and filled through their controls: the sensor rule reads its subject from a payload
/// field, writes its predicate and value here, perceives at confidence 700 for 6 ticks, and only for those the
/// payload names; the inference rule concludes an enemy from an insult at a factor of 800. ANIMUS alone loads the
/// exported package and runs it against a world that publishes one insult: the actor it names believes it with that
/// confidence and expiry and its evidence, the other actor learns nothing, and the conclusion follows at 560. An
/// edit made in the page (confidence 900, factor 500, every actor perceives) changes what ANIMUS does.
#[test]
fn sensor_and_inference_rules_are_made_in_the_page_and_run_on_animus_alone() {
    let (dir, mut studio) = studio_with_names("sensor", &["insulted_me", "enemy"], &[], &["local:insulted"], &[]);
    let mut steps = archetype_steps("local:soldier", "", &["agent:a", "agent:b"]);
    steps.extend([
        add("Sensor rules"),
        set("id", "perception:insult"),
        set("fm.label", "Being insulted"),
        set("fm.event_type", "local:insulted"),
        set("fm.subject.k", "payload"),
        set("fm.subject.v", "by"),
        set("fm.predicate.v", "insulted_me"),
        set("fm.value.v", "true"),
        set("fm.confidence", "700"),
        set("fm.recipients.k", "payload"),
        set("fm.recipients.p", "whom"),
        set("fm.expires_after", "6"),
        set("fm.evidence_fields", "by, whom"),
    ]);
    steps.extend([
        add("Inference rules"),
        set("id", "inference:grudge"),
        click("fm.premises.add"),
        set("fm.premises.0.subject", "agent:b"),
        set("fm.premises.0.predicate", "insulted_me"),
        set("fm.premises.0.value", "true"),
        set("fm.output.subject", "agent:b"),
        set("fm.output.predicate", "enemy"),
        set("fm.output.value", "true"),
        set("fm.confidence_factor", "800"),
    ]);
    drive(&mut studio, steps);

    let (pkg, _) = validate_and_export(&mut studio);
    let rule = pkg.perception_rules.iter().find(|r| r.id == "perception:insult").expect("the sensor rule is in the package");
    assert_eq!(
        perception_to_value(rule),
        v(r#"{"id": "perception:insult", "event_type": "local:insulted", "subject": {"payload": "by"}, "predicate": {"value": "insulted_me"}, "value": {"value": true},
            "confidence": 700, "confidence_from": null, "recipients": {"payload": "whom"}, "expires_after": 6, "evidence_fields": ["by", "whom"]}"#)
    );
    assert_eq!(pkg.inference_rules.len(), 1);
    assert_eq!(pkg.inference_rules[0].to_value(), v(r#"{"id": "inference:grudge", "premises": [{"subject": "agent:b", "predicate": "insulted_me", "value": true}], "output": {"subject": "agent:b", "predicate": "enemy", "value": true}, "confidence_factor": 800}"#));

    // ANIMUS alone: a world publishes that agent:b insulted agent:a.
    let run = |pkg: &AgentPackage| {
        let mut k = pkg.instantiate().unwrap();
        let world = TestWorld::default();
        k.register_provider(Box::new(world.clone())).unwrap();
        world.publish(1, "local:insulted", "agent:b", Value::map([("by", "agent:b".into()), ("whom", Value::List(vec!["agent:a".into()]))]));
        k.step(1, 100).unwrap();
        k.step(2, 100).unwrap();
        k
    };
    let k = run(&pkg);
    assert_eq!(belief(&k, "agent:a", "agent:b", "insulted_me"), Some((Value::Bool(true), 700, Some(7))), "perceived at the rule's confidence, forgotten 6 ticks on");
    let evidence = k.beliefs["agent:a"].belief("agent:b", "insulted_me").expect("perceived").evidence;
    assert_eq!((evidence.get("rule"), evidence.get("by")), (Some(&Value::from("perception:insult")), Some(&Value::from("agent:b"))), "{evidence:?}");
    assert_eq!(belief(&k, "agent:b", "agent:b", "insulted_me"), None, "the payload does not name agent:b, so it perceives nothing");
    assert_eq!(belief(&k, "agent:a", "agent:b", "enemy"), Some((Value::Bool(true), 560, None)), "concluded at 700 x 800 / 1000");
    assert_eq!(belief(&k, "agent:b", "agent:b", "enemy"), None, "agent:b holds no premise");

    // An edit in the page: perceived at 900 by everyone the event reaches, concluded at half.
    let steps = vec![
        view(ACTORS),
        pick("perception_rule", "perception:insult"),
        set("fm.confidence", "900"),
        set("fm.recipients.k", "visible"),
        pick("inference_rule", "inference:grudge"),
        set("fm.confidence_factor", "500"),
    ];
    drive(&mut studio, steps);
    let (pkg, _) = validate_and_export(&mut studio);
    let k = run(&pkg);
    assert_eq!(belief(&k, "agent:a", "agent:b", "insulted_me"), Some((Value::Bool(true), 900, Some(7))));
    assert_eq!(belief(&k, "agent:b", "agent:b", "insulted_me"), Some((Value::Bool(true), 900, Some(7))), "now everyone the event reaches perceives it");
    assert_eq!(belief(&k, "agent:a", "agent:b", "enemy"), Some((Value::Bool(true), 450, None)));

    // The saved project holds what the page made, with its name.
    let saved = Project::load(&dir).unwrap().doc;
    let rule = list(&saved, "perception").iter().find(|r| text(r, "id") == "perception:insult").cloned().unwrap();
    assert_eq!((text(&rule, "label"), rule.get("recipients")), ("Being insulted", Some(&Value::from("visible"))));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The activity instances of one actor, as (definition, required units, conflict scope, goals, interruptible, status).
fn activities_of(k: &animus::AnimusKernel, actor: &str) -> Vec<(String, i64, String, Vec<String>, bool, String)> {
    k.activities
        .values()
        .filter(|a| a.subject_id == actor)
        .map(|a| (a.definition_id.clone(), a.required_units, a.conflict_scope.clone(), a.goal_refs.clone(), a.interruptible, a.status.as_str().to_string()))
        .collect()
}

/// SC-01.T1 and T2 for activities and routines (addendum A4.1: "Permitted subject types and required capabilities
/// ... progress units ... conflict scopes ... Applicable goal ... references ... Interruption boundaries"; A4.4: "A
/// routine must define a recurrence condition, activity template ... maximum overlap"). An activity for guards that
/// needs a capability, serves a goal, completes after three units in the duty scope and cannot be interrupted, a
/// routine of it for every guard every four ticks from tick 2, and a second routine for one guard only that
/// overrides the units and the scope: all made in the page. ANIMUS alone registers one routine per actor named,
/// opens each occurrence when it falls due with what the definition and the routine say, holds the overlap at one,
/// refuses to interrupt the activity and refuses it to a clerk. After an edit in the page (interruptible, clerks
/// permitted, every two ticks) the activity is suspended for urgent work, and the clerk is refused only for the
/// capability it lacks.
#[test]
fn activities_and_routines_are_made_in_the_page_and_run_on_animus_alone() {
    let (dir, mut studio) = studio_with_names("activities", &[], &["patrolling"], &[], &[]);
    let mut steps = archetype_steps("local:guard", "patrolling", &["guard:1", "guard:2"]);
    steps.extend(archetype_steps("local:clerk", "", &["clerk:1"]));
    steps.extend([add("Goals"), set("id", "local:keep_watch")]);
    steps.extend([
        add("Activities"),
        set("id", "activity:patrol"),
        set("fm.label", "Patrol"),
        set("fm.version", "2"),
        set("fm.subject_archetypes.local:guard", "on"),
        set("fm.required_capabilities", "patrolling"),
        set("fm.goals.local:keep_watch", "on"),
        set("fm.progress_units", "3"),
        set("fm.conflict_scope", "duty"),
        set("fm.interruptible", ""),
    ]);
    steps.extend([
        add("Routines"),
        set("id", "routine:rounds"),
        set("fm.archetype", "local:guard"),
        set("fm.activity", "activity:patrol"),
        set("fm.interval_ticks", "4"),
        set("fm.first_tick", "2"),
        set("fm.max_overlap", "1"),
    ]);
    steps.extend([
        add("Routines"),
        set("id", "routine:extra"),
        set("fm.actor", "guard:1"),
        set("fm.activity", "activity:patrol"),
        set("fm.interval_ticks", "10"),
        set("fm.first_tick", "3"),
        set("fm.required_units", "5"),
        // Overlap is counted per activity, whichever routine opened it: guard:1's patrol of the first routine is open.
        set("fm.max_overlap", "2"),
        set("fm.conflict_scope", "extra"),
    ]);
    drive(&mut studio, steps);

    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(
        pkg.activities.iter().map(ActivityDefinition::to_value).collect::<Vec<_>>(),
        vec![v(r#"{"id": "activity:patrol", "version": 2, "subject_archetypes": ["local:guard"], "required_capabilities": ["patrolling"], "goals": ["local:keep_watch"], "progress_units": 3, "conflict_scope": "duty", "interruptible": false}"#)]
    );
    assert_eq!(
        pkg.routines.iter().map(RoutineSpec::to_value).collect::<Vec<_>>(),
        vec![
            v(r#"{"id": "routine:rounds", "archetype": "local:guard", "activity": "activity:patrol", "interval_ticks": 4, "first_tick": 2, "max_overlap": 1}"#),
            v(r#"{"id": "routine:extra", "actor": "guard:1", "activity": "activity:patrol", "interval_ticks": 10, "first_tick": 3, "required_units": 5, "max_overlap": 2, "conflict_scope": "extra"}"#),
        ]
    );

    // ANIMUS alone: one routine per actor named, each occurrence opened when due.
    let mut k = pkg.instantiate().unwrap();
    assert_eq!(k.routines.keys().cloned().collect::<BTreeSet<_>>(), set_of(&["routine:extra:guard:1", "routine:rounds:guard:1", "routine:rounds:guard:2"]));
    k.step(1, 100).unwrap();
    assert!(k.activities.is_empty(), "nothing is due at tick 1");
    k.step(2, 100).unwrap();
    let patrol = |units: i64, scope: &str, interruptible: bool| ("activity:patrol".to_string(), units, scope.to_string(), vec!["local:keep_watch".to_string()], interruptible, "active".to_string());
    assert_eq!(activities_of(&k, "guard:2"), vec![patrol(3, "duty", false)], "the definition's units, scope, goals and interruption");
    assert_eq!(activities_of(&k, "clerk:1"), vec![], "the routine is for guards");
    k.step(3, 100).unwrap();
    assert_eq!(activities_of(&k, "guard:1"), vec![patrol(3, "duty", false), patrol(5, "extra", false)], "the second routine's own units and scope");
    for t in 4..=6 {
        k.step(t, 100).unwrap();
    }
    assert_eq!(activities_of(&k, "guard:2").len(), 1, "at tick 6 the next occurrence is due, but one is still open and the overlap is one");
    // The activity cannot be interrupted, and a clerk may not carry it out.
    let refused = k.interrupt_for_urgent("guard:2", "duty", "alarm").unwrap_err();
    assert!(refused.message.contains("uninterruptible"), "{}", refused.message);
    let clerk = k.start_activity(animus::agency::ActivityInstance::new("activity.clerk", "activity:patrol", "clerk:1", 3, 6)).unwrap_err();
    assert_eq!(clerk.code, nexus::ErrorCode::NotAuthorised, "{}", clerk.message);

    // An edit in the page: interruptible, clerks too, every two ticks.
    let steps = vec![
        view(ACTORS),
        pick("activity", "activity:patrol"),
        set("fm.interruptible", "on"),
        set("fm.subject_archetypes.local:clerk", "on"),
        pick("routine", "routine:rounds"),
        set("fm.interval_ticks", "2"),
        set("fm.max_overlap", "2"),
    ];
    drive(&mut studio, steps);
    let (pkg, _) = validate_and_export(&mut studio);
    let mut k = pkg.instantiate().unwrap();
    for t in 1..=4 {
        k.step(t, 100).unwrap();
    }
    assert_eq!(activities_of(&k, "guard:2"), vec![patrol(3, "duty", true), patrol(3, "duty", true)], "due at ticks 2 and 4, two may be open at once");
    let suspended = k.interrupt_for_urgent("guard:2", "duty", "alarm").unwrap();
    assert_eq!(suspended.len(), 2);
    assert!(activities_of(&k, "guard:2").iter().all(|a| a.5 == "suspended"), "{:?}", activities_of(&k, "guard:2"));
    let clerk = k.start_activity(animus::agency::ActivityInstance::new("activity.clerk", "activity:patrol", "clerk:1", 3, 4)).unwrap_err();
    assert_eq!(clerk.code, nexus::ErrorCode::PreconditionFailed, "a clerk may now, but lacks the capability: {}", clerk.message);
    assert!(clerk.message.contains("patrolling"));

    let saved = Project::load(&dir).unwrap().doc;
    let routine = list(&saved, "routines").iter().find(|r| text(r, "id") == "routine:rounds").cloned().unwrap();
    assert_eq!(routine.get("interval_ticks"), Some(&Value::Int(2)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Tells `actor` a fact, as a world or a host would (the kernel's observation queue).
fn tell(k: &mut animus::AnimusKernel, actor: &str, subject: &str, predicate: &str, value: Value, tick: i64) {
    k.push_observation(animus::Observation { recipient: actor.into(), subject: subject.into(), predicate: predicate.into(), value, tick, source: "test:host".into(), confidence: 1000, expiry_tick: None, evidence: Value::Null })
        .unwrap();
}

fn goal_of(k: &animus::AnimusKernel, actor: &str) -> Option<String> {
    k.agents[actor].current_goal.clone()
}

/// A goal's utility for an actor, as ANIMUS computes it.
fn utility(k: &animus::AnimusKernel, actor: &str, goal: &str) -> i64 {
    k.goals.iter().find(|g| g.id == goal).unwrap().utility(&k.agents[actor], &k.beliefs[actor])
}

/// SC-01.T1 and T2 for a goal's eligibility, weighted terms and interruption, and the kernel's goal hysteresis (ANIMUS
/// 9.2: "Each goal definition must include an identifier, eligibility predicate ... utility function ... interruption
/// policy"; "Define weights and normalization in domain data"; "Use hysteresis"). Two goals and the needs, actions and
/// actors they need are made in the page: rest, weighted by the fatigue need, and avenge, pursued only while the actor
/// believes it was insulted, weighted by its aggression and by the threat it believes the other poses, and not
/// interruptible; the hysteresis is set in the page's Deciding settings. ANIMUS alone: the actor rests (400) until it
/// is told of the insult and the threat, then avenges (900 + 300 = 1200); the other actor, as fatigued but told
/// nothing, rests. After edits in the page (the aggression weighs nothing, the hysteresis is 900) the same news
/// leaves the actor resting: 300 beats 400 by nothing, and a higher hysteresis holds a switch that would otherwise be
/// taken.
#[test]
fn goal_eligibility_terms_and_hysteresis_are_made_in_the_page_and_run_on_animus_alone() {
    let (dir, mut studio) = studio_with_names("goals", &["rested", "punished", "insulted", "threat"], &[], &[], &[]);
    // A need that does not change by itself, so the utilities below are exact.
    let mut steps = vec![view(ACTORS), add("Needs"), set("id", "local:fatigue"), set("n.rate", "0")];
    steps.extend(archetype_steps("local:soldier", "", &["agent:a", "agent:b"]));
    for (actor, aggression) in [("agent:a", "900"), ("agent:b", "100")] {
        steps.extend([
            pick("actor", actor),
            set("ac.needs.new", "local:fatigue"),
            set("ac.needs.local:fatigue", "400"),
            set("ac.preferences.new", "aggression"),
            set("ac.preferences.aggression", aggression),
        ]);
    }
    // A new goal starts with the page's defaults (a need trigger, urgency, benefit, commitment); these are cleared so
    // that a goal's utility is its weighted terms alone.
    let plain_goal = |id: &str| vec![add("Goals"), set("id", id), set("g.need", ""), set("g.urgency", "0"), set("g.expected_benefit", "0"), set("g.min_commitment_ticks", "0")];
    steps.extend(plain_goal("local:rest"));
    steps.extend([click("g.wants.add"), set("g.wants.0.k", "self.rested"), click("g.weights.add")]);
    steps.extend(plain_goal("local:avenge"));
    steps.extend([
        click("g.wants.add"),
        set("g.wants.0.k", "agent:b.punished"),
        click("g.only_if.add"),
        set("g.only_if.0.k", "self.insulted"),
        click("g.weights.add"),
        set("g.weights.0.k", "preference"),
        set("g.weights.0.name", "aggression"),
        set("g.weights.0.weight", "1000"),
        click("g.weights.add"),
        set("g.weights.1.k", "belief"),
        set("g.weights.1.name", "agent:b.threat"),
        set("g.weights.1.weight", "500"),
        set("g.interruptible", ""),
    ]);
    steps.extend([add("Actions"), set("id", "local:sleep"), click("a.pro.add"), set("a.pro.0.k", "self.rested")]);
    steps.extend([add("Actions"), set("id", "local:punish"), click("a.pro.add"), set("a.pro.0.k", "agent:b.punished")]);
    steps.extend([pick("actor_settings", "actor_settings"), set("ks.goal_hysteresis", "100")]);
    drive(&mut studio, steps);

    let (pkg, _) = validate_and_export(&mut studio);
    let avenge = pkg.goals.iter().find(|g| g.id == "local:avenge").unwrap().to_value();
    assert_eq!(avenge.get("eligibility"), Some(&v(r#"{"self.insulted": true}"#)));
    assert_eq!(avenge.get("terms"), Some(&v(r#"[{"input": {"preference": "aggression"}, "weight": 1000}, {"input": {"belief": "agent:b.threat"}, "weight": 500}]"#)));
    assert_eq!(avenge.get("interruptible"), Some(&Value::Bool(false)));
    let rest = pkg.goals.iter().find(|g| g.id == "local:rest").unwrap().to_value();
    assert_eq!((rest.get("terms"), rest.get("interruptible")), (Some(&v(r#"[{"input": {"need": "local:fatigue"}, "weight": 1000}]"#)), Some(&Value::Bool(true))));
    assert_eq!(pkg.goal_hysteresis, 100);
    let a = pkg.agents.iter().find(|a| a.id == "agent:a").unwrap();
    assert_eq!((a.needs.get("local:fatigue"), a.preferences.get("aggression")), (Some(&400), Some(&900)));

    // ANIMUS alone.
    let run = |pkg: &AgentPackage| {
        let mut k = pkg.instantiate().unwrap();
        k.step(1, 100).unwrap();
        let first = (goal_of(&k, "agent:a"), goal_of(&k, "agent:b"));
        tell(&mut k, "agent:a", "self", "insulted", true.into(), 2);
        tell(&mut k, "agent:a", "agent:b", "threat", 600.into(), 2);
        k.step(2, 100).unwrap();
        k.step(3, 100).unwrap();
        (first, k)
    };
    let (first, k) = run(&pkg);
    assert_eq!(first, (Some("local:rest".into()), Some("local:rest".into())), "avenge is not eligible before the insult");
    assert_eq!((utility(&k, "agent:a", "local:rest"), utility(&k, "agent:a", "local:avenge")), (400, 1200), "fatigue 400; aggression 900 + threat 600 x 500 / 1000");
    assert_eq!(goal_of(&k, "agent:a"), Some("local:avenge".into()), "1200 beats 400 by more than the hysteresis of 100");
    assert_eq!(goal_of(&k, "agent:b"), Some("local:rest".into()), "agent:b was told nothing");
    assert!(!k.goals.iter().find(|g| g.id == "local:avenge").unwrap().interruptible, "the interruption policy reaches the kernel");

    // Edits in the page: the aggression weighs nothing.
    drive(&mut studio, vec![view(ACTORS), pick("goal", "local:avenge"), set("g.weights.0.weight", "0")]);
    let (pkg, _) = validate_and_export(&mut studio);
    let (_, k) = run(&pkg);
    assert_eq!(utility(&k, "agent:a", "local:avenge"), 300);
    assert_eq!(goal_of(&k, "agent:a"), Some("local:rest".into()), "300 does not beat 400");
    // The aggression weighs again, and the hysteresis is 900: 1200 does not beat 400 + 900.
    drive(&mut studio, vec![view(ACTORS), pick("goal", "local:avenge"), set("g.weights.0.weight", "1000"), pick("actor_settings", "actor_settings"), set("ks.goal_hysteresis", "900")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(pkg.goal_hysteresis, 900);
    let (_, k) = run(&pkg);
    assert_eq!(utility(&k, "agent:a", "local:avenge"), 1200);
    assert_eq!(goal_of(&k, "agent:a"), Some("local:rest".into()), "held by the hysteresis");
    // Cleared in the page, the kernel's own hysteresis (50) applies again and the package does not name it.
    drive(&mut studio, vec![view(ACTORS), pick("actor_settings", "actor_settings"), set("ks.goal_hysteresis", "")]);
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(saved.get("actor_settings"), None, "an empty settings form leaves no section behind");
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(pkg.goal_hysteresis, animus::KernelConfig::new("", 0).goal_hysteresis);
    let (_, k) = run(&pkg);
    assert_eq!(goal_of(&k, "agent:a"), Some("local:avenge".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The intents of one actor not yet ended, as (action, reserved resources).
fn open_intents(k: &animus::AnimusKernel, actor: &str) -> Vec<(String, Vec<String>)> {
    k.intents
        .values()
        .filter(|i| i.agent_id == actor && !i.status.is_terminal())
        .map(|i| (i.action_type.clone(), i.reservations.iter().map(|r| k.active_reservations[r].reservation.resource.clone()).collect()))
        .collect()
}

/// Fails the open intent of `actor`, as an executor reports it.
fn fail(k: &mut animus::AnimusKernel, actor: &str, tick: i64) {
    let id = k.intents.values().find(|i| i.agent_id == actor && !i.status.is_terminal()).map(|i| i.intent_id.clone()).expect("an open intent");
    k.apply_outcome(animus::ActionOutcome { intent_id: id.clone(), outcome_id: format!("out:{id}"), status: animus::IntentStatus::Failed, completion_tick: tick, effects: Value::Map(Default::default()), event_refs: vec![], reason_code: "FAILED".into() })
        .unwrap();
}

/// SC-01.T1 and T2 for an action's reservations, retry and interruption, and the kernel's failure cooldown and planner
/// budget (ANIMUS 10.1: `required_reservations`, `interruptibility`, `retry_policy`; 11.3: "Acquire multiple
/// reservations in stable resource order or as an atomic bundle"; 9.2: "failure cooldowns"; 10.2: "Support a bounded
/// search with limits for node expansions. Return BUDGET_EXHAUSTED when the search reaches a limit"). Two actors want
/// to rest; resting takes lying down, which reserves the bed, then sleeping. All made in the page, with lying down
/// retried two ticks after a failure and not interruptible. ANIMUS alone, with a bed for one (the host's capacity):
/// the first actor lies down holding the bed, the second is refused the bed and sends nothing; a failure releases the
/// bed and leaves lying down out for two ticks. After edits in the page the kernel's failure cooldown, set to seven,
/// applies to an action with no retry of its own, and a planner budget of one node expansion leaves the two-step
/// plan unfound (BUDGET_EXHAUSTED) where the kernel's own budget finds it.
#[test]
fn action_reservations_retry_and_planner_settings_are_made_in_the_page_and_run_on_animus_alone() {
    let (dir, mut studio) = studio_with_names("actions", &["lying", "rested"], &[], &[], &[]);
    let mut steps = archetype_steps("local:sleeper", "", &["agent:a", "agent:b"]);
    steps.extend([add("Goals"), set("id", "local:rest"), set("g.need", ""), set("g.min_commitment_ticks", "0"), click("g.wants.add"), set("g.wants.0.k", "self.rested")]);
    steps.extend([
        add("Actions"),
        set("id", "local:lie_down"),
        click("a.pro.add"),
        set("a.pro.0.k", "self.lying"),
        set("a.reservations", "bed"),
        set("a.retry_after", "2"),
        set("a.interruptible", ""),
    ]);
    steps.extend([add("Actions"), set("id", "local:sleep"), click("a.req.add"), set("a.req.0.k", "self.lying"), click("a.pro.add"), set("a.pro.0.k", "self.rested")]);
    drive(&mut studio, steps);

    let (pkg, _) = validate_and_export(&mut studio);
    let lie = pkg.actions.iter().find(|a| a.id == "local:lie_down").unwrap();
    assert_eq!((lie.required_reservations.clone(), lie.interruptible), (vec!["bed".to_string()], false));
    assert_eq!(pkg.action_failure_cooldowns.get("local:lie_down"), Some(&2));
    assert!(pkg.actions.iter().find(|a| a.id == "local:sleep").unwrap().required_reservations.is_empty());

    // ANIMUS alone; the host has one bed.
    let start = |pkg: &AgentPackage| {
        let mut k = pkg.instantiate().unwrap();
        k.resource_capacities.insert("bed".into(), 1);
        k.step(1, 100).unwrap();
        k
    };
    let mut k = start(&pkg);
    assert!(!k.actions.iter().find(|a| a.id == "local:lie_down").unwrap().interruptible, "the interruption policy reaches the kernel");
    assert_eq!(k.plans["agent:b"].steps, vec!["local:lie_down", "local:sleep"], "both plan to lie down, then sleep");
    assert_eq!(open_intents(&k, "agent:a"), vec![("local:lie_down".to_string(), vec!["bed".to_string()])], "the first holds the bed while it lies down");
    assert_eq!(open_intents(&k, "agent:b"), vec![], "the bed is taken: nothing is sent");
    assert_eq!(k.filter_events(Some("agent:b"), Some("reservation.conflict")).len(), 1);
    fail(&mut k, "agent:a", 1);
    assert!(k.active_reservations.is_empty(), "a failure releases the bed");
    assert_eq!(k.failure_cooldowns.get(&("agent:a".to_string(), "local:lie_down".to_string())), Some(&3), "failed at tick 1: the action's own retry of two ticks");

    // Edits in the page: lying down has no retry of its own; the kernel's failure cooldown is seven.
    drive(&mut studio, vec![view(ACTORS), pick("action", "local:lie_down"), set("a.retry_after", ""), pick("actor_settings", "actor_settings"), set("ks.failure_cooldown_ticks", "7")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert!(pkg.action_failure_cooldowns.is_empty());
    assert_eq!(pkg.failure_cooldown_ticks, 7);
    let mut k = start(&pkg);
    fail(&mut k, "agent:a", 1);
    assert_eq!(k.failure_cooldowns.get(&("agent:a".to_string(), "local:lie_down".to_string())), Some(&8), "failed at tick 1: the kernel's failure cooldown of seven");

    // And the planner may expand one node: the two-step plan is not found, and the kernel says why.
    drive(&mut studio, vec![view(ACTORS), pick("actor_settings", "actor_settings"), set("ks.max_planning_expansions", "1")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(pkg.max_planning_expansions, 1);
    let k = start(&pkg);
    assert!(!k.plans.contains_key("agent:a"), "no plan within one expansion");
    let rejected: Vec<_> = k.filter_events(Some("agent:a"), Some("plan.rejected")).iter().map(|e| e.reason_code.clone()).collect();
    assert_eq!(rejected, vec!["BUDGET_EXHAUSTED".to_string()]);
    assert_eq!(open_intents(&k, "agent:a"), vec![]);

    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(saved.get("actor_settings"), Some(&v(r#"{"failure_cooldown_ticks": 7, "max_planning_expansions": 1}"#)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Hands out what the kernel dispatched, as an executor takes it (spec 11.2 Dispatched -> Running): (intent, action).
fn taken(k: &mut animus::AnimusKernel) -> Vec<(String, String)> {
    k.take_dispatched().into_iter().map(|i| (i.intent_id, i.action_type)).collect()
}

/// Reports an intent's terminal outcome, as its executor does.
fn ended(k: &mut animus::AnimusKernel, intent_id: &str, status: animus::IntentStatus, tick: i64) {
    let applied = k
        .apply_outcome(animus::ActionOutcome { intent_id: intent_id.into(), outcome_id: format!("out:{intent_id}"), status, completion_tick: tick, effects: Value::Map(Default::default()), event_refs: vec![], reason_code: "OK".into() })
        .unwrap();
    assert!(applied, "the outcome of {intent_id} is applied");
}

/// The guard's watch activity: (status, confirmed units, intents under way).
fn watch_activity(k: &animus::AnimusKernel) -> (String, i64, Vec<String>) {
    let a = k.activities.values().find(|a| a.subject_id == "agent:g" && a.definition_id == "activity:watch").expect("the routine opened the watch");
    (a.status.as_str().to_string(), a.confirmed_units, a.active_intent_ids.clone())
}

/// SC-01.T2 for a goal's and an action's interruption policy (ANIMUS 9.2: "Each goal definition must include ...
/// interruption policy"; "A critical interruption must cancel or suspend only actions that permit interruption. An
/// uninterruptible operation must finish or reach a declared safe boundary before the next conflicting action begins";
/// addendum A4.5 step 1: "Check the interruption policy and the active action's safe boundary"; A6.4: "Give applicable
/// hard constraints and interruption rules precedence over scores"). A guard keeps the gate (class 1): it takes the
/// post, then stands watch. A fire makes fleeing eligible, a goal of class 2. All of it is made in the page: the two
/// goals, keeping the gate not interruptible; the three actions, standing watch not interruptible; the watch activity
/// in the `post` scope, serving the gate, and a routine that opens it for the guard. ANIMUS alone:
/// - the goal: told of the fire while the post is taken, the guard keeps the gate (`goal.held`, instead of fleeing),
///   stands watch, and flees only once it believes the gate guarded (the goal is met);
/// - the action: urgent work in the `post` scope while the watch is under way asks its executor for no cancellation;
///   the watch runs to its outcome, which counts, and the activity is suspended only then.
/// Edited in the page, first the goal and then the action to interruptible, each changes only its own run: the guard
/// drops the gate for the fire at once, and the watch is asked to stop and counts nothing.
#[test]
fn goal_and_action_interruption_are_made_in_the_page_and_run_on_animus_alone() {
    let (dir, mut studio) = studio_with_names("interruption", &["duty", "post_taken", "guarded", "fire", "safe"], &[], &[], &[]);
    let mut steps = archetype_steps("local:guard", "", &["agent:g"]);
    // Each goal's utility is its expected benefit alone, and it is pursued only while its condition is believed.
    let goal = |id: &str, class: &str, benefit: &str, wants: &str, only_if: &str| {
        vec![
            add("Goals"),
            set("id", id),
            set("g.need", ""),
            set("g.urgency", "0"),
            set("g.expected_benefit", benefit),
            set("g.min_commitment_ticks", "0"),
            set("g.priority_class", class),
            click("g.wants.add"),
            set("g.wants.0.k", wants),
            click("g.only_if.add"),
            set("g.only_if.0.k", only_if),
        ]
    };
    steps.extend(goal("local:keep_gate", "1", "100", "self.guarded", "self.duty"));
    steps.push(set("g.interruptible", ""));
    steps.extend(goal("local:flee", "2", "50", "self.safe", "self.fire"));
    steps.extend([add("Actions"), set("id", "local:take_post"), click("a.pro.add"), set("a.pro.0.k", "self.post_taken")]);
    steps.extend([
        add("Actions"),
        set("id", "local:stand_watch"),
        click("a.req.add"),
        set("a.req.0.k", "self.post_taken"),
        click("a.pro.add"),
        set("a.pro.0.k", "self.guarded"),
        set("a.interruptible", ""),
    ]);
    steps.extend([add("Actions"), set("id", "local:run_away"), click("a.pro.add"), set("a.pro.0.k", "self.safe")]);
    steps.extend([
        add("Activities"),
        set("id", "activity:watch"),
        set("fm.goals.local:keep_gate", "on"),
        set("fm.progress_units", "3"),
        set("fm.conflict_scope", "post"),
        set("fm.interruptible", "on"),
    ]);
    steps.extend([
        add("Routines"),
        set("id", "routine:duty"),
        set("fm.actor", "agent:g"),
        set("fm.activity", "activity:watch"),
        set("fm.interval_ticks", "100"),
        set("fm.first_tick", "1"),
        set("fm.max_overlap", "1"),
    ]);
    drive(&mut studio, steps);

    let flags = |pkg: &AgentPackage| {
        let goal = pkg.goals.iter().find(|g| g.id == "local:keep_gate").unwrap().to_value();
        let action = pkg.actions.iter().find(|a| a.id == "local:stand_watch").unwrap().interruptible;
        (goal.get("interruptible").cloned(), goal.get("priority_class").cloned(), action)
    };
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(flags(&pkg), (Some(Value::Bool(false)), Some(Value::Int(1)), false));
    assert_eq!(pkg.goals.iter().find(|g| g.id == "local:flee").unwrap().priority_class, 2);
    assert!(pkg.actions.iter().find(|a| a.id == "local:take_post").unwrap().interruptible);

    // The goal. Returns what was handed out at each of three ticks, the guard's goal after each, and the holds.
    type GoalRun = (Vec<Vec<String>>, Vec<Option<String>>, Vec<(String, String, Value)>);
    let goal_run = |pkg: &AgentPackage| -> GoalRun {
        let mut k = pkg.instantiate().unwrap();
        tell(&mut k, "agent:g", "self", "duty", true.into(), 0);
        let (mut sent, mut goals) = (Vec::new(), Vec::new());
        for t in 1..=3 {
            k.step(t, 100).unwrap();
            let out = taken(&mut k);
            sent.push(out.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>());
            goals.push(goal_of(&k, "agent:g"));
            // What went out is done, and the world tells the guard so; the fire breaks out while the post is taken.
            for (intent, action) in out {
                ended(&mut k, &intent, animus::IntentStatus::Committed, t);
                let done = match action.as_str() {
                    "local:take_post" => "post_taken",
                    "local:stand_watch" => "guarded",
                    _ => "safe",
                };
                tell(&mut k, "agent:g", "self", done, true.into(), t);
            }
            if t == 1 {
                tell(&mut k, "agent:g", "self", "fire", true.into(), t);
            }
        }
        let held = k.filter_events(Some("agent:g"), Some("goal.held")).iter().map(|e| (e.correlation_id.clone(), e.reason_code.clone(), e.detail.clone())).collect();
        (sent, goals, held)
    };
    let names = |v: &[&[&str]]| v.iter().map(|s| s.iter().map(|x| x.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
    let some = |v: &[&str]| v.iter().map(|x| Some(x.to_string())).collect::<Vec<_>>();
    let held_run: GoalRun = (
        names(&[&["local:take_post"], &["local:stand_watch"], &["local:run_away"]]),
        some(&["local:keep_gate", "local:keep_gate", "local:flee"]),
        vec![("local:keep_gate".to_string(), "UNINTERRUPTIBLE".to_string(), v(r#"{"instead_of": "local:flee"}"#))],
    );
    let dropped_run: GoalRun = (names(&[&["local:take_post"], &["local:run_away"], &[]]), some(&["local:keep_gate", "local:flee", "local:flee"]), vec![]);
    assert_eq!(goal_run(&pkg), held_run, "the gate is kept against the emergency until it is guarded, then the guard flees");

    // The action. Urgent work in the watch's scope while the watch is under way; returns the cancellations asked of
    // the executor, the activity just after the interruption, the deferrals, the activity once the watch ends, and
    // the actions committed.
    type ActionRun = (Vec<(String, String)>, (String, i64, Vec<String>), Vec<(String, String)>, (String, i64, Vec<String>), Vec<String>);
    let action_run = |pkg: &AgentPackage| -> ActionRun {
        let mut k = pkg.instantiate().unwrap();
        tell(&mut k, "agent:g", "self", "duty", true.into(), 0);
        k.step(1, 100).unwrap();
        let post = taken(&mut k);
        assert_eq!(post.iter().map(|(_, a)| a.as_str()).collect::<Vec<_>>(), ["local:take_post"]);
        ended(&mut k, &post[0].0, animus::IntentStatus::Committed, 1);
        tell(&mut k, "agent:g", "self", "post_taken", true.into(), 1);
        k.step(2, 100).unwrap();
        let watch = taken(&mut k);
        assert_eq!(watch.iter().map(|(_, a)| a.as_str()).collect::<Vec<_>>(), ["local:stand_watch"]);
        let watch = watch[0].0.clone();
        assert_eq!(k.intents[&watch].status, animus::IntentStatus::Running, "the executor has it");
        assert_eq!(watch_activity(&k), ("active".to_string(), 1, vec![watch.clone()]), "the post counts, the watch is under way");
        let suspended = k.interrupt_for_urgent("agent:g", "post", "FIRE").unwrap();
        assert_eq!(suspended.len(), 1);
        let interrupted = watch_activity(&k);
        let deferred = k.filter_events(Some("agent:g"), Some("interruption.deferred")).iter().map(|e| (e.correlation_id.clone(), e.reason_code.clone())).collect();
        let cancels = k.take_cancellations();
        // The executor answers: a watch asked to stop is stopped, one not asked runs to its end.
        k.step(3, 100).unwrap();
        assert!(taken(&mut k).is_empty(), "nothing else is sent while the activity is suspending or suspended");
        let status = if cancels.is_empty() { animus::IntentStatus::Committed } else { animus::IntentStatus::Cancelled };
        ended(&mut k, &watch, status, 3);
        let done = k.intents.values().filter(|i| i.status == animus::IntentStatus::Committed).map(|i| i.action_type.clone()).collect();
        (cancels, interrupted, deferred, watch_activity(&k), done)
    };
    let intent_of = |run: &ActionRun| run.1 .2.first().cloned().unwrap_or_default();
    let ran_to_outcome = |watch: &str| -> ActionRun {
        (
            vec![],
            ("suspending".to_string(), 1, vec![watch.to_string()]),
            vec![(watch.to_string(), "UNINTERRUPTIBLE".to_string())],
            ("suspended".to_string(), 2, vec![]),
            vec!["local:take_post".to_string(), "local:stand_watch".to_string()],
        )
    };
    let stopped = |watch: &str| -> ActionRun {
        (
            vec![(watch.to_string(), "SUSPENDED".to_string())],
            ("suspending".to_string(), 1, vec![watch.to_string()]),
            vec![],
            ("suspended".to_string(), 1, vec![]),
            vec!["local:take_post".to_string()],
        )
    };
    let run = action_run(&pkg);
    assert_eq!(run, ran_to_outcome(&intent_of(&run)), "no cancellation is asked; the watch runs to its outcome, which counts");

    // Edited in the page: keeping the gate may be interrupted. The goal gives way at once; the action is as it was.
    drive(&mut studio, vec![view(ACTORS), pick("goal", "local:keep_gate"), set("g.interruptible", "on")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(flags(&pkg), (Some(Value::Bool(true)), Some(Value::Int(1)), false));
    assert_eq!(goal_run(&pkg), dropped_run, "the emergency takes the guard off the gate at once");
    let run = action_run(&pkg);
    assert_eq!(run, ran_to_outcome(&intent_of(&run)), "the action's own policy still holds");

    // And standing watch may be interrupted: its executor is asked to stop it, and it counts nothing.
    drive(&mut studio, vec![view(ACTORS), pick("action", "local:stand_watch"), set("a.interruptible", "on")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(flags(&pkg), (Some(Value::Bool(true)), Some(Value::Int(1)), true));
    let run = action_run(&pkg);
    assert_eq!(run, stopped(&intent_of(&run)), "the watch is asked to stop and is suspended with the post alone counted");
    assert_eq!(goal_run(&pkg), dropped_run);

    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(find(&saved, "goals", "local:keep_gate").get("interruptible"), Some(&Value::Bool(true)));
    assert_eq!(find(&saved, "actions", "local:stand_watch").get("interruptible"), Some(&Value::Bool(true)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A host's goal provider: it takes the last candidate it is offered, and keeps who asked and with what budget.
struct LastChoice(std::rc::Rc<std::cell::RefCell<Vec<(String, u64)>>>);

impl animus::decision::DecisionProvider for LastChoice {
    fn name(&self) -> &str {
        "host:menu"
    }
    fn select_goal(&mut self, request: &animus::decision::GoalRequest) -> nexus::Result<animus::decision::GoalResult> {
        self.0.borrow_mut().push((request.agent_id.clone(), request.budget));
        Ok(request.candidates.last().map_or(animus::decision::GoalResult::None, |c| animus::decision::GoalResult::Selected(c.goal_id.clone())))
    }
    fn plan(&mut self, _request: &animus::decision::PlanRequest) -> nexus::Result<animus::decision::PlanOutcome> {
        Err(nexus::NexusError::new(nexus::ErrorCode::Unsupported, "this host decides goals only"))
    }
}

fn goal_ids(k: &animus::AnimusKernel, actor: &str) -> Vec<String> {
    k.profile_for(actor).0.iter().map(|g| g.id.clone()).collect()
}

/// The goal decisions of one actor: (goal, reason, provider).
fn goal_decisions(k: &animus::AnimusKernel, actor: &str) -> Vec<(String, String, Option<String>)> {
    k.filter_events(Some(actor), Some("goal.selected")).iter().map(|e| (e.correlation_id.clone(), e.reason_code.clone(), e.provider.clone())).collect()
}

/// SC-01.T1 and T2 for an actor's location, needs, preferences, groups, profile and visibility policies, archetypes as
/// profiles, and decision profiles (ANIMUS 7.1: "needs ... capabilities ... preferences ... memberships"; addendum
/// A6.1: "Resolve each archetype to a profile; permit per-agent, per-group, and per-fidelity overrides"; A9: "Define
/// per-profile budgets for decision work"). In the page: a place; guards that watch and cooks that cook, each
/// archetype naming its own goals and actions and a preference; a cook who uses the guards' profile; a cook who
/// starts at the place, is in the kitchen group, prefers otherwise and may read the barracks' policy; and a decision
/// profile that gives the kitchen group's goal stage to a host provider with a budget of five, and a second, more
/// specific, that binds one actor and leaves its stages to the kernel. ANIMUS alone resolves each actor's goals by
/// its archetype or its override, puts the kitchen cook's goal stage to the host within its budget, and decides for
/// the others itself. Edits in the page move the override and the binding, and ANIMUS follows them.
#[test]
fn actors_profiles_and_decision_profiles_are_made_in_the_page_and_run_on_animus_alone() {
    let (dir, mut studio) = studio_with_names("profiles", &["guarded", "fed"], &[], &[], &["local:barracks"]);
    let mut steps = vec![package(), set("pk.profile", "persistent_society"), view("Structure"), add("Places"), set("fm.params.name", "Kitchen")];
    let plain_goal = |id: &str, fact: &str| vec![add("Goals"), set("id", id), set("g.need", ""), click("g.wants.add"), set("g.wants.0.k", fact)];
    steps.push(view(ACTORS));
    steps.extend(plain_goal("local:keep_watch", "self.guarded"));
    steps.extend(plain_goal("local:cook_meal", "self.fed"));
    steps.extend([add("Actions"), set("id", "local:watch"), click("a.pro.add"), set("a.pro.0.k", "self.guarded")]);
    steps.extend([add("Actions"), set("id", "local:cook"), click("a.pro.add"), set("a.pro.0.k", "self.fed")]);
    steps.extend(archetype_steps("local:guard", "", &["guard:1"]));
    steps.extend([pick("archetype", "local:guard"), set("ar.goals.local:keep_watch", "on"), set("ar.actions.local:watch", "on"), set("ar.preferences.new", "vigilance"), set("ar.preferences.vigilance", "700")]);
    steps.extend(archetype_steps("local:cook", "", &["cook:1", "cook:2"]));
    steps.extend([pick("archetype", "local:cook"), set("ar.goals.local:cook_meal", "on"), set("ar.actions.local:cook", "on"), set("ar.preferences.new", "vigilance"), set("ar.preferences.vigilance", "100")]);
    steps.extend([pick("actor", "cook:1"), set("ac.profile", "local:guard")]);
    steps.extend([
        pick("actor", "cook:2"),
        set("ac.location", "place:1"),
        set("ac.groups", "kitchen"),
        set("ac.preferences.new", "vigilance"),
        set("ac.preferences.vigilance", "300"),
        set("ac.sees", "local:barracks"),
    ]);
    steps.extend([add("Decision profiles"), set("id", "decision:kitchen"), set("fm.group", "kitchen"), click("fm.goal.add"), set("fm.goal.provider", "host:menu"), set("fm.goal.budget", "5")]);
    steps.extend([add("Decision profiles"), set("id", "decision:guard"), set("fm.version", "3"), set("fm.agent", "guard:1"), set("fm.archetype", "local:guard"), set("fm.fidelity", "individual")]);
    drive(&mut studio, steps);

    let (pkg, bindings) = validate_and_export(&mut studio);
    assert_eq!(
        pkg.profiles.iter().map(|p| (p.id.clone(), p.goals.clone(), p.actions.clone())).collect::<Vec<_>>(),
        vec![("local:guard".into(), vec!["local:keep_watch".into()], vec!["local:watch".into()]), ("local:cook".into(), vec!["local:cook_meal".into()], vec!["local:cook".into()])]
    );
    assert_eq!(pkg.profile_overrides.get("cook:1").map(String::as_str), Some("local:guard"));
    let cook2 = pkg.agents.iter().find(|a| a.id == "cook:2").unwrap();
    assert_eq!(cook2.to_value(), v(r#"{"id": "cook:2", "archetype": "local:cook", "location": "place:1", "needs": {}, "capabilities": [], "memberships": ["kitchen"], "preferences": {"vigilance": 300}, "beliefs": []}"#));
    assert_eq!(pkg.agents.iter().find(|a| a.id == "guard:1").unwrap().preferences.get("vigilance"), Some(&700), "the archetype's preference");
    assert_eq!(
        pkg.decision_profiles.iter().map(DecisionProfile::to_value).collect::<Vec<_>>(),
        vec![
            v(r#"{"id": "decision:kitchen", "version": 1, "group": "kitchen", "goal": {"provider": "host:menu", "budget": 5}}"#),
            v(r#"{"id": "decision:guard", "version": 3, "archetype": "local:guard", "agent": "guard:1", "fidelity": "individual"}"#),
        ]
    );
    // The visibility policies are for the host: ANIMUS's agent has no field for them.
    assert_eq!(bindings.get("actors").and_then(|a| a.get("cook:2")).and_then(|c| c.get("policies")), Some(&v(r#"["local:barracks"]"#)));

    // ANIMUS alone, with the host's provider registered under the name the profile gives.
    let run = |pkg: &AgentPackage| {
        let mut k = pkg.instantiate().unwrap();
        let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        k.register_decision_provider("host:menu", Box::new(LastChoice(asked.clone()))).unwrap();
        k.step(1, 100).unwrap();
        let asked = asked.borrow().clone();
        (k, asked)
    };
    let (k, asked) = run(&pkg);
    assert_eq!(goal_ids(&k, "guard:1"), vec!["local:keep_watch"]);
    assert_eq!(goal_ids(&k, "cook:1"), vec!["local:keep_watch"], "the override: the guards' goals");
    assert_eq!(goal_ids(&k, "cook:2"), vec!["local:cook_meal"]);
    assert_eq!((k.agents["cook:2"].location.as_deref(), k.agents["cook:2"].memberships.contains("kitchen")), (Some("place:1"), true));
    assert_eq!(asked, vec![("cook:2".to_string(), 5)], "only the kitchen group's goal stage is the host's, within its budget");
    assert_eq!(goal_decisions(&k, "cook:2"), vec![("local:cook_meal".into(), "PROVIDER".into(), Some("host:menu".into()))]);
    assert_eq!(goal_decisions(&k, "guard:1"), vec![("local:keep_watch".into(), "UTILITY".into(), Some("reference".into()))], "bound to the guard profile, whose stages are the kernel's");
    assert_eq!(goal_decisions(&k, "cook:1"), vec![("local:keep_watch".into(), "UTILITY".into(), None)], "no profile binds cook:1");

    // Edits in the page: cook:1 uses its own archetype's goals and is the one the host decides for.
    drive(&mut studio, vec![view(ACTORS), pick("actor", "cook:1"), set("ac.profile", ""), pick("decision_profile", "decision:kitchen"), set("fm.group", ""), set("fm.agent", "cook:1")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert!(pkg.profile_overrides.is_empty());
    let (k, asked) = run(&pkg);
    assert_eq!(goal_ids(&k, "cook:1"), vec!["local:cook_meal"]);
    assert_eq!(asked, vec![("cook:1".to_string(), 5)]);
    assert_eq!(goal_decisions(&k, "cook:2"), vec![("local:cook_meal".into(), "UTILITY".into(), None)]);
    // The goal stage removed in the page: the profile binds cook:1 and the kernel decides both stages.
    drive(&mut studio, vec![view(ACTORS), pick("decision_profile", "decision:kitchen"), click("fm.goal.remove")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(pkg.decision_profiles[0].goal, None);
    let (k, asked) = run(&pkg);
    assert!(asked.is_empty());
    assert_eq!(goal_decisions(&k, "cook:1"), vec![("local:cook_meal".into(), "UTILITY".into(), Some("reference".into()))]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a host does with the export's actor bindings for ANIMUS, by ANIMUS's own host calls and plain reads of the
/// file (no SCRIBE code): it grants each actor listed there the visibility policies it names
/// (`set_agent_observer_policies`, ANIMUS's "whatever the host granted it") and gives each goal listed there its
/// execution window (`set_goal_temporal`). ANIMUS's package has a field for neither; the kernel takes both from a host.
fn host_applies(k: &mut animus::AnimusKernel, bindings: &Value) {
    for (actor, entry) in bindings.get("actors").and_then(Value::as_map).into_iter().flatten() {
        let policies: BTreeSet<String> = entry.get("policies").and_then(Value::as_list).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        k.set_agent_observer_policies(actor, policies).unwrap();
    }
    for (goal, window) in bindings.get("goals").and_then(Value::as_map).into_iter().flatten() {
        let tick = |key: &str| window.get(key).and_then(Value::as_int);
        k.set_goal_temporal(goal, TemporalConstraint { earliest_tick: tick("earliest_tick"), deadline_tick: tick("deadline_tick") });
    }
}

/// What the kernel hands its executor for `actor` this tick: (action, requested tick).
fn sent(k: &mut animus::AnimusKernel, actor: &str) -> Vec<(String, i64)> {
    k.take_dispatched().into_iter().filter(|i| i.agent_id == actor).map(|i| (i.action_type, i.requested_tick)).collect()
}

/// SC-01.T1 and T2 for a goal's deadline and execution window and an actor's visibility policies (ANIMUS 10.1 and
/// 11.1, AN-06: a goal's window binds the action sequence; I-06: an actor reads an event under a policy the host
/// granted it). Made in the page: a goal to deliver that may start at tick 3 and must be done by tick 10, a slow
/// cheap delivery (20 ticks) and a fast dear one (4 ticks), a sensor rule for an alarm, and one actor that may read
/// the barracks' policy. ANIMUS's package has no field for either (the kernel takes both from a host:
/// `set_goal_temporal`, `set_agent_observer_policies`), so SCRIBE writes them to the export's actor bindings, for the
/// host. ANIMUS alone loads the package, and a host that applies the bindings with ANIMUS's own calls gets: nothing
/// sent before tick 3, then the fast delivery (the slow one cannot finish by 10); and an alarm under the barracks'
/// policy believed by the actor granted it and by nobody else. Without the host's step the actor sends the slow
/// delivery at once and nobody sees the alarm. SCRIBE's own run applies the bindings too. Edits in the page (a
/// deadline of 5, the policy moved to the other actor, the window cleared) change what ANIMUS does.
#[test]
fn goal_windows_and_visibility_policies_are_made_in_the_page_and_reach_animus_through_the_host() {
    let (dir, mut studio) = studio_with_names("windows", &["delivered", "alarmed"], &[], &["local:alarm"], &["local:barracks"]);
    let mut steps = archetype_steps("local:courier", "", &["agent:a", "agent:b"]);
    steps.extend([
        add("Goals"),
        set("id", "local:deliver"),
        set("g.need", ""),
        set("g.min_commitment_ticks", "0"),
        click("g.wants.add"),
        set("g.wants.0.k", "self.delivered"),
        set("g.earliest_tick", "3"),
        set("g.deadline_tick", "10"),
    ]);
    for (id, cost, duration) in [("local:deliver_slow", "1", "20"), ("local:deliver_fast", "5", "4")] {
        steps.extend([add("Actions"), set("id", id), set("a.cost", cost), set("a.dur", duration), click("a.pro.add"), set("a.pro.0.k", "self.delivered")]);
    }
    steps.extend([
        add("Sensor rules"),
        set("id", "perception:alarm"),
        set("fm.event_type", "local:alarm"),
        set("fm.subject.k", "payload"),
        set("fm.subject.v", "at"),
        set("fm.predicate.v", "alarmed"),
        set("fm.value.v", "true"),
        set("fm.confidence", "1000"),
        set("fm.recipients.k", "visible"),
    ]);
    steps.extend([pick("actor", "agent:a"), set("ac.sees", "local:barracks")]);
    drive(&mut studio, steps);

    let (pkg, bindings) = validate_and_export(&mut studio);
    assert_eq!(bindings.get("goals"), Some(&v(r#"{"local:deliver": {"earliest_tick": 3, "deadline_tick": 10}}"#)), "the window, for the host");
    assert_eq!(bindings.get("actors"), Some(&v(r#"{"agent:a": {"entity": "", "policies": ["local:barracks"]}}"#)), "the policy, for the host");
    assert_eq!(pkg.goals.iter().find(|g| g.id == "local:deliver").map(|g| g.to_value()).and_then(|g| g.get("deadline_tick").cloned()), None, "ANIMUS's goal has no such key");
    let saved = Project::load(&dir).unwrap().doc;
    let goal = list(&saved, "goals").iter().find(|g| text(g, "id") == "local:deliver").cloned().unwrap();
    assert_eq!((goal.get("earliest_tick"), goal.get("deadline_tick")), (Some(&Value::Int(3)), Some(&Value::Int(10))));

    // ANIMUS alone, with the host's step: nothing before the window opens, then the delivery that meets the deadline.
    let deliver = |pkg: &AgentPackage, bindings: Option<&Value>, until: i64| {
        let mut k = pkg.instantiate().unwrap();
        if let Some(b) = bindings {
            host_applies(&mut k, b);
        }
        let per_tick: Vec<Vec<(String, i64)>> = (1..=until).map(|t| {
            k.step(t, 100).unwrap();
            sent(&mut k, "agent:a")
        }).collect();
        (k, per_tick)
    };
    let (_, per_tick) = deliver(&pkg, Some(&bindings), 3);
    assert_eq!(per_tick, vec![vec![], vec![], vec![("local:deliver_fast".to_string(), 3)]], "nothing before tick 3; then the fast delivery, as the slow one would end at 23");
    let (_, per_tick) = deliver(&pkg, None, 1);
    assert_eq!(per_tick, vec![vec![("local:deliver_slow".to_string(), 1)]], "without the host's step: the cheaper slow delivery, at once");

    // ANIMUS alone, with the host's step: the alarm under the barracks' policy reaches the actor granted it.
    let alarm = |pkg: &AgentPackage, bindings: Option<&Value>| {
        let mut k = pkg.instantiate().unwrap();
        if let Some(b) = bindings {
            host_applies(&mut k, b);
        }
        let world = TestWorld::default();
        k.register_provider(Box::new(world.clone())).unwrap();
        world.publish_under(1, "local:alarm", "place:barracks", Value::map([("at", "place:barracks".into())]), "local:barracks");
        k.step(1, 100).unwrap();
        k.step(2, 100).unwrap();
        ["agent:a", "agent:b"].map(|a| belief(&k, a, "place:barracks", "alarmed").map(|(value, _, _)| value))
    };
    assert_eq!(alarm(&pkg, Some(&bindings)), [Some(Value::Bool(true)), None], "only the actor that may read the barracks' policy");
    assert_eq!(alarm(&pkg, None), [None, None], "without the host's step nobody may read it");

    // SCRIBE's own run is a host too: it applies the bindings, so its actor starts the fast delivery at tick 3.
    let (status, report) = studio.handle("POST", "/api/actors_run", r#"{"run": {"id": "run:window", "until": 3}}"#);
    assert_eq!(status, 200, "{report:?}");
    let started: Vec<(i64, String)> = list(&report, "ticks")
        .iter()
        .flat_map(|t| {
            let tick = t.get("tick").and_then(Value::as_int).unwrap();
            list(t, "actors").iter().filter(|a| text(a, "id") == "agent:a").flat_map(|a| list(a, "events").to_vec()).filter(|e| text(e, "kind") == "started").map(move |e| (tick, text(&e, "action").to_string())).collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(started, vec![(3, "local:deliver_fast".to_string())]);

    // Edits in the page: a deadline of 5, which not even the fast delivery meets from tick 3; the policy moved to agent:b.
    drive(&mut studio, vec![view(ACTORS), pick("goal", "local:deliver"), set("g.deadline_tick", "5"), pick("actor", "agent:a"), set("ac.sees", ""), pick("actor", "agent:b"), set("ac.sees", "local:barracks")]);
    let (pkg, bindings) = validate_and_export(&mut studio);
    assert_eq!(bindings.get("goals"), Some(&v(r#"{"local:deliver": {"earliest_tick": 3, "deadline_tick": 5}}"#)));
    let (k, per_tick) = deliver(&pkg, Some(&bindings), 5);
    assert!(per_tick.iter().all(Vec::is_empty), "{per_tick:?}");
    assert!(!k.plans.contains_key("agent:a"));
    let rejected: BTreeSet<String> = k.filter_events(Some("agent:a"), Some("plan.rejected")).iter().map(|e| e.reason_code.clone()).collect();
    assert_eq!(rejected, set_of(&["INFEASIBLE_TEMPORAL"]));
    assert_eq!(alarm(&pkg, Some(&bindings)), [None, Some(Value::Bool(true))], "the policy is agent:b's now");

    // The window cleared in the page: the host has nothing to set, and the slow delivery goes at once.
    drive(&mut studio, vec![view(ACTORS), pick("goal", "local:deliver"), set("g.earliest_tick", ""), set("g.deadline_tick", "")]);
    let (pkg, bindings) = validate_and_export(&mut studio);
    assert_eq!(bindings.get("goals"), None);
    let (_, per_tick) = deliver(&pkg, Some(&bindings), 1);
    assert_eq!(per_tick, vec![vec![("local:deliver_slow".to_string(), 1)]]);
    let saved = Project::load(&dir).unwrap().doc;
    let goal = list(&saved, "goals").iter().find(|g| text(g, "id") == "local:deliver").cloned().unwrap();
    assert_eq!((goal.get("earliest_tick"), goal.get("deadline_tick")), (None, None));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A blank project with `sections` (a JSON object of sections) put in, made through the studio's document path.
fn studio_with(name: &str, sections: &str) -> (std::path::PathBuf, StudioState) {
    let dir = temp_dir(name);
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let mut doc = studio.project.doc.clone();
    if let (Value::Map(m), Value::Map(add)) = (&mut doc, json::parse(sections).unwrap()) {
        m.extend(add);
    }
    let (status, reply) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    assert_eq!(status, 200, "{reply:?}");
    (dir, studio)
}

/// Asserts each `(path, severity, source, words)` is among the studio's diagnostics, and, when one is an error, that
/// export is refused.
fn reported(studio: &mut StudioState, expected: &[(&str, &str, &str, &str)]) {
    let (_, state) = studio.handle("GET", "/api/state", "");
    let all: Vec<(String, String, String, String)> = list(&state, "diagnostics").iter().map(|d| (text(d, "path").into(), text(d, "severity").into(), text(d, "source").into(), text(d, "message").into())).collect();
    for (path, severity, source, words) in expected {
        assert!(
            all.iter().any(|(p, s, src, m)| p == path && s == severity && src == source && m.contains(words)),
            "expected {severity} from {source} at {path} saying {words:?}; got {all:#?}"
        );
    }
    let (status, _) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 400, "an export with these problems is refused");
}

/// The actors of the diagnostics fixtures: an archetype, two actors, a goal and an action that reaches it.
const BASE: &str = r#""modules": {"world": true, "narrative": false, "actors": true},
    "predicates": [{"id": "done", "type": "bool"}],
    "goals": [{"id": "local:g", "wants": {"self.done": true}}],
    "actions": [{"id": "local:act", "produces": {"self.done": true}}]"#;

/// SC-01.T3, first sentence: an invalid ANIMUS definition of each kind this batch authors produces an actionable
/// diagnostic: an error or a warning that names the definition and, where one field is wrong, the field
/// (`decision_profiles/<id>/goal/budget`, `actors/<id>/profile`), says what is wrong in words, and says who objected
/// (ANIMUS's own loader or `AgentPackage::validate`, or the editor's check of what ANIMUS would drop or clamp without
/// a word). Export is refused while an error stands, and the page shows each in the definition's own form. ANIMUS's
/// loader stops at the first entry it cannot read, so each of those is its own project; what `validate` and the
/// editor find is reported all at once.
#[test]
fn invalid_animus_definitions_are_reported_at_the_definition_and_shown_in_its_form() {
    let (dir, mut studio) = studio_with(
        "invalid",
        &format!(
            r#"{{{BASE},
          "archetypes": [{{"id": "local:soldier", "goals": ["local:none"], "preferences": {{"x": "high"}}}}],
          "actors": [
            {{"id": "agent:a", "archetype": "local:soldier", "needs": {{"local:none": 2000}}, "preferences": {{"x": "high"}}, "profile": "local:nothing",
             "sees": ["local:secret"], "location": "nowhere"}},
            {{"id": "agent:b", "archetype": "local:soldier", "groups": ["g1"]}}
          ],
          "inference_rules": [{{"id": "inference:wild", "premises": [{{"subject": "self", "predicate": "done", "value": true}}], "output": {{"subject": "self", "predicate": "done", "value": true}}, "confidence_factor": 1500}}],
          "activities": [{{"id": "activity:bad", "goals": ["local:none"], "subject_archetypes": ["local:nobody"]}}],
          "routines": [
            {{"id": "routine:both", "actor": "agent:a", "archetype": "local:soldier", "activity": "activity:bad"}},
            {{"id": "routine:lost", "actor": "agent:zz", "activity": "activity:none", "interval_ticks": 0}}
          ],
          "decision_profiles": [
            {{"id": "decision:a", "agent": "agent:zz", "fidelity": "sharp", "goal": {{"provider": "", "budget": 0}}}},
            {{"id": "decision:x", "group": "g1"}},
            {{"id": "decision:y", "fidelity": "individual"}}
          ],
          "perception": [{{"id": "perception:odd", "event_type": "local:unheard", "subject": {{"event_subject": true}}, "predicate": {{"value": "done"}}, "value": {{"value": true}}}}],
          "actor_settings": {{"max_planning_expansions": 0, "goal_hysteresis": "big"}}
        }}"#
        ),
    );
    // A goal and an action given invalid values in the page, through their own controls.
    drive(
        &mut studio,
        vec![
            view(ACTORS),
            pick("goal", "local:g"),
            click("g.only_if.add"),
            set("g.only_if.0.k", "nodot"),
            click("g.weights.add"),
            set("g.weights.0.name", "local:none"),
            click("g.weights.add"),
            set("g.weights.1.k", "belief"),
            set("g.weights.1.name", "nodot"),
            set("g.earliest_tick", "9"),
            set("g.deadline_tick", "4"),
            pick("action", "local:act"),
            set("a.retry_after", "-2"),
        ],
    );
    reported(
        &mut studio,
        &[
            ("goals/local:g/only_if", "error", "editor", "fact \"nodot\" must look like subject.predicate"),
            ("goals/local:g/weights", "warning", "editor", "need \"local:none\" is not defined"),
            ("goals/local:g/weights", "error", "editor", "belief \"nodot\" must look like subject.predicate"),
            ("goals/local:g/deadline_tick", "error", "editor", "the deadline, tick 4, is before the window opens at tick 9"),
            ("actions/local:act/retry_after", "error", "editor", "0 or more"),
            ("archetypes/local:soldier", "error", "runtime", "names goal local:none, which is not defined"),
            ("archetypes/local:soldier/preferences", "error", "editor", "x must be a whole number"),
            ("actors/agent:a/needs", "error", "runtime", "local:none must start between 0 and 1000"),
            ("actors/agent:a/needs", "warning", "editor", "\"local:none\", which is not a defined need"),
            ("actors/agent:a/preferences", "error", "editor", "x must be a whole number"),
            ("actors/agent:a/profile", "error", "runtime", "names profile local:nothing, which is not defined"),
            ("actors/agent:a/sees", "warning", "editor", "\"local:secret\" is not a declared observer policy"),
            ("actors/agent:a/location", "warning", "editor", "\"nowhere\" is not a place"),
            ("inference_rules/inference:wild", "error", "runtime", "confidence must be between 0 and 1000"),
            ("activities/activity:bad/goals", "error", "runtime", "names goal local:none"),
            ("activities/activity:bad/subject_archetypes", "error", "runtime", "names archetype local:nobody"),
            ("routines/routine:both", "error", "runtime", "names one of actor or archetype"),
            ("routines/routine:lost/actor", "error", "runtime", "names actor agent:zz"),
            ("routines/routine:lost/activity", "error", "runtime", "names activity activity:none"),
            ("routines/routine:lost/interval_ticks", "error", "runtime", "recurs at least every tick"),
            ("decision_profiles/decision:a/agent", "error", "runtime", "names agent agent:zz"),
            ("decision_profiles/decision:a/fidelity", "error", "runtime", "\"sharp\", which is not one of"),
            ("decision_profiles/decision:a/goal/provider", "error", "runtime", "names no provider"),
            ("decision_profiles/decision:a/goal/budget", "error", "runtime", "must be at least 1"),
            ("decision_profiles/decision:x", "error", "runtime", "and decision:y both match agent:b alike"),
            ("perception/perception:odd", "warning", "editor", "event type \"local:unheard\" is not declared"),
            ("actor_settings/max_planning_expansions", "error", "editor", "1 or more"),
            ("actor_settings/goal_hysteresis", "error", "editor", "whole number"),
        ],
    );
    // The page shows each where the author edits it.
    drive(
        &mut studio,
        vec![
            view(ACTORS),
            pick("goal", "local:g"),
            see("fact \"nodot\" must look like subject.predicate"),
            see("belief \"nodot\" must look like subject.predicate"),
            see("is before the window opens at tick 9"),
            pick("action", "local:act"),
            see("0 or more"),
            pick("archetype", "local:soldier"),
            see("names goal local:none"),
            pick("actor", "agent:a"),
            see("local:none must start between 0 and 1000"),
            see("names profile local:nothing"),
            see("\"local:secret\" is not a declared observer policy"),
            pick("inference_rule", "inference:wild"),
            see("confidence must be between 0 and 1000"),
            pick("activity", "activity:bad"),
            see("names archetype local:nobody"),
            pick("routine", "routine:lost"),
            see("names activity activity:none"),
            pick("decision_profile", "decision:a"),
            see("names no provider"),
            pick("decision_profile", "decision:x"),
            see("both match agent:b alike"),
            pick("perception_rule", "perception:odd"),
            see("is not declared"),
            pick("actor_settings", "actor_settings"),
            see("1 or more"),
        ],
    );
    let _ = std::fs::remove_dir_all(&dir);

    // What ANIMUS's loader cannot read is reported at the entry, named by its identifier, and shown in its form.
    let actors = r#""archetypes": [{"id": "local:soldier"}], "actors": [{"id": "agent:a", "archetype": "local:soldier"}]"#;
    for (name, section, path, words, kind, id) in [
        ("blind", r#""perception": [{"id": "perception:blind", "event_type": "local:e", "predicate": {"value": "done"}, "value": {"value": true}}]"#, "perception/perception:blind", "a perception rule needs subject", "perception_rule", "perception:blind"),
        ("neg", r#""decision_profiles": [{"id": "decision:neg", "agent": "agent:a", "plan": {"provider": "reference", "budget": -1}}]"#, "decision_profiles/decision:neg", "plan/budget must not be negative", "decision_profile", "decision:neg"),
        ("idle", r#""routines": [{"id": "routine:idle", "actor": "agent:a"}]"#, "routines/routine:idle", "activity", "routine", "routine:idle"),
        ("nothing", r#""inference_rules": [{"id": "inference:nothing", "premises": []}]"#, "inference_rules/inference:nothing", "output", "inference_rule", "inference:nothing"),
    ] {
        let (dir, mut studio) = studio_with(&format!("invalid-{name}"), &format!("{{{BASE}, {actors}, {section}}}"));
        reported(&mut studio, &[(path, "error", "runtime", words)]);
        drive(&mut studio, vec![view(ACTORS), pick(kind, id), see(words)]);
        let _ = std::fs::remove_dir_all(&dir);
    }
    // A weighted term with no input, written by hand in project.json (the page always gives one): the loader's refusal
    // is reported at the goal.
    let (dir, mut studio) = studio_with("invalid-term", &format!("{{{BASE}, {actors}}}"));
    let mut doc = studio.project.doc.clone();
    if let Value::Map(m) = &mut doc {
        if let Some(Value::List(goals)) = m.get_mut("goals") {
            if let Value::Map(g) = &mut goals[0] {
                g.insert("weights".into(), v(r#"[{"weight": 5}]"#));
            }
        }
    }
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    reported(&mut studio, &[("goals/local:g", "error", "runtime", "a utility term input is one of need, preference or belief")]);
    drive(&mut studio, vec![view(ACTORS), pick("goal", "local:g"), see("a utility term input is one of need, preference or belief")]);
    let _ = std::fs::remove_dir_all(&dir);
    // A window written by hand with a negative tick and a word: each field is reported, and neither reaches the host.
    let (dir, mut studio) = studio_with("invalid-window", &format!("{{{BASE}, {actors}}}"));
    let mut doc = studio.project.doc.clone();
    if let Value::Map(m) = &mut doc {
        if let Some(Value::List(goals)) = m.get_mut("goals") {
            if let Value::Map(g) = &mut goals[0] {
                g.insert("earliest_tick".into(), Value::Int(-1));
                g.insert("deadline_tick".into(), "soon".into());
            }
        }
    }
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    reported(&mut studio, &[("goals/local:g/earliest_tick", "error", "editor", "a tick is a whole number, 0 or more"), ("goals/local:g/deadline_tick", "error", "editor", "a tick is a whole number, 0 or more")]);
    assert_eq!(scribe::actors::bindings(&studio.project.doc).get("goals"), None);
    drive(&mut studio, vec![view(ACTORS), pick("goal", "local:g"), see("a tick is a whole number, 0 or more")]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `def` with `key` set to `value` (a top-level key).
fn with_key(def: &Value, key: &str, value: Value) -> Value {
    let mut m = def.as_map().cloned().unwrap();
    m.insert(key.into(), value);
    Value::Map(m.into())
}

fn find<'a>(doc: &'a Value, section: &str, id: &str) -> &'a Value {
    list(doc, section).iter().find(|d| text(d, "id") == id).unwrap_or_else(|| panic!("{section}/{id}"))
}

/// SC-01.T3, second sentence: save and reload preserve unedited fields and references. Every definition this batch
/// authors carries fields its form does not show (a note, keys of the author's own); one field is edited in the page
/// in each of ten forms, an activity and an actor are renamed. The saved project.json holds every field nobody
/// edited as it was and the edited ones as the page set them; every reference to the renamed activity (the routine's)
/// and actor (the routine's, the decision profile's, the override's) follows the new name; reloading the project from
/// disk gives the same document and the same actor package, which ANIMUS loads with the edits and the new names.
#[test]
fn save_and_reload_keep_unedited_fields_and_references() {
    let (dir, mut studio) = studio_with(
        "reload",
        &format!(
            r#"{{"modules": {{"world": true, "narrative": false, "actors": true}},
          "predicates": [{{"id": "done", "type": "bool"}}, {{"id": "seen", "type": "bool"}}],
          "capabilities": [{{"id": "patrolling"}}],
          "archetypes": [{{"id": "local:soldier", "capabilities": ["patrolling"], "goals": ["local:g"], "actions": ["local:act"], "preferences": {{"vigilance": 200}}, "note": "kept", "x_colour": "red"}}],
          "actors": [
            {{"id": "agent:a", "archetype": "local:soldier", "location": "post", "groups": ["watch"], "needs": {{}}, "preferences": {{"vigilance": 300}}, "note": "first", "x_rank": 2}},
            {{"id": "agent:b", "archetype": "local:soldier", "profile": "local:soldier", "x_rank": 1}}
          ],
          "goals": [{{"id": "local:g", "wants": {{"self.done": true}}, "only_if": {{"self.seen": true}}, "weights": [{{"preference": "vigilance", "weight": 1000, "x_why": "duty"}}], "earliest_tick": 2, "deadline_tick": 40, "note": "the goal"}}],
          "actions": [{{"id": "local:act", "produces": {{"self.done": true}}, "retry_after": 3, "x_sound": "clank"}}],
          "perception": [{{"id": "perception:look", "label": "Looking", "note": "eyes", "event_type": "*", "subject": {{"event_subject": true}}, "predicate": {{"value": "seen"}}, "value": {{"value": true}}, "confidence": 700, "x_range": 10}}],
          "inference_rules": [{{"id": "inference:so", "label": "So", "premises": [{{"subject": "self", "predicate": "seen", "value": true, "x_p": 1}}], "output": {{"subject": "self", "predicate": "done", "value": true}}, "confidence_factor": 800, "x_q": "q"}}],
          "activities": [{{"id": "activity:patrol", "label": "Patrol", "subject_archetypes": ["local:soldier"], "required_capabilities": ["patrolling"], "goals": ["local:g"], "progress_units": 2, "note": "a walk"}}],
          "routines": [{{"id": "routine:rounds", "actor": "agent:a", "activity": "activity:patrol", "interval_ticks": 4, "note": "nightly", "x_bell": true}}],
          "decision_profiles": [{{"id": "decision:a", "label": "A's", "agent": "agent:a", "plan": {{"provider": "reference", "budget": 900, "x_hint": "deep"}}, "note": "slow thinker"}}],
          "actor_settings": {{"goal_hysteresis": 20, "x_tuned": "by hand"}}
        }}"#
        ),
    );
    let before = studio.project.doc.clone();
    drive(
        &mut studio,
        vec![
            view(ACTORS),
            pick("perception_rule", "perception:look"),
            set("fm.confidence", "650"),
            pick("inference_rule", "inference:so"),
            set("fm.confidence_factor", "900"),
            pick("routine", "routine:rounds"),
            set("fm.interval_ticks", "6"),
            pick("decision_profile", "decision:a"),
            set("fm.plan.budget", "300"),
            pick("goal", "local:g"),
            set("g.interruptible", ""),
            pick("action", "local:act"),
            set("a.reservations", "bench"),
            pick("archetype", "local:soldier"),
            set("ar.preferences.vigilance", "500"),
            pick("actor", "agent:b"),
            set("ac.groups", "watch, night"),
            pick("actor_settings", "actor_settings"),
            set("ks.max_planning_expansions", "500"),
            // The renames, last: the activity, and the actor (its routine, its decision profile follow).
            pick("activity", "activity:patrol"),
            set("id", "activity:rounds"),
            pick("actor", "agent:a"),
            set("ac.id", "agent:alpha"),
        ],
    );
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(saved, studio.project.doc, "what the studio holds is what is on disk");
    // Each edited definition: as before, but for what the page changed.
    let mut rule = find(&before, "perception", "perception:look").clone();
    rule = with_key(&rule, "confidence", 650.into());
    assert_eq!(find(&saved, "perception", "perception:look"), &rule);
    assert_eq!(find(&saved, "inference_rules", "inference:so"), &with_key(find(&before, "inference_rules", "inference:so"), "confidence_factor", 900.into()));
    let routine = with_key(&with_key(&with_key(find(&before, "routines", "routine:rounds"), "interval_ticks", 6.into()), "activity", "activity:rounds".into()), "actor", "agent:alpha".into());
    assert_eq!(find(&saved, "routines", "routine:rounds"), &routine, "the routine follows both renames and keeps its note and its own key");
    let profile = find(&before, "decision_profiles", "decision:a");
    let profile = with_key(&with_key(profile, "plan", v(r#"{"provider": "reference", "budget": 300, "x_hint": "deep"}"#)), "agent", "agent:alpha".into());
    assert_eq!(find(&saved, "decision_profiles", "decision:a"), &profile);
    assert_eq!(find(&saved, "goals", "local:g"), &with_key(find(&before, "goals", "local:g"), "interruptible", false.into()), "the weight's own key is kept");
    assert_eq!(find(&saved, "actions", "local:act"), &with_key(find(&before, "actions", "local:act"), "reservations", v(r#"["bench"]"#)));
    assert_eq!(find(&saved, "archetypes", "local:soldier"), &with_key(find(&before, "archetypes", "local:soldier"), "preferences", v(r#"{"vigilance": 500}"#)));
    assert_eq!(find(&saved, "actors", "agent:b"), &with_key(find(&before, "actors", "agent:b"), "groups", v(r#"["watch", "night"]"#)));
    assert_eq!(find(&saved, "actors", "agent:alpha"), &with_key(find(&before, "actors", "agent:a"), "id", "agent:alpha".into()), "renamed, all else kept");
    assert_eq!(find(&saved, "activities", "activity:rounds"), &with_key(find(&before, "activities", "activity:patrol"), "id", "activity:rounds".into()));
    assert_eq!(saved.get("actor_settings"), Some(&v(r#"{"goal_hysteresis": 20, "max_planning_expansions": 500, "x_tuned": "by hand"}"#)));
    // Nothing else changed.
    for section in ["needs", "predicates", "capabilities", "collectives", "belief_decay", "fidelity", "promotions"] {
        assert_eq!(saved.get(section), before.get(section), "{section}");
    }

    // Reloaded from disk, the project gives the same actor package; ANIMUS loads it with the edits and the new names.
    let (pkg, bindings) = validate_and_export(&mut studio);
    let mut reloaded = StudioState::new(Project::load(&dir).unwrap());
    assert_eq!(reloaded.project.doc, saved);
    let (again, bindings_again) = validate_and_export(&mut reloaded);
    assert_eq!(again.package_hash(), pkg.package_hash());
    assert_eq!(bindings_again, bindings);
    assert_eq!(bindings.get("goals"), Some(&v(r#"{"local:g": {"earliest_tick": 2, "deadline_tick": 40}}"#)), "the goal's unedited window, for the host");
    assert_eq!(pkg.routines[0].to_value(), v(r#"{"id": "routine:rounds", "actor": "agent:alpha", "activity": "activity:rounds", "interval_ticks": 6}"#));
    assert_eq!(pkg.decision_profiles[0].plan.as_ref().map(|s| s.budget), Some(300));
    assert_eq!(pkg.decision_profiles[0].agent.as_deref(), Some("agent:alpha"));
    assert_eq!(pkg.profile_overrides.get("agent:b").map(String::as_str), Some("local:soldier"));
    assert_eq!((pkg.goal_hysteresis, pkg.max_planning_expansions), (20, 500));
    assert_eq!(pkg.perception_rules.iter().find(|r| r.id == "perception:look").map(|r| r.confidence), Some(650));
    let k = pkg.instantiate().unwrap();
    assert_eq!(k.routines.keys().cloned().collect::<Vec<_>>(), vec!["routine:rounds:agent:alpha"]);
    assert_eq!(k.agents["agent:alpha"].location.as_deref(), Some("post"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------- collectives, fidelity, decay

/// Selects the "Perception and detail" item of the actors view's library (it has no identifier).
fn pick_life_settings() -> Value {
    Value::map([("do", "pick".into()), ("sel", Value::map([("kind", "life_settings".into())]))])
}

/// SC-01 (inventory of each supported runtime schema) for the forms the page defines itself in the actors view: a
/// fading-belief rule's form and a collective's form write every key ANIMUS's own writer gives a definition with every
/// field set (`BeliefDecayRule::to_value`, `CollectiveDef::to_value`), and nothing ANIMUS does not read, with a score
/// term's parts and the target's parts. The forms are read from the page as it runs (`LIFE`), not from a copy.
#[test]
fn the_page_forms_for_fading_beliefs_and_collectives_write_every_field_animus_reads() {
    let dir = temp_dir("life-forms");
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let (_, page) = drive_page(&mut studio, vec![view(ACTORS)]);
    let life = page.get("life").expect("the harness reports the page's own forms");
    let form_keys = |kind: &str| -> BTreeSet<String> {
        let form = life.get(kind).unwrap_or_else(|| panic!("the page has a form for {kind}"));
        assert_eq!(text(form, "view"), "actors", "{kind} is made in the actors view");
        let mut keys = field_keys(list(form, "fields"));
        keys.insert("id".into());
        keys
    };
    let sub_keys = |kind: &str, prefix: &str| -> BTreeSet<String> {
        list(life.get(kind).unwrap(), "fields").iter().filter_map(|f| text(f, "key").strip_prefix(prefix).map(str::to_string)).collect()
    };
    let cols = |kind: &str, key: &str| -> BTreeSet<String> {
        let f = list(life.get(kind).unwrap(), "fields").iter().find(|f| text(f, "key") == key).unwrap_or_else(|| panic!("{kind}.{key}"));
        list(f, "cols").iter().filter_map(Value::as_str).map(str::to_string).collect()
    };

    // Fading beliefs (spec 8: confidence decay), every optional field set.
    let decay = animus::BeliefDecayRule::from_value(&v(r#"{"id": "d", "predicate": "rumour", "archetype": "x", "per_tick": 5, "interval_ticks": 30, "forget_at": 100}"#)).unwrap();
    assert_eq!(form_keys("belief_decay"), keys_of(&decay.to_value()), "fading belief");
    assert_eq!(text(life.get("belief_decay").unwrap(), "section"), "belief_decay");

    // Collectives (A5), every optional field set.
    let collective = animus::CollectiveDef::from_value(&v(r#"{"id": "c", "group": "g", "speaks_for": "a", "targets": {"believed": "t", "equals": true},
        "score": [{"belief": "s", "weight": 2}], "min_score": 1, "per_target": 2, "max_active": 3, "assigns": "o", "capabilities": ["k"],
        "lease_ticks": 4, "interval": 2, "priority_class": 7, "compulsory": true}"#))
    .unwrap();
    let full = collective.to_value();
    assert_eq!(form_keys("collective"), keys_of(&full), "collective");
    assert_eq!(sub_keys("collective", "targets."), keys_of(full.get("targets").unwrap()), "a collective's targets");
    assert_eq!(cols("collective", "score"), keys_of(&list(&full, "score")[0]), "a ranking term");
    assert_eq!(text(life.get("collective").unwrap(), "section"), "collectives");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The open assignments of a kernel's collectives, as (recipient, target, deadline tick).
fn orders(k: &animus::AnimusKernel) -> Vec<(String, String, Option<i64>)> {
    k.assignments_value()
        .as_list()
        .unwrap_or(&[])
        .iter()
        .filter(|a| text(a, "status") == "active")
        .map(|a| (text(a, "recipient").to_string(), text(a, "target").to_string(), a.get("deadline_tick").and_then(Value::as_int)))
        .collect()
}

fn declined(k: &animus::AnimusKernel) -> Vec<String> {
    k.assignments_value().as_list().unwrap_or(&[]).iter().filter(|a| text(a, "status") == "declined").map(|a| text(a, "recipient").to_string()).collect()
}

fn tell_at(k: &mut animus::AnimusKernel, actor: &str, subject: &str, predicate: &str, value: Value) {
    k.push_observation(animus::beliefs::Observation {
        recipient: actor.into(),
        subject: subject.into(),
        predicate: predicate.into(),
        value,
        tick: 0,
        source: "test".into(),
        confidence: 1000,
        expiry_tick: None,
        evidence: Value::Null,
    })
    .unwrap();
}

/// SC-01.T1 and T2 for collectives (A5; ANIMUS 14.2), fidelity profiles (ANIMUS 12.1; A10) and fading beliefs
/// (ANIMUS 8: confidence decay). Each is added through the page in the actors view and filled through its controls:
/// a collective with every field (its group, the actor it speaks for, its targets and their value, a ranking term, the
/// lowest rank, members per target, the most orders at once, what a member is told, the capability a member needs,
/// the lease, the interval, the priority class and whether it is compulsory); the detail settings (the default
/// profile, the residence, the hysteresis, two profiles' settings and a rule with its demand, significance and
/// archetypes); and a fading rule with its kind, archetype, rate and threshold. The project is saved and exported, and
/// ANIMUS alone loads the actor package and runs it:
/// - a captain's company orders its members to the places the captain believes in trouble, best ranked first; a
///   wounded member, busy with a goal of a higher class, declines, and is ordered when the class is raised above its
///   goal's or the order is made compulsory (edited in the page); the lease, the lowest rank and the leader each
///   change what ANIMUS does when edited;
/// - a scout watched closely moves to the embodied profile, carried out by the host's executor, one at a time as the
///   profile's room allows; a soldier watched as closely does not, its archetype not being the rule's; more room,
///   set in the page, takes both scouts;
/// - a rumour the captain holds fades each tick and is forgotten at the threshold; a soldier's does not fade, the rule
///   being the captain archetype's; edited for every archetype with a higher threshold, both fade and go sooner.
#[test]
fn collectives_fidelity_and_belief_decay_are_made_in_the_page_and_run_on_animus_alone() {
    let (dir, mut studio) = studio_with_names("life", &["trouble", "size", "ordered_to", "wounded", "mended", "marched", "rumour"], &["local:drill"], &[], &[]);
    // The company: a captain, and three soldiers in the group "company" who obey orders and mend wounds first.
    let mut steps = vec![view(ACTORS)];
    let plain_goal = |id: &str| vec![add("Goals"), set("id", id), set("g.need", "")];
    steps.extend(plain_goal("local:obey"));
    steps.extend([click("g.wants.add"), set("g.wants.0.k", "self.marched"), set("g.priority_class", "5")]);
    steps.extend(plain_goal("local:mend"));
    steps.extend([click("g.wants.add"), set("g.wants.0.k", "self.mended"), set("g.priority_class", "9"), click("g.only_if.add"), set("g.only_if.0.k", "self.wounded")]);
    steps.extend([
        add("Actions"),
        set("id", "local:march"),
        click("a.tg.add"),
        set("a.tg.0.name", "target"),
        set("a.tg.0.believed", "ordered_to"),
        set("a.tg.0.equals", "true"),
        click("a.req.add"),
        set("a.req.0.k", "{target}.ordered_to"),
        click("a.pro.add"),
        set("a.pro.0.k", "self.marched"),
    ]);
    steps.extend(archetype_steps("local:captain", "", &["agent:captain"]));
    steps.extend(archetype_steps("local:soldier", "local:drill", &["agent:s1", "agent:s2", "agent:s3"]));
    steps.extend([pick("archetype", "local:soldier"), set("ar.goals.local:obey", "on"), set("ar.goals.local:mend", "on"), set("ar.actions.local:march", "on")]);
    for s in ["agent:s1", "agent:s2", "agent:s3"] {
        steps.extend([pick("actor", s), set("ac.groups", "company")]);
    }
    steps.extend(archetype_steps("local:scout", "", &["scout:1", "scout:2"]));
    steps.extend([
        add("Collectives"),
        set("id", "collective:company"),
        set("lf.label", "The company"),
        set("lf.group", "company"),
        set("lf.speaks_for", "agent:captain"),
        set("lf.targets.believed", "trouble"),
        set("lf.targets.equals", "true"),
        click("lf.score.add"),
        set("lf.score.0.belief", "size"),
        set("lf.score.0.weight", "10"),
        set("lf.min_score", "0"),
        set("lf.per_target", "1"),
        set("lf.max_active", "2"),
        set("lf.assigns", "ordered_to"),
        set("lf.capabilities", "local:drill"),
        set("lf.lease_ticks", "6"),
        set("lf.interval", "1"),
        set("lf.priority_class", "5"),
        set("lf.compulsory", ""),
    ]);
    steps.extend([
        pick_life_settings(),
        set("ls.def", "individual"),
        set("ls.res", "1"),
        set("ls.hys", "100"),
        set("ls.p.embodied", "on"),
        set("ls.p.embodied.int", "1"),
        set("ls.p.embodied.max", "1"),
        set("ls.p.embodied.obs", "all"),
        set("ls.p.embodied.ex", "executor:host"),
        set("ls.p.event_based", "on"),
        set("ls.p.event_based.int", "4"),
        set("ls.p.event_based.obs", "addressed"),
        click("ls.rules.add"),
        set("ls.rules.0.id", "detail:watched"),
        set("ls.rules.0.label", "Watched closely"),
        set("ls.rules.0.profile", "embodied"),
        set("ls.rules.0.min_demand", "700"),
        set("ls.rules.0.min_significance", "0"),
        set("ls.rules.0.archetypes", "local:scout"),
    ]);
    steps.extend([
        view(ACTORS),
        add("Fading beliefs"),
        set("id", "decay:rumour"),
        set("lf.label", "Rumours fade"),
        set("lf.predicate", "rumour"),
        set("lf.archetype", "local:captain"),
        set("lf.per_tick", "200"),
        set("lf.forget_at", "300"),
    ]);
    drive(&mut studio, steps);

    // What the page wrote is what ANIMUS reads, field for field: the package holds each definition as authored.
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(pkg.collectives.len(), 1);
    assert_eq!(
        pkg.collectives[0].to_value(),
        v(r#"{"id": "collective:company", "group": "company", "speaks_for": "agent:captain", "targets": {"believed": "trouble", "equals": true},
            "score": [{"belief": "size", "weight": 10}], "min_score": 0, "per_target": 1, "max_active": 2, "assigns": "ordered_to", "capabilities": ["local:drill"],
            "lease_ticks": 6, "interval": 1, "priority_class": 5, "compulsory": false}"#)
    );
    let fidelity = pkg.fidelity.clone().expect("the package carries the detail settings");
    assert_eq!(
        fidelity.to_value(),
        v(r#"{"default": "individual", "hysteresis": 100, "min_residence_ticks": 1,
            "profiles": {"embodied": {"decision_interval": 1, "observes": "all", "executor": "executor:host", "max_agents": 1},
                         "event_based": {"decision_interval": 4, "observes": "addressed", "executor": "executor:default", "max_agents": 0}},
            "rules": [{"id": "detail:watched", "profile": "embodied", "min_demand": 700, "min_significance": 0, "archetypes": ["local:scout"]}]}"#)
    );
    assert_eq!(pkg.belief_decay.iter().map(animus::BeliefDecayRule::to_value).collect::<Vec<_>>(), vec![v(r#"{"id": "decay:rumour", "predicate": "rumour", "archetype": "local:captain", "per_tick": 200, "forget_at": 300}"#)]);
    // Every key the page wrote for the detail settings is one ANIMUS reads, and every key ANIMUS writes was set in
    // the page (a rule's name is the page's own, for the author).
    let saved = Project::load(&dir).unwrap().doc;
    let page_fidelity = saved.get("fidelity").cloned().unwrap();
    let animus_fidelity = fidelity.to_value();
    assert_eq!(keys_of(&page_fidelity), keys_of(&animus_fidelity), "the detail settings");
    for p in ["embodied", "event_based"] {
        let written = keys_of(page_fidelity.get("profiles").and_then(|x| x.get(p)).unwrap());
        assert!(written.is_subset(&keys_of(animus_fidelity.get("profiles").and_then(|x| x.get(p)).unwrap())), "{p}: {written:?}");
    }
    let mut rule_keys = keys_of(&list(&page_fidelity, "rules")[0]);
    assert!(rule_keys.remove("label"));
    assert_eq!(rule_keys, keys_of(&list(&animus_fidelity, "rules")[0]), "a detail rule");

    // ---- the company, on ANIMUS alone: what the captain believes ranks the places in trouble.
    let company = |pkg: &AgentPackage, s1_wounded: bool| {
        let mut k = pkg.instantiate().unwrap();
        for (site, trouble, size) in [("site:a", true, 3), ("site:b", true, 8), ("site:c", false, 9)] {
            tell_at(&mut k, "agent:captain", site, "trouble", trouble.into());
            tell_at(&mut k, "agent:captain", site, "size", size.into());
        }
        if s1_wounded {
            tell_at(&mut k, "agent:s1", "self", "wounded", true.into());
        }
        k.step(1, 100).unwrap();
        k
    };
    let mut k = company(&pkg, true);
    // Two orders at once, the bigger trouble first; site:c is quiet as the captain believes it. agent:s1 is busy with
    // mending (class 9), which outranks the company's orders (class 5), so it declines; the next members take them.
    assert_eq!(orders(&k), vec![("agent:s2".into(), "site:b".into(), Some(7)), ("agent:s3".into(), "site:a".into(), Some(7))], "each order lapses after its lease of 6 ticks");
    assert_eq!(declined(&k), vec!["agent:s1".to_string()]);
    k.step(2, 100).unwrap();
    // An order is an observation: the member believes it from the next tick and acts on it.
    assert_eq!(belief(&k, "agent:s2", "site:b", "ordered_to").map(|b| b.0), Some(Value::Bool(true)), "an order reaches its member as a belief");
    let sent: Vec<(String, String, Option<Value>)> = k.take_dispatched().into_iter().map(|i| (i.agent_id, i.action_type, i.parameters.get("target").cloned())).collect();
    assert!(sent.contains(&("agent:s2".into(), "local:march".into(), Some("site:b".into()))) && sent.contains(&("agent:s3".into(), "local:march".into(), Some("site:a".into()))), "{sent:?}");
    assert!(!sent.iter().any(|(a, ..)| a == "agent:s1"), "{sent:?}");
    // Unwounded, agent:s1 is the first member and takes the first order.
    let k = company(&pkg, false);
    assert_eq!(orders(&k)[0], ("agent:s1".into(), "site:b".into(), Some(7)));

    // Edited in the page: the company's orders are of class 10, above mending, so the wounded member does not decline.
    drive(&mut studio, vec![view(ACTORS), pick("collective", "collective:company"), set("lf.priority_class", "10")]);
    let (pkg, _) = validate_and_export(&mut studio);
    let k = company(&pkg, true);
    assert!(declined(&k).is_empty(), "{:?}", k.assignments_value());
    assert_eq!(orders(&k)[0].0, "agent:s1");

    // Edited again: class 5, but compulsory; a lease of 3 ticks; and nothing ranked below 50 (site:a is 30).
    drive(&mut studio, vec![view(ACTORS), pick("collective", "collective:company"), set("lf.priority_class", "5"), set("lf.compulsory", "on"), set("lf.lease_ticks", "3"), set("lf.min_score", "50")]);
    let (pkg, _) = validate_and_export(&mut studio);
    let k = company(&pkg, true);
    assert_eq!(orders(&k), vec![("agent:s1".into(), "site:b".into(), Some(4))], "a compulsory order is not the member's to decline");
    assert!(declined(&k).is_empty());

    // Speaking for nobody, the collective decides on what is addressed to it alone, and the captain's beliefs are not
    // its own: nobody is ordered anywhere.
    drive(&mut studio, vec![view(ACTORS), pick("collective", "collective:company"), set("lf.speaks_for", "")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(pkg.collectives[0].speaks_for, None);
    assert!(orders(&company(&pkg, true)).is_empty());

    // ---- detail, on ANIMUS alone: the host says how closely each actor is watched.
    let watched = |pkg: &AgentPackage| {
        let mut k = pkg.instantiate().unwrap();
        k.set_observation_demand("scout:1", 800).unwrap();
        k.set_observation_demand("scout:2", 900).unwrap();
        k.set_observation_demand("agent:s3", 1000).unwrap();
        for t in 1..=3 {
            k.step(t, 100).unwrap();
        }
        k
    };
    let profile = |k: &animus::AnimusKernel, a: &str| k.agents[a].fidelity.as_str().to_string();
    let mut k = watched(&pkg);
    assert_eq!((profile(&k, "scout:2"), profile(&k, "scout:1")), ("embodied".into(), "individual".into()), "one place at embodied: the more watched scout takes it");
    assert_eq!(profile(&k, "agent:s3"), "individual", "the rule is the scouts'; a soldier watched as closely stays");
    assert_eq!(k.fidelity.leases.current("scout:2").map(|l| l.holder.clone()), Some("executor:host".to_string()), "carried out by the profile's executor");
    assert!(k.event_log.iter().any(|e| e.event_type == "fidelity.changed" && e.entity == "scout:2" && e.reason_code == "detail:watched"));
    // Within the hysteresis it stays; well below, it leaves. (The other scout, no longer watched, does not compete.)
    k.set_observation_demand("scout:1", 100).unwrap();
    k.set_observation_demand("scout:2", 650).unwrap();
    k.step(4, 100).unwrap();
    assert_eq!(profile(&k, "scout:2"), "embodied", "650 is within 100 below 700");
    k.set_observation_demand("scout:2", 100).unwrap();
    k.step(6, 100).unwrap();
    assert_eq!(profile(&k, "scout:2"), "individual");
    // More room at embodied, set in the page: both scouts.
    drive(&mut studio, vec![view(ACTORS), pick_life_settings(), set("ls.p.embodied.max", "2")]);
    let (pkg, _) = validate_and_export(&mut studio);
    let k = watched(&pkg);
    assert_eq!((profile(&k, "scout:1"), profile(&k, "scout:2")), ("embodied".into(), "embodied".into()));

    // ---- fading, on ANIMUS alone: a rumour told at full confidence.
    let rumour = |pkg: &AgentPackage, ticks: i64| {
        let mut k = pkg.instantiate().unwrap();
        tell_at(&mut k, "agent:captain", "site:z", "rumour", true.into());
        tell_at(&mut k, "agent:s1", "site:z", "rumour", true.into());
        let mut seen = Vec::new();
        for t in 1..=ticks {
            k.step(t, 100).unwrap();
            seen.push((belief(&k, "agent:captain", "site:z", "rumour").map(|b| b.1), belief(&k, "agent:s1", "site:z", "rumour").map(|b| b.1)));
        }
        seen
    };
    assert_eq!(rumour(&pkg, 4), vec![(Some(800), Some(1000)), (Some(600), Some(1000)), (Some(400), Some(1000)), (None, Some(1000))], "200 a tick, forgotten at or below 300; the soldier's does not fade");
    // Edited in the page: every archetype, forgotten at or below 500.
    drive(&mut studio, vec![view(ACTORS), pick("belief_decay", "decay:rumour"), set("lf.archetype", ""), set("lf.forget_at", "500")]);
    let (pkg, _) = validate_and_export(&mut studio);
    assert_eq!(rumour(&pkg, 3), vec![(Some(800), Some(800)), (Some(600), Some(600)), (None, None)]);

    // Saved, the project keeps each definition with its name.
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(text(&list(&saved, "collectives")[0], "label"), "The company");
    assert_eq!(text(&list(&saved, "belief_decay")[0], "label"), "Rumours fade");
    assert_eq!(text(&list(saved.get("fidelity").unwrap(), "rules")[0], "label"), "Watched closely");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------- an actors-only project

/// SC-01.T1 for a project that does not use the world module (guidance AA-010: "Each editor shall support local
/// definitions for the symbols and schemas needed by its standalone workflow"; AA-016: "Users shall be able to begin
/// in any editor"). With the world and narrative modules turned off in the page, an actor package that believes,
/// perceives and requires shared names cannot be exported: they are unresolved. The actors view then has the forms
/// for them (predicates, capabilities, event types and observer policies, the same sections and forms the world view
/// uses, so one name has one definition): each is added and one is edited there, the export is a symbol file and an
/// actor package with no world package, NEXUS alone loads the symbol file and finds each name owned by the project,
/// and ANIMUS alone loads the package and runs it.
#[test]
fn an_actors_only_project_defines_its_shared_names_in_the_actors_view_and_exports_a_symbol_file_nexus_loads_alone() {
    let dir = temp_dir("actors-only");
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let mut steps = vec![package(), set("pk.mod.world", ""), set("pk.mod.narrative", "")];
    steps.extend(archetype_steps("local:cook", "local:cooking", &["cook:1"]));
    steps.extend([pick("actor", "cook:1"), set("ac.sees", "local:kitchen")]);
    steps.extend([add("Goals"), set("id", "local:eat"), set("g.need", ""), click("g.wants.add"), set("g.wants.0.k", "self.fed")]);
    steps.extend([add("Actions"), set("id", "local:cook_meal"), click("a.pro.add"), set("a.pro.0.k", "self.fed"), set("a.caps", "local:cooking")]);
    drive(&mut studio, steps);
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert_eq!(state.get("doc").and_then(|d| d.get("modules")), Some(&v(r#"{"world": false, "narrative": false, "actors": true}"#)));
    let (status, reply) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 400, "names nobody defines are not exported: {reply:?}");
    assert!(json::encode(&reply).contains("unresolved"), "{reply:?}");

    // The shared names, in the actors view: the world view has no tab in this project.
    let steps = vec![
        view(ACTORS),
        add("Predicates"),
        set("id", "fed"),
        set("fm.type", "bool"),
        add("Predicates"),
        set("id", "insulted"),
        add("Capabilities"),
        set("id", "local:cooking"),
        add("Event types"),
        set("id", "local:insult"),
        add("Observer policies"),
        set("id", "local:kitchen"),
        add("Sensor rules"),
        set("id", "perception:insult"),
        set("fm.event_type", "local:insult"),
        set("fm.predicate.v", "insulted"),
        set("fm.value.v", "true"),
    ];
    let (state, _) = drive_page(&mut studio, steps);
    assert!(!json::encode(state.get("doc").unwrap()).contains("\"world\":true"), "the world module stays off");
    // An edit made there: the predicate's label.
    drive(&mut studio, vec![view(ACTORS), pick("predicate", "fed"), set("fm.label", "Has eaten")]);

    let (_, state) = studio.handle("GET", "/api/state", "");
    let errors: Vec<_> = diagnostics(&state).into_iter().filter(|(s, _, _)| s == "error").collect();
    assert!(errors.is_empty(), "{errors:?}");
    let (status, reply) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 200, "{reply:?}");
    let files: Vec<String> = list(&reply, "files").iter().filter_map(Value::as_str).map(str::to_string).collect();
    assert!(!files.iter().any(|f| f.ends_with(".edictpack.json") || f.ends_with(".cngpack.json")), "no world or narrative package: {files:?}");
    let read = |end: &str| json::parse(&std::fs::read_to_string(files.iter().find(|f| f.ends_with(end)).unwrap_or_else(|| panic!("{end}: {files:?}"))).unwrap()).unwrap();

    // NEXUS alone: the symbol file loads, and each name is the project's.
    let mut vocabulary = nexus::Vocabulary::new();
    vocabulary.add_file(&read(".symbols.json")).expect("NEXUS loads the symbol file alone");
    for (kind, id) in [
        (nexus::SymbolKind::Predicate, "fed"),
        (nexus::SymbolKind::Predicate, "insulted"),
        (nexus::SymbolKind::Capability, "local:cooking"),
        (nexus::SymbolKind::Event, "local:insult"),
        (nexus::SymbolKind::ObserverPolicy, "local:kitchen"),
    ] {
        let symbol = vocabulary.get(kind, id).unwrap_or_else(|| panic!("{} {id} is in the symbol file", kind.as_str()));
        assert_eq!(symbol.owner, "local:project", "{id}");
    }
    assert_eq!(vocabulary.get(nexus::SymbolKind::Predicate, "fed").unwrap().label.as_deref(), Some("Has eaten"), "the edit made in the actors view");

    // ANIMUS alone: the package loads and the cook, able to cook, plans its meal; an insult is perceived.
    let pkg = AgentPackage::from_value(&read(".animuspack.json")).expect("ANIMUS loads the package");
    let mut k = pkg.instantiate().unwrap();
    let world = TestWorld::default();
    k.register_provider(Box::new(world.clone())).unwrap();
    world.publish(1, "local:insult", "cook:1", Value::Null);
    k.step(1, 100).unwrap();
    let sent: Vec<String> = k.take_dispatched().into_iter().filter(|i| i.agent_id == "cook:1").map(|i| i.action_type).collect();
    assert_eq!(sent, vec!["local:cook_meal".to_string()]);
    k.step(2, 100).unwrap();
    assert_eq!(belief(&k, "cook:1", "cook:1", "insulted").map(|b| b.0), Some(Value::Bool(true)));
    let _ = std::fs::remove_dir_all(&dir);
}

// ----------------------------------------------------------------------------- SC-01.T1 & SC-01.T3 fidelity without rules/profiles

/// SC-01.T1 ("Each approved capability has a tracked authoring fixture that creates, edits, validates, saves and
/// exports its definition") and SC-01.T2 ("The corresponding engine loads the exported package without SCRIBE. The
/// fixture demonstrates the expected runtime behavior") for fidelity settings authored with no rules and no per-profile
/// overrides (ANIMUS 12.1). Setting `default`, `min_residence_ticks`, and `hysteresis` in the studio's Perception and
/// detail form without adding any rule or ticking any profile checkbox must validate, save, export into
/// `.animuspack.json`, and take effect on ANIMUS alone.
#[test]
fn fidelity_default_or_invalid_without_rules_or_profiles_t1_authors_exports_and_runs_on_animus() {
    let (dir, mut studio) = studio_with_names("fidelity-defaults-only", &[], &[], &[], &[]);
    let mut steps = archetype_steps("local:scout", "", &["scout:1"]);
    steps.extend([
        pick_life_settings(),
        set("ls.def", "event_based"),
        set("ls.res", "5"),
        set("ls.hys", "150"),
    ]);
    drive(&mut studio, steps);

    // Saved on disk, and validated/exported through both studio and CLI without losing fidelity.
    let saved = Project::load(&dir).unwrap().doc;
    let saved_fid = saved.get("fidelity").expect("project.json holds authored fidelity");
    assert_eq!(text(saved_fid, "default"), "event_based");
    assert_eq!(saved_fid.get("min_residence_ticks"), Some(&Value::Int(5)));
    assert_eq!(saved_fid.get("hysteresis"), Some(&Value::Int(150)));
    assert!(list(saved_fid, "rules").is_empty());

    let (pkg, _) = validate_and_export(&mut studio);
    let fidelity = pkg.fidelity.clone().expect("exported .animuspack.json must carry authored fidelity even with empty rules and profiles");
    assert_eq!(fidelity.default_profile, animus::FidelityProfile::EventBased);
    assert_eq!(fidelity.min_residence_ticks, 5);
    assert_eq!(fidelity.hysteresis, 150);
    assert!(fidelity.profiles.is_empty());
    assert!(fidelity.rules.is_empty());

    // CLI validate and export agree with the studio.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["validate", dir.to_str().unwrap()]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["export", dir.to_str().unwrap()]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let animus_file = std::fs::read_dir(dir.join("dist")).unwrap().map(|e| e.unwrap().path()).find(|p| p.to_string_lossy().ends_with(".animuspack.json")).expect("CLI export wrote .animuspack.json");
    let exported = json::parse(&std::fs::read_to_string(&animus_file).unwrap()).unwrap();
    let cli_pkg = AgentPackage::from_value(&exported).unwrap();
    assert_eq!(cli_pkg.fidelity, Some(fidelity.clone()));

    // ANIMUS alone: min_residence_ticks == 5 holds the actor at its starting profile for ticks 1..=4, then moves it
    // to the authored default profile `event_based` at tick 5.
    let mut k = pkg.instantiate().unwrap();
    for tick in 1..=4 {
        k.step(tick, 100).unwrap();
        assert_eq!(k.agents["scout:1"].fidelity, animus::FidelityProfile::Individual, "min_residence_ticks=5 holds scout:1 at tick {tick}");
    }
    k.step(5, 100).unwrap();
    assert_eq!(k.agents["scout:1"].fidelity, animus::FidelityProfile::EventBased, "actor adopts authored default fidelity profile once min_residence_ticks elapses");
    assert_eq!(k.fidelity.min_residence_ticks, 5, "kernel applies authored min_residence_ticks");
    assert_eq!(k.fidelity_policy.as_ref().unwrap().hysteresis, 150, "kernel holds authored hysteresis");

    // Edit in the page: change default and residence ticks, re-export, verify ANIMUS reflects the edit.
    drive(&mut studio, vec![view(ACTORS), pick_life_settings(), set("ls.def", "aggregate"), set("ls.res", "2")]);
    let (pkg2, _) = validate_and_export(&mut studio);
    let f2 = pkg2.fidelity.clone().expect("edited fidelity stays in export");
    assert_eq!((f2.default_profile, f2.min_residence_ticks, f2.hysteresis), (animus::FidelityProfile::Aggregate, 2, 150));
    let mut k2 = pkg2.instantiate().unwrap();
    k2.step(1, 100).unwrap();
    assert_eq!(k2.agents["scout:1"].fidelity, animus::FidelityProfile::Individual, "min_residence_ticks=2 holds scout:1 at tick 1");
    k2.step(2, 100).unwrap();
    assert_eq!(k2.agents["scout:1"].fidelity, animus::FidelityProfile::Aggregate, "actor moves to edited default at tick 2");
    assert_eq!(k2.fidelity.min_residence_ticks, 2);

    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T3 ("Invalid definitions produce actionable diagnostics. Save and reload preserve unedited fields and
/// references") for invalid `fidelity` definitions authored with empty `rules` and `profiles` (ANIMUS 12.1; SCRIBE
/// UX-009: "Show validation errors at the relevant definition and field"). ANIMUS's own loader/validator must judge
/// any non-empty `fidelity` map, placing the runtime error at `fidelity` and refusing export in studio and CLI.
#[test]
fn fidelity_default_or_invalid_without_rules_or_profiles_t3_reports_at_fidelity_and_refuses_export() {
    let cases = [
        (
            "unknown-default",
            r#"{"default": "not_a_profile", "profiles": {}, "rules": []}"#,
            "not_a_profile",
        ),
        (
            "negative-residence",
            r#"{"default": "individual", "min_residence_ticks": -5, "profiles": {}, "rules": []}"#,
            "min_residence_ticks",
        ),
        (
            "out-of-range-hysteresis",
            r#"{"default": "individual", "hysteresis": 1500, "profiles": {}, "rules": []}"#,
            "hysteresis",
        ),
        (
            "unknown-default-and-negative-residence",
            r#"{"default": "not_a_profile", "min_residence_ticks": -5, "profiles": {}, "rules": []}"#,
            "not_a_profile",
        ),
    ];

    for (tag, raw_fidelity, expected_substr) in cases {
        let (dir, mut studio) = studio_with_names(&format!("fidelity-invalid-{tag}"), &[], &[], &[], &[]);
        let mut doc = studio.project.doc.clone();
        if let Value::Map(m) = &mut doc {
            m.insert("fidelity".into(), v(raw_fidelity));
        }
        let (status, state) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
        assert_eq!(status, 200, "{tag}: {state:?}");
        let (_, state) = studio.handle("GET", "/api/state", "");
        let found: Vec<_> = list(&state, "diagnostics")
            .iter()
            .filter(|d| text(d, "severity") == "error" && text(d, "source") == "runtime" && text(d, "path") == "fidelity")
            .map(|d| text(d, "message").to_string())
            .collect();
        assert!(
            found.iter().any(|m| m.contains(expected_substr)),
            "{tag}: expected runtime error at `fidelity` mentioning {expected_substr:?}, got {:?}",
            list(&state, "diagnostics")
        );
        let (export_status, reply) = studio.handle("POST", "/api/export", "");
        assert_eq!(export_status, 400, "{tag}: invalid fidelity must be refused on export: {reply:?}");
        assert!(!dir.join("dist").exists(), "{tag}: no dist/ written on refused export");

        // The studio page shows the diagnostic in the Perception and detail form (`diagList("fidelity")`).
        let page_dir = temp_dir(&format!("fidelity-page-{tag}"));
        std::fs::create_dir_all(&page_dir).unwrap();
        let (sp, stp, op) = (page_dir.join("s.json"), page_dir.join("steps.json"), page_dir.join("o.json"));
        std::fs::write(&sp, json::encode(&state)).unwrap();
        std::fs::write(
            &stp,
            json::encode(&Value::List(vec![
                view(ACTORS),
                pick_life_settings(),
                Value::map([("do", "see".into()), ("text", expected_substr.into())]),
            ])),
        )
        .unwrap();
        let root = env!("CARGO_MANIFEST_DIR");
        let node = std::process::Command::new("node")
            .arg(format!("{root}/tests/page/harness.js"))
            .arg(format!("{root}/src/studio_ui.html"))
            .args([&sp, &stp, &op])
            .output()
            .unwrap();
        assert!(node.status.success(), "{tag}: page did not show diagnostic: {}", String::from_utf8_lossy(&node.stderr));
        let _ = std::fs::remove_dir_all(&page_dir);

        // CLI validate exits 1 with the diagnostic at fidelity, and CLI export exits 2 refusing export.
        let val = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["validate", dir.to_str().unwrap()]).output().unwrap();
        let val_out = String::from_utf8_lossy(&val.stdout);
        assert_eq!(val.status.code(), Some(1), "{tag}: scribe validate must fail: {val_out}");
        assert!(val_out.contains("error [runtime] fidelity:") && val_out.contains(expected_substr), "{tag}: {val_out}");
        let exp = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["export", dir.to_str().unwrap()]).output().unwrap();
        assert_eq!(exp.status.code(), Some(2), "{tag}: scribe export must refuse: {}", String::from_utf8_lossy(&exp.stderr));
        assert!(!dir.join("dist").exists(), "{tag}: CLI export must not write dist/");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
