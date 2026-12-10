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
use animus::motivation::{AgentActionDef, GoalDef};
use animus::InferenceRule;
use nexus::{json, Value};
use scribe::studio::StudioState;
use scribe::workspace::{list, text, Project};
use std::collections::BTreeSet;

fn v(t: &str) -> Value {
    json::parse(t).unwrap()
}

fn keys_of(v: &Value) -> BTreeSet<String> {
    v.as_map().map(|m| m.keys().cloned().collect()).unwrap_or_default()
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
        "confidence": 500, "confidence_from": "c", "recipients": {"payload": "w"}, "expires_after": 3, "evidence_fields": ["x"]}"#))
    .unwrap();
    let form = kind_form(&catalog, "perception_rule");
    let mut written = field_keys(list(form, "fields"));
    written.insert("id".into());
    assert_eq!(written, keys_of(&perception_to_value(&rule)), "sensor rule");
    assert_eq!((text(form, "section"), text(form, "view"), text(form, "module")), ("perception", "actors", "actors"));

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
    assert_eq!(field_keys(fields), added.iter().map(|(d, _)| d.to_string()).collect(), "the goal inspector's new fields");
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
    for k in ["profiles", "profile_overrides", "perception_rules", "action_failure_cooldowns", "belief_decay", "fidelity", "collectives", "activities", "routines", "decision_profiles"] {
        sections.insert(k.into()); // written only when present
    }
    let authored_in: &[(&str, &str)] = &[
        ("format", "the format"), ("format_version", "the format"), ("package_hash", "the format"),
        ("package_id", "project"), ("version", "project"), ("seed", "project"),
        ("goal_hysteresis", "actor_settings"), ("failure_cooldown_ticks", "actor_settings"), ("max_planning_expansions", "actor_settings"),
        ("need_rules", "needs"), ("goals", "goals"), ("actions", "actions"), ("agents", "actors"),
        ("inference_rules", "form inference_rule"), ("perception_rules", "form perception_rule"), ("activities", "form activity"), ("routines", "form routine"),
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
    Value::Map(pairs.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect())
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
    state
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
            visibility: nexus::provider::PUBLIC_POLICY.into(),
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
    k.beliefs[actor].beliefs.get(&(subject.to_string(), predicate.to_string())).map(|b| (b.value.clone(), b.confidence, b.expiry_tick))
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
    let evidence = &k.beliefs["agent:a"].beliefs[&("agent:b".to_string(), "insulted_me".to_string())].evidence;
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
