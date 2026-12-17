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
        ("attribute", "attributes", &["type", "of", "unit"][..]),
        ("unit", "units", &[][..]),
        ("predicate", "predicates", &["type", "subject", "unit"][..]),
        ("capability", "capabilities", &[][..]),
        ("result_type", "result_types", &["fields"][..]),
        ("time_type", "time_types", &["unit"][..]),
        ("authority_scope", "authority_scopes", &["operations"][..]),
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

    // EDICT Addendum 01's forms (E3.2, E7.1, E7.2, ED-A015, E6): each holds exactly the keys EDICT's own parser of
    // that form accepts, as EDICT names them when it refuses a key it does not hold; the identifier is the form's
    // own control. A key EDICT adds and the form lacks fails here, and so does a form field EDICT would refuse.
    let probe = |v: &str| json::parse(v).unwrap();
    let procedure = kind_form(&catalog, "procedure");
    let col = |f: &Value, key: &str| -> Value { list(f, "cols").iter().find(|c| text(c, "key") == key).unwrap_or_else(|| panic!("no column {key}")).clone() };
    let steps = list(procedure, "fields").iter().find(|f| text(f, "key") == "steps").expect("the procedure's steps").clone();
    let operations = col(&steps, "operations");
    let cost = col(&operations, "cost");
    let cols = |f: &Value| -> BTreeSet<String> { list(f, "cols").iter().map(|c| text(c, "key").to_string()).collect() };
    let with_id = |mut k: BTreeSet<String>| {
        k.insert("id".into());
        k
    };
    use edict::general::{CollectionDefinition, InvariantDef, ProcedureDefinition, StabilizationRule};
    for (form, refusal, have) in [
        ("collection definition", CollectionDefinition::parse(&probe(r#"{"id": "t:c", "kind": "set", "x_probe": 1}"#)).map(|_| ()), with_id(keys(kind_form(&catalog, "collection")))),
        ("procedure", ProcedureDefinition::parse(&probe(r#"{"id": "t:p", "steps": [], "x_probe": 1}"#)).map(|_| ()), with_id(keys(procedure))),
        ("procedure step", ProcedureDefinition::parse(&probe(r#"{"id": "t:p", "steps": [{"id": "s", "x_probe": 1}]}"#)).map(|_| ()), cols(&steps)),
        (
            "operation class",
            ProcedureDefinition::parse(&probe(r#"{"id": "t:p", "steps": [{"id": "s", "operations": [{"action": "t:a", "x_probe": 1}]}]}"#)).map(|_| ()),
            cols(&operations),
        ),
        (
            "cost",
            ProcedureDefinition::parse(&probe(r#"{"id": "t:p", "steps": [{"id": "s", "operations": [{"action": "t:a", "cost": [{"resource": "t:r", "quantity": 1, "x_probe": 1}]}]}]}"#)).map(|_| ()),
            cols(&cost),
        ),
        ("stabilization rule", StabilizationRule::parse(&probe(r#"{"id": "t:s", "x_probe": 1}"#)).map(|_| ()), with_id(keys(kind_form(&catalog, "stabilization_rule")))),
        ("invariant", InvariantDef::parse(&probe(r#"{"id": "t:i", "x_probe": 1}"#)).map(|_| ()), with_id(keys(kind_form(&catalog, "invariant")))),
    ] {
        let message = refusal.expect_err("EDICT refuses a key it does not hold").message;
        let held = message.rsplit(&format!("(a {form} holds ")).next().filter(|r| r.len() < message.len()).and_then(|r| r.strip_suffix(')')).unwrap_or_else(|| panic!("{form}: {message}"));
        let edict_keys: BTreeSet<String> = held.split(", ").map(str::to_string).collect();
        assert_eq!(have, edict_keys, "the {form} form against the keys EDICT's parser accepts");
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
}

// ------------------------------------------------------------------------------------------------ the page, driven

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-edict-{name}-{}", std::process::id()));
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

/// Runs the studio page's script under Node on the studio's current state, does `steps` on its controls, and posts
/// the document the page ended with to the studio (`POST /api/doc`, as the page does). Returns the studio's state.
fn drive(studio: &mut StudioState, steps: Vec<Value>) -> Value {
    // Tests run at once: each run of the page has a folder of its own.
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

/// `GET /api/state` shows no error, then `POST /api/export`; returns the world package as EDICT alone reads it.
fn validate_and_export(studio: &mut StudioState) -> edict::WorldPackage {
    let (_, state) = studio.handle("GET", "/api/state", "");
    let errors: Vec<_> = diagnostics(&state).into_iter().filter(|(s, _, _)| s == "error").collect();
    assert!(errors.is_empty(), "{errors:?}
{}", json::encode(state.get("doc").and_then(|d| d.get("society")).unwrap_or(&Value::Null)));
    let (status, reply) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 200, "{reply:?} {:?}", diagnostics(&state));
    let path = list(&reply, "files").iter().filter_map(Value::as_str).find(|f| f.ends_with(".edictpack.json")).expect("the world package is written").to_string();
    // From here on only EDICT reads it.
    edict::WorldPackage::from_value(&json::parse(&std::fs::read_to_string(path).unwrap()).unwrap()).expect("EDICT loads the exported package")
}

/// Each tick's events of the given types, as (tick, type, actor), in journal order.
fn acts(w: &edict::World, types: &[&str]) -> Vec<(i64, String, String)> {
    w.events().iter().filter(|e| types.contains(&e.event_type.as_str())).map(|e| (e.tick as i64, e.event_type.clone(), e.actor_id.clone().unwrap_or_default())).collect()
}

/// SC-01.T1 and T2 for world actions (EDICT 14.2, 14.3, 15.2, 15.3): two world actions are added with the page's
/// "+", given an identifier, a command, a required capability, a precondition built with the expression controls,
/// two effects and their decision score terms, together with what they need (the society profile, two individuals
/// with a capability and a goal, a buyer, the capability and the event types as shared symbols); neither sets its
/// event type. The project validates, saves and exports, and EDICT alone loads the package and runs it with no host
/// intent: each actor with an active goal chooses the permitted action of highest score and EDICT's own procedure
/// submits that world action; the first commits its authored effects and its default event type, and the second,
/// whose precondition the first made false, is refused at resolution with nothing committed (BA-CAR-001 SC-01.T2,
/// the proof of its EDICT finding; EDICT 14.3 step 8: "Submit an intent to the coordinator"; 15.3: "Recheck
/// preconditions against the latest committed state before each resolution"). The other action is then taken, and a
/// host intent that names the action is refused as well. An edit of one score term and of the intent order, made in
/// the page, changes what the world does: the other action now scores higher, and the order of the two actors' equal
/// intents rotates.
#[test]
fn world_actions_are_made_and_edited_in_the_page_and_run_on_edict_alone() {
    let dir = temp_dir("world-actions");
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());

    // The shared names and the society the actions need, made in the page.
    let mut steps = vec![package(), set("pk.profile", "persistent_society"), view("Structure")];
    steps.extend([add("Capabilities"), set("id", "trade")]);
    steps.extend([add("Attributes"), set("id", "sold"), set("fm.type", "bool"), set("fm.of", "individual")]);
    steps.extend([add("Event types"), set("id", "local:sell"), add("Event types"), set("id", "local:haggle")]);
    steps.extend([add("Attributes"), set("id", "bought"), set("fm.type", "bool"), set("fm.of", "individual")]);
    for (n, name) in [(1, "Ada"), (2, "Ben")] {
        steps.extend([add("Individuals"), set("fm.params.display_name", name), set("fm.params.capabilities", "trade")]);
        // A setup command: the individual's entity has not sold yet.
        steps.extend([add("Setup commands"), set("fm.command", "core:set_attr"), set("fm.params.entity", &format!("individual:{n}")), set("fm.params.key", "sold"), set("fm.params.value", "false")]);
        steps.extend([add("Goals"), set("fm.params.individual", &format!("individual:{n}")), set("fm.params.name", "earn")]);
    }
    // The one buyer, who has not bought yet (the attribute the precondition reads). Cy trades with nobody.
    steps.extend([add("Individuals"), set("fm.params.display_name", "Cy")]);
    steps.extend([add("Setup commands"), set("fm.command", "core:set_attr"), set("fm.params.entity", "individual:3"), set("fm.params.key", "bought"), set("fm.params.value", "false")]);
    // The two world actions. Neither sets its command's event type: EDICT names the event after the action.
    steps.extend([view("Behaviour"), add("World actions"), set("id", "local:sell"), set("fm.label", "Sell"), set("fm.required_capabilities", "trade")]);
    // Only while the buyer has not bought.
    steps.extend([
        click("fm.precondition.add"),
        set("fm.precondition.a0.k", "attr"),
        set("fm.precondition.a0.key", "bought"),
        set("fm.precondition.a0.e.v", "individual:3"),
        set("fm.precondition.a1.v", "false"),
    ]);
    // Then the actor has sold and the buyer has bought.
    steps.extend([
        click("fm.effects.add"),
        set("fm.effects.0.type", "core:set_attr"),
        set("fm.effects.0.entity.k", "event_field"),
        set("fm.effects.0.entity.f", "actor_id"),
        set("fm.effects.0.key.v", "sold"),
        set("fm.effects.0.value.v", "true"),
        click("fm.effects.add"),
        set("fm.effects.1.type", "core:set_attr"),
        set("fm.effects.1.entity.v", "individual:3"),
        set("fm.effects.1.key.v", "bought"),
        set("fm.effects.1.value.v", "true"),
    ]);
    steps.extend([set("fm.goal_contribution", "5"), set("fm.preference", "1")]);
    steps.extend([add("World actions"), set("id", "local:haggle"), set("fm.label", "Haggle"), set("fm.expected_benefit", "3"), set("fm.time_cost", "1")]);
    // A projection of what an individual the society section makes has done: Ada's sold attribute.
    steps.extend([add("Projections"), set("id", "local:ada_sold"), set("fm.expr.k", "attr"), set("fm.expr.key", "sold"), set("fm.expr.e.v", "individual:1")]);
    drive(&mut studio, steps);

    // What the page wrote is what EDICT reads.
    let pkg = validate_and_export(&mut studio);
    let sell = pkg.content.actions.iter().find(|a| a.id == "local:sell").expect("sell is in the package");
    assert_eq!((sell.command.as_str(), sell.required_capabilities.clone(), sell.goal_contribution, sell.preference, sell.score()), ("core:emit", vec!["trade".to_string()], 5, 1, 6));
    assert_eq!(sell.effects.len(), 2);
    assert!(sell.effects.iter().all(|e| e.op_type == "core:set_attr"));
    assert!(sell.precondition.is_some());
    assert_eq!(sell.parameters.get("event_type"), None, "no event type set by hand");
    let haggle = pkg.content.actions.iter().find(|a| a.id == "local:haggle").unwrap();
    assert_eq!((haggle.expected_benefit, haggle.time_cost, haggle.score()), (3, 1, 2));
    assert_eq!(haggle.parameters.get("event_type"), None);
    assert!(!pkg.content.rotating_intent_order);

    // EDICT alone runs it, with no host intent. Its reference decision procedure decides from tick 1, the tick the
    // initial state is reached at: each actor with an active goal and the capability chooses, from the same state, the
    // permitted action of highest score, sell (6 > 2), and submits that world action (EDICT 14.3 step 8). The
    // decisions resolve in actor order, each checked again against the state as it then is (15.3): Ada's sale holds,
    // commits its two authored effects and its default event type, named after the action; the buyer has then bought,
    // so Ben's sale is refused at resolution, and nothing of it is committed.
    let mut w = pkg.instantiate(false).unwrap();
    assert_eq!(w.tick(), 1);
    let at = |w: &edict::World, t: i64| acts(w, &["local:sell", "local:haggle"]).into_iter().filter(|(k, _, _)| *k == t).map(|(_, ty, a)| (ty, a)).collect::<Vec<_>>();
    let pair = |ty: &str, a: &str| (ty.to_string(), a.to_string());
    assert_eq!(at(&w, 1), [pair("local:sell", "individual:1")], "one sale, under the action's own name");
    let ada = w.command_status("auto:1:individual:1:local:sell").unwrap();
    assert_eq!(ada.status, nexus::Status::Completed, "{ada:?}");
    assert!(ada.event_refs.len() >= 3, "the command's event and both effects' are the decision's: {:?}", ada.event_refs);
    let ben = w.command_status("auto:1:individual:2:local:sell").unwrap();
    assert_eq!((ben.status, ben.code), (nexus::Status::Failed, Some(nexus::ErrorCode::PreconditionFailed)), "{ben:?}");
    assert_eq!(w.state().entities["individual:1"].attrs.get("sold"), Some(&Value::Bool(true)), "the action's own effect committed with it");
    assert_eq!(w.state().entities["individual:3"].attrs.get("bought"), Some(&Value::Bool(true)), "its second effect too");
    assert_eq!(w.state().entities["individual:2"].attrs.get("sold"), Some(&Value::Bool(false)), "nothing of the refused sale");
    assert_eq!(w.projection("local:ada_sold"), Value::Bool(true), "the projection reads the individual's attribute");
    // The buyer gone, sell is not permitted to anyone: from tick 2 both actors haggle, by its default event type.
    w.step().unwrap();
    assert_eq!(at(&w, 2), [pair("local:haggle", "individual:1"), pair("local:haggle", "individual:2")]);
    // A host intent that names the world action for Ben (EDICT 15.2) is refused by the precondition too, and nothing
    // is committed for it.
    let events = w.events().len();
    let mut intent = host_command("host:sell:2", "local:sell", Value::Map(Default::default()));
    intent.actor_ref = Some("individual:2".into());
    w.submit_command(&intent).unwrap();
    w.step().unwrap();
    let refused = w.command_status("host:sell:2").unwrap();
    assert_eq!((refused.status, refused.code), (nexus::Status::Failed, Some(nexus::ErrorCode::PreconditionFailed)), "{refused:?}");
    assert_eq!(at(&w, 3), [pair("local:haggle", "individual:1"), pair("local:haggle", "individual:2")], "only the two decisions: {:?}", &w.events()[events..]);
    assert_eq!(w.state().entities["individual:2"].attrs.get("sold"), Some(&Value::Bool(false)));

    // An edit in the page: haggle is worth more, and equal intents rotate.
    let steps = vec![view("Behaviour"), pick("world_action", "local:haggle"), set("fm.expected_benefit", "10"), package(), set("pk.intent_order", "rotating")];
    drive(&mut studio, steps);
    let pkg = validate_and_export(&mut studio);
    assert_eq!(pkg.content.actions.iter().find(|a| a.id == "local:haggle").unwrap().score(), 9);
    assert!(pkg.content.rotating_intent_order);
    let mut w = pkg.instantiate(false).unwrap();
    for _ in 0..12 {
        w.step().unwrap();
    }
    let ticks = acts(&w, &["local:sell", "local:haggle"]);
    assert!(ticks.iter().all(|(_, ty, _)| ty == "local:haggle"), "the higher score is taken from the first tick: {ticks:?}");
    let firsts: BTreeSet<&str> = (1..=13).map(|t| ticks.iter().find(|(k, _, _)| *k == t).map(|(_, _, a)| a.as_str()).unwrap()).collect();
    assert_eq!(firsts, BTreeSet::from(["individual:1", "individual:2"]), "with a rotating order each actor is first on some tick: {ticks:?}");

    // The saved project holds what the page made.
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(saved.get("intent_order").and_then(Value::as_str), Some("rotating"));
    assert_eq!(list(&saved, "world_actions").len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

fn host_command(id: &str, command: &str, params: Value) -> nexus::Intent {
    nexus::Intent {
        operation_id: id.into(),
        issuer_id: "host:test".into(),
        actor_ref: None,
        action_type: command.into(),
        schema_version: 1,
        effective_tick: None,
        expected_revisions: Default::default(),
        execution_epoch: None,
        parameters: params,
    }
}

/// SC-01.T1 and T2 for projections, end conditions, the intent order and a resource's expiry and conservation
/// (EDICT 17 phase 9 "Evaluate terminal conditions and update projections"; 25; 12.1; 12.2): a projection and a
/// terminal end condition are added with the page's "+" and built with its expression controls, and the stock
/// resource is given an expiry, conservation and its conserved total in the resource inspector. EDICT alone runs
/// the export: the projection holds the derived value each tick, the condition is met and the world ended while
/// the south store is low, and both follow a transfer the host makes; the conservation check holds. An edit of
/// the condition's threshold and of its terminal flag in the page changes what the world reports.
#[test]
fn projections_end_conditions_and_resource_fields_are_made_in_the_page_and_run_on_edict_alone() {
    let dir = temp_dir("projections");
    let mut studio = StudioState::new(Project::create(&dir, "stock").unwrap());
    let mut steps = vec![view("Structure"), pick("resource", "example:widget"), set("res.expiry_ticks", "30"), set("res.conserved", "true"), set("res.conserved_total", "115")];
    // The widgets on the shelves: north's balance plus south's.
    steps.extend([
        view("Behaviour"),
        add("Projections"),
        set("id", "example:shelf_total"),
        set("fm.expr.k", "op"),
        set("fm.expr.op", "add"),
        set("fm.expr.a0.k", "balance"),
        set("fm.expr.a0.a.v", "account:store:north"),
        set("fm.expr.a1.k", "balance"),
        set("fm.expr.a1.a.v", "account:store:south"),
    ]);
    // The world has ended while the south store holds fewer than 5.
    steps.extend([
        add("End conditions"),
        set("id", "example:south_low"),
        set("fm.when.op", "lt"),
        set("fm.when.a0.k", "balance"),
        set("fm.when.a0.a.v", "account:store:south"),
        set("fm.when.a1.v", "5"),
        set("fm.terminal", "true"),
    ]);
    drive(&mut studio, steps);

    let pkg = validate_and_export(&mut studio);
    let widget = &pkg.content.resource_defs["example:widget"];
    assert_eq!((widget.expiry_ticks, widget.conserved, widget.conserved_total), (Some(30), true, Some(115)));
    assert_eq!(pkg.content.projections.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["example:shelf_total"]);
    let cond = pkg.content.conditions.iter().find(|c| c.id == "example:south_low").expect("the condition is packaged");
    assert!(cond.terminal);

    // Phase 9 runs at the end of tick 1, the tick the initial state is reached at.
    let mut w = pkg.instantiate(false).unwrap();
    assert_eq!(w.projection("example:shelf_total"), Value::Int(15), "12 in the north and 3 in the south");
    assert_eq!(w.terminal_conditions(), ["example:south_low"]);
    let met = |w: &edict::World, ty: &str| w.events().iter().filter(|e| e.event_type == ty).map(|e| (e.tick as i64, text(&e.payload, "condition").to_string())).collect::<Vec<_>>();
    assert_eq!(met(&w, "world.condition_met"), [(1, "example:south_low".to_string())]);
    w.step().unwrap();
    assert_eq!(w.terminal_conditions(), ["example:south_low"], "it still holds at tick 2");
    // The host moves stock to the south store: the derived value and the condition follow.
    w.submit_command(&host_command("host:refill", "core:transfer", json::parse(r#"{"from": "account:supplier:acme", "to": "account:store:south", "resource": "example:widget", "quantity": 10}"#).unwrap())).unwrap();
    w.step().unwrap();
    assert_eq!(w.projection("example:shelf_total"), Value::Int(25));
    assert!(w.terminal_conditions().is_empty());
    assert_eq!(met(&w, "world.condition_cleared"), [(3, "example:south_low".to_string())]);
    w.check_invariants().expect("the widget total is still the declared 115");

    // An edit in the page: low means fewer than 2, and it no longer ends the world.
    drive(&mut studio, vec![view("Behaviour"), pick("end_condition", "example:south_low"), set("fm.when.a1.v", "2"), set("fm.terminal", "")]);
    let pkg = validate_and_export(&mut studio);
    let mut w = pkg.instantiate(false).unwrap();
    w.step().unwrap();
    assert!(met(&w, "world.condition_met").is_empty(), "3 is not fewer than 2");
    assert!(!pkg.content.conditions[0].terminal);
    let saved = Project::load(&dir).unwrap().doc;
    assert_eq!(list(&saved, "conditions")[0].get("terminal"), Some(&Value::Bool(false)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T1 and T2 for the society section (EDICT 8 to 15, 19; `edict::INITIAL_COLLECTIONS`): one entry of each of
/// the seventeen record collections the brief lists (places, links between places, individuals, institutions,
/// memberships, offices, appointments, relationship dimensions and values, fact definitions, facts, beliefs,
/// goals, commitments, authority grants, channels, external tasks) and two setup commands (a change to a record
/// after it is created) are added with the page's "+" under their groups and filled through the fields EDICT's
/// own signatures give, with the shared names they use (a predicate, a resource, an authority scope, an attribute)
/// made in the page too. The export is written as records, EDICT alone reaches the state they say, and the world
/// then runs on it: information sent over the channel arrives after the channel's delay, and the external task
/// expires at the tick it was given.
#[test]
fn society_records_and_setup_commands_are_made_in_the_page_and_reached_by_edict_alone() {
    let dir = temp_dir("society");
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let mut steps = vec![package(), set("pk.profile", "persistent_society"), view("Structure")];
    // Shared names the entries use.
    steps.extend([add("Predicates"), set("id", "owes"), set("fm.type", "bool")]);
    steps.extend([add("Resources"), set("id", "local:coin")]);
    steps.extend([add("Authority scopes"), set("id", "market")]);
    steps.extend([add("Attributes"), set("id", "mood"), set("fm.type", "string"), set("fm.of", "individual")]);
    // A relationship dimension is a relationship kind's name: trust, from one individual to another.
    steps.extend([add("Relationships"), set("id", "trust"), set("from", "individual"), set("to", "individual")]);
    // The seventeen collections.
    steps.extend([add("Places"), set("fm.params.name", "Market"), add("Places"), set("fm.params.name", "Yard")]);
    steps.extend([add("Links between places"), set("fm.params.from", "place:1"), set("fm.params.to", "place:2"), set("fm.params.cost", "3"), set("fm.params.bidirectional", "true")]);
    steps.extend([add("Individuals"), set("fm.params.display_name", "Ada"), set("fm.params.place", "place:1")]);
    steps.extend([add("Individuals"), set("fm.params.display_name", "Ben"), set("fm.params.place", "place:2")]);
    steps.extend([add("Institutions"), set("fm.params.name", "Guild")]);
    steps.extend([add("Memberships"), set("fm.params.institution", "institution:1"), set("fm.params.individual", "individual:1"), set("fm.params.weight", "2")]);
    steps.extend([add("Offices"), set("fm.params.institution", "institution:1"), set("fm.params.title", "Warden")]);
    steps.extend([add("Appointments"), set("fm.params.office", "office:1"), set("fm.params.individual", "individual:1")]);
    steps.extend([add("Relationship dimensions"), set("fm.params.name", "trust"), set("fm.params.initial", "10"), set("fm.params.min", "-100"), set("fm.params.max", "100")]);
    steps.extend([add("Relationship values"), set("fm.params.from", "individual:1"), set("fm.params.to", "individual:2"), set("fm.params.dimension", "trust"), set("fm.params.value", "40")]);
    steps.extend([add("Fact definitions"), set("fm.params.predicate", "owes"), set("fm.params.cardinality", "many")]);
    steps.extend([add("Facts"), set("fm.params.subject", "individual:2"), set("fm.params.predicate", "owes"), set("fm.params.value", "true")]);
    steps.extend([add("Beliefs"), set("fm.params.holder", "individual:1"), set("fm.params.fact", "fact:1"), set("fm.params.confidence", "700")]);
    steps.extend([add("Goals"), set("fm.params.individual", "individual:2"), set("fm.params.name", "rest"), set("fm.params.priority", "50")]);
    steps.extend([add("Commitments"), set("fm.params.debtor", "individual:2"), set("fm.params.creditor", "individual:1"), set("fm.params.resource", "local:coin"), set("fm.params.quantity", "4")]);
    steps.extend([
        add("Authority grants"),
        set("fm.params.id", "grant:warden"),
        set("fm.params.subject", "office:1"),
        set("fm.params.action", "core:transfer"),
        set("fm.params.effect", "allow"),
        set("fm.params.scope", "market"),
    ]);
    steps.extend([add("Channels"), set("fm.params.delay", "2"), set("fm.params.reliability", "1000")]);
    steps.extend([add("External tasks"), set("fm.params.kind", "inspect"), set("fm.params.subject", "place:1"), set("fm.params.expires_tick", "3")]);
    // Setup commands: changes to records after they exist.
    steps.extend([add("Setup commands"), set("fm.command", "core:set_attr"), set("fm.params.entity", "individual:2"), set("fm.params.key", "mood"), set("fm.params.value", "calm")]);
    steps.extend([add("Setup commands"), set("fm.command", "core:transition_commitment"), set("fm.params.commitment", "commitment:1"), set("fm.params.to", "accepted")]);
    drive(&mut studio, steps);

    // The export says what exists as records, one collection each, and keeps the changes as setup commands.
    let pkg = validate_and_export(&mut studio);
    let initial = pkg.initial.to_value();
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
        assert_eq!(list(&initial, collection).len(), if collection == "places" || collection == "individuals" { 2 } else { 1 }, "{collection}: {}", json::encode(&initial));
    }
    assert_eq!(pkg.setup.iter().map(|i| i.action_type.as_str()).collect::<Vec<_>>(), ["core:set_attr", "core:transition_commitment"]);

    // EDICT alone reaches the state the records say.
    let mut w = pkg.instantiate(false).unwrap();
    let st = w.state();
    let rec = |c: &str, id: &str| st.rec(c, id).cloned().unwrap_or_else(|| panic!("no {c} {id}: {:?}", st.recs(c).map(|(k, _)| k.clone()).collect::<Vec<_>>()));
    let field = |v: &Value, k: &str| v.get(k).cloned().unwrap_or(Value::Null);
    assert_eq!(field(&rec("places", "place:1"), "name"), Value::from("Market"));
    let link = st.recs("place_links").map(|(_, v)| v.clone()).next().expect("a link");
    assert_eq!((field(&link, "from"), field(&link, "to"), field(&link, "cost")), (Value::from("place:1"), Value::from("place:2"), Value::Int(3)));
    assert_eq!((field(&rec("individuals", "individual:1"), "display_name"), field(&rec("individuals", "individual:1"), "place_id")), (Value::from("Ada"), Value::from("place:1")));
    assert_eq!(field(&rec("institutions", "institution:1"), "name"), Value::from("Guild"));
    assert_eq!(field(&rec("memberships", "membership:institution:1:individual:1"), "weight"), Value::Int(2));
    assert_eq!((field(&rec("offices", "office:1"), "title"), field(&rec("offices", "office:1"), "holder")), (Value::from("Warden"), Value::from("individual:1")), "the appointment");
    assert_eq!(field(&rec("dimensions", "dimension:trust"), "initial"), Value::Int(10));
    let trust = st.recs("relationship_dimensions").map(|(_, v)| v.clone()).next().expect("a relationship value");
    assert_eq!((field(&trust, "from"), field(&trust, "to"), field(&trust, "value")), (Value::from("individual:1"), Value::from("individual:2"), Value::Int(40)));
    let def = st.recs("fact_definitions").map(|(_, v)| v.clone()).next().expect("a fact definition");
    assert_eq!((field(&def, "predicate"), field(&def, "cardinality")), (Value::from("owes"), Value::from("many")));
    assert_eq!((field(&rec("facts", "fact:1"), "subject"), field(&rec("facts", "fact:1"), "value")), (Value::from("individual:2"), Value::Bool(true)));
    assert_eq!(field(&rec("beliefs", "belief:individual:1:fact:1"), "confidence"), Value::Int(700));
    assert_eq!((field(&rec("goals", "goal:individual:2:rest"), "priority"), field(&rec("goals", "goal:individual:2:rest"), "status")), (Value::Int(50), Value::from("active")));
    let owed = rec("commitments", "commitment:1");
    assert_eq!((field(&owed, "quantity"), field(&owed, "status")), (Value::Int(4), Value::from("accepted")), "the setup command moved it on");
    let grant = rec("authority_grants", "grant:warden");
    assert_eq!((field(&grant, "subject"), field(&grant, "action"), field(&grant, "effect"), field(&grant, "scope")), (Value::from("office:1"), Value::from("core:transfer"), Value::from("allow"), Value::from("market")));
    assert_eq!((field(&rec("channels", "channel:1"), "delay"), field(&rec("channels", "channel:1"), "reliability")), (Value::Int(2), Value::Int(1000)));
    assert_eq!(field(&rec("external_tasks", "external_task:1"), "kind"), Value::from("inspect"));
    assert_eq!(st.entities["individual:2"].attrs.get("mood"), Some(&Value::from("calm")), "the setup command ran");

    // The world runs on them: Ada tells Ben what she knows over the channel at tick 2; it reaches him two ticks on.
    let tell = host_command("host:tell", "core:transmit_information", json::parse(r#"{"channel": "channel:1", "sender": "individual:1", "recipient": "individual:2", "fact": "fact:1", "confidence": 600}"#).unwrap());
    w.submit_command(&tell).unwrap();
    let mut believed_at = None;
    let mut expired_at = None;
    for _ in 0..4 {
        w.step().unwrap();
        if believed_at.is_none() && w.state().rec("beliefs", "belief:individual:2:fact:1").is_some() {
            believed_at = Some(w.tick());
        }
        if expired_at.is_none() && w.state().rec("external_tasks", "external_task:1").and_then(|t| t.get("status")) == Some(&Value::from("expired")) {
            expired_at = Some(w.tick());
        }
    }
    assert_eq!(believed_at, Some(4), "sent at tick 2 over a channel with a delay of 2");
    assert_eq!(expired_at, Some(3), "the task expires at its tick");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T1 and T2 for the shared symbol kinds the world view had no form for (NEXUS 15; guidance section 6:
/// attributes of an engine's type, units, predicates, capabilities, result types, time types, authority scopes,
/// observer policies, transitions, host actions): each is added with the page's "+" and filled in its form, with the
/// fields NEXUS's definition of that kind names. The exported symbol file loads with NEXUS alone and holds each
/// definition as the page wrote it; composed with the engines' own names it leaves nothing in a definition
/// unresolved, and EDICT alone resolves its package's uses (a resource's unit, a world action's capability)
/// against it, and reports them when the definition is missing. An edit of a predicate's type in the page changes
/// that symbol's definition and hash and no other.
#[test]
fn shared_symbol_kinds_are_made_in_the_page_and_resolve_for_nexus_and_edict_alone() {
    use nexus::{SymbolKind, Vocabulary};
    let dir = temp_dir("symbols");
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let mut steps = vec![view("Structure")];
    steps.extend([add("Units"), set("id", "crate"), set("fm.label", "Crate")]);
    steps.extend([add("Attributes"), set("id", "load"), set("fm.type", "int"), set("fm.of", "individual"), set("fm.unit", "crate")]);
    steps.extend([add("Predicates"), set("id", "stocked"), set("fm.type", "bool"), set("fm.subject", "individual")]);
    steps.extend([add("Capabilities"), set("id", "haul")]);
    steps.extend([
        add("Result types"),
        set("id", "local:delivery"),
        click("fm.fields.add"),
        set("fm.fields.0.name", "count"),
        set("fm.fields.0.type", "int"),
        set("fm.fields.0.unit", "crate"),
        set("fm.codes", "OK, LATE"),
    ]);
    steps.extend([add("Time types"), set("id", "local:week"), set("fm.ticks", "7")]);
    steps.extend([add("Authority scopes"), set("id", "docks")]);
    steps.extend([add("Observer policies"), set("id", "staff")]);
    steps.extend([add("Transitions"), set("id", "local:open_to_closed"), set("fm.of", "individual"), set("fm.from", "open"), set("fm.to", "closed")]);
    steps.extend([
        add("Host actions"),
        set("id", "local:unload"),
        click("fm.parameters.add"),
        set("fm.parameters.0.name", "crates"),
        set("fm.parameters.0.type", "int"),
        set("fm.parameters.0.unit", "crate"),
        set("fm.actor", "individual"),
        set("fm.result", "local:delivery"),
        set("fm.authority", "docks"),
        set("fm.capabilities", "haul"),
    ]);
    // World content that uses two of them: a resource counted in crates, a world action that needs haul.
    steps.extend([add("Resources"), set("id", "local:grain"), set("unit", "crate")]);
    steps.extend([add("Event types"), set("id", "local:haul")]);
    steps.extend([view("Behaviour"), add("World actions"), set("id", "local:haul"), set("fm.required_capabilities", "haul")]);
    drive(&mut studio, steps);

    let pkg = validate_and_export(&mut studio);
    let file = json::parse(&std::fs::read_to_string(dir.join("dist").join("world.symbols.json")).unwrap()).unwrap();
    // NEXUS alone loads the file, and each definition is what the page wrote.
    let mut v = Vocabulary::new();
    v.add_file(&file).expect("NEXUS loads the symbol file");
    let def = |kind: SymbolKind, id: &str| v.get(kind, id).unwrap_or_else(|| panic!("no {} {id}", kind.as_str())).definition.clone();
    let parse = |t: &str| json::parse(t).unwrap();
    assert_eq!(v.get(SymbolKind::Unit, "crate").unwrap().label.as_deref(), Some("Crate"));
    assert_eq!(def(SymbolKind::Attribute, "load"), parse(r#"{"of": "individual", "type": "int", "unit": "crate"}"#));
    assert_eq!(def(SymbolKind::Predicate, "stocked"), parse(r#"{"subject": "individual", "type": "bool"}"#));
    assert_eq!(def(SymbolKind::Capability, "haul"), parse("{}"));
    assert_eq!(def(SymbolKind::ResultType, "local:delivery"), parse(r#"{"codes": ["OK", "LATE"], "fields": [{"name": "count", "type": "int", "unit": "crate"}]}"#));
    assert_eq!(def(SymbolKind::TimeType, "local:week"), parse(r#"{"ticks": 7}"#));
    assert!(v.get(SymbolKind::AuthorityScope, "docks").is_some());
    assert!(v.get(SymbolKind::ObserverPolicy, "staff").is_some());
    assert_eq!(def(SymbolKind::Transition, "local:open_to_closed"), parse(r#"{"from": "open", "of": "individual", "to": "closed"}"#));
    assert_eq!(
        def(SymbolKind::Action, "local:unload"),
        parse(r#"{"actor": "individual", "authority": "docks", "capabilities": ["haul"], "parameters": [{"name": "crates", "type": "int", "unit": "crate"}], "result": "local:delivery"}"#)
    );
    // Composed with the names NEXUS and the world engine define, nothing a definition names is unresolved.
    let compose = |file_vocab: &Vocabulary| {
        let mut all = nexus::builtin_vocabulary();
        for s in edict::builtin_vocabulary().symbols().chain(file_vocab.symbols()) {
            all.define(s.clone()).unwrap();
        }
        all
    };
    let all = compose(&v);
    assert!(all.unresolved_in_definitions().is_empty(), "{:?}", all.unresolved_in_definitions());
    // EDICT alone resolves its package's uses against it, and reports them when the definitions are not there.
    pkg.check_vocabulary(&all).expect("EDICT finds every name its package uses");
    let mut without = Vocabulary::new();
    for s in v.symbols().filter(|s| !matches!((s.kind, s.id.as_str()), (SymbolKind::Unit, "crate") | (SymbolKind::Capability, "haul"))) {
        without.define(s.clone()).unwrap();
    }
    let err = pkg.check_vocabulary(&compose(&without)).expect_err("a missing unit and capability are reported");
    let unresolved: BTreeSet<(String, String)> = list(&err.details, "unresolved").iter().map(|u| (text(u, "kind").to_string(), text(u, "id").to_string())).collect();
    assert_eq!(unresolved, BTreeSet::from([("unit".to_string(), "crate".to_string()), ("capability".to_string(), "haul".to_string())]));

    // An edit in the page changes that one definition.
    let before: Vec<(SymbolKind, String, String)> = v.symbols().map(|s| (s.kind, s.id.clone(), s.hash.clone())).collect();
    drive(&mut studio, vec![view("Structure"), pick("predicate", "stocked"), set("fm.type", "int")]);
    validate_and_export(&mut studio);
    let file = json::parse(&std::fs::read_to_string(dir.join("dist").join("world.symbols.json")).unwrap()).unwrap();
    let mut after = Vocabulary::new();
    after.add_file(&file).unwrap();
    assert_eq!(after.get(SymbolKind::Predicate, "stocked").unwrap().definition.get("type"), Some(&Value::from("int")));
    let changed: Vec<&str> = before.iter().filter(|(k, id, h)| after.get(*k, id).map(|s| &s.hash) != Some(h)).map(|(_, id, _)| id.as_str()).collect();
    assert_eq!(changed, ["stocked"]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn see(text: &str) -> Value {
    step(&[("do", "see"), ("text", text)])
}

/// A blank project with `sections` (a JSON object of sections) put in, made through the studio's document path.
fn studio_with(name: &str, template: &str, sections: &str) -> (std::path::PathBuf, StudioState) {
    let dir = temp_dir(name);
    let mut studio = StudioState::new(Project::create(&dir, template).unwrap());
    let mut doc = studio.project.doc.clone();
    if let (Value::Map(m), Value::Map(add)) = (&mut doc, json::parse(sections).unwrap()) {
        for (k, v) in add {
            if let (Some(Value::Map(old)), Value::Map(new)) = (m.get_mut(&k), &v) {
                old.extend(new.clone());
            } else {
                m.insert(k, v);
            }
        }
    }
    let (status, reply) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    assert_eq!(status, 200, "{reply:?}");
    (dir, studio)
}

/// Asserts each `(path, severity, source, words)` is among the studio's diagnostics, and that export is refused.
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

/// SC-01.T3, first sentence: an invalid definition of each kind this batch authors produces an actionable
/// diagnostic: an error or a warning that names the definition and, where one field is wrong, the field
/// (`world_actions/<id>/goal_contribution`, `projections/<id>/expr`), says what is wrong in words, and says who
/// objected (EDICT's own parser or world, the editor's reference check, or NEXUS's vocabulary). Export is refused
/// while any stands, and the page shows each in the definition's own form.
#[test]
fn invalid_edict_definitions_are_reported_at_the_definition_and_shown_in_its_form() {
    // Definitions EDICT or NEXUS refuse, or that would read as unknown or 0 at run time.
    let (dir, mut studio) = studio_with(
        "invalid",
        "blank",
        r#"{
          "project": {"profile": "persistent_society"},
          "resources": [{"id": "local:coin", "label": "Coin"}, {"id": "local:rotting", "label": "Rotting", "expiry_ticks": -3}],
          "world_actions": [
            {"id": "local:bad_command", "command": "core:nonsense", "inputs": []},
            {"id": "local:bad_score", "command": "core:emit", "inputs": [], "goal_contribution": "high"},
            {"id": "local:bad_caps", "command": "core:emit", "inputs": [], "required_capabilities": "haul"},
            {"id": "local:bad_effect", "command": "core:emit", "inputs": [],
             "effects": [{"type": "core:transfer", "args": {"from": "account:a", "to": "account:b", "resource": "local:coin"}}]}
          ],
          "projections": [
            {"id": "local:no_expr"},
            {"id": "local:event_read", "expr": {"event_field": "quantity"}},
            {"id": "local:no_resource", "expr": {"balance": {"account": "account:a", "resource": "local:nothing"}}}
          ],
          "conditions": [
            {"id": "local:bad_terminal", "when": {"lit": true}, "terminal": "yes"},
            {"id": "local:ghost", "when": {"op": "eq", "args": [{"attr": {"entity": "ghost:1", "key": "open"}}, true]}}
          ],
          "intent_order": "random",
          "predicates": [{"id": "odd", "type": "decimal"}],
          "time_types": [{"id": "local:week", "ticks": 7, "unit": "fortnight"}, {"id": "local:month", "ticks": 30}, {"id": "local:month", "ticks": 31}],
          "result_types": [{"id": "local:delivery", "fields": [{"name": "count", "type": "int", "unit": "box"}]}],
          "host_actions": [{"id": "local:unload", "result": "local:nothing", "authority": "nowhere"}],
          "society": [{"id": "setup:nameless", "command": "core:create_place", "params": {"id": "place:1"}}]
        }"#,
    );
    reported(
        &mut studio,
        &[
            ("world_actions/local:bad_command", "error", "runtime", "unknown action command"),
            ("world_actions/local:bad_score/goal_contribution", "error", "editor", "whole number"),
            ("world_actions/local:bad_caps", "error", "runtime", "required_capabilities must be a list"),
            ("world_actions/local:bad_effect/effects/0", "error", "editor", "core:transfer needs \"quantity\""),
            ("projections/local:no_expr", "error", "runtime", "a projection needs expr"),
            ("projections/local:event_read/expr", "error", "editor", "an event field can only be read where an event triggers the evaluation"),
            ("projections/local:no_resource/expr", "error", "editor", "resource \"local:nothing\" is not defined"),
            ("conditions/local:bad_terminal", "error", "runtime", "condition terminal must be a boolean"),
            ("conditions/local:ghost/when", "error", "editor", "entity \"ghost:1\" is not defined"),
            ("intent_order", "error", "editor", "stable or rotating"),
            ("resources/local:rotting", "error", "runtime", "expiry_ticks must be a positive integer"),
            ("predicates/odd", "error", "vocabulary", "unknown field type"),
            ("time_types/local:week", "warning", "vocabulary", "unresolved unit `fortnight`"),
            ("time_types/local:month", "error", "vocabulary", "already has a different definition"),
            ("result_types/local:delivery", "warning", "vocabulary", "unresolved unit `box`"),
            ("host_actions/local:unload", "warning", "vocabulary", "unresolved result_type `local:nothing`"),
            ("host_actions/local:unload", "warning", "vocabulary", "unresolved authority_scope `nowhere`"),
            ("society/setup:nameless", "error", "editor", "name"),
        ],
    );
    // The page shows each where the author edits it.
    drive(
        &mut studio,
        vec![
            view("Behaviour"),
            pick("world_action", "local:bad_score"),
            see("goal_contribution must be a whole number"),
            pick("projection", "local:event_read"),
            see("an event field can only be read"),
            pick("end_condition", "local:ghost"),
            see("entity \"ghost:1\" is not defined"),
            view("Structure"),
            pick("time_type", "local:week"),
            see("unresolved unit `fortnight`"),
            pick("host_action", "local:unload"),
            see("unresolved result_type `local:nothing`"),
            pick("society_entry", "setup:nameless"),
            see("name"),
            pick("resource", "local:rotting"),
            see("expiry_ticks must be a positive integer"),
        ],
    );
    let _ = std::fs::remove_dir_all(&dir);

    // A society entry that is well formed and that the world refuses when it reaches its initial state: the
    // refusal is reported on the entry, by the world.
    let (dir, mut studio) = studio_with(
        "invalid-society",
        "blank",
        r#"{"project": {"profile": "persistent_society"},
            "society": [{"id": "setup:ghost", "command": "core:appoint", "params": {"office": "office:none", "individual": "individual:none"}}]}"#,
    );
    reported(&mut studio, &[("society/setup:ghost", "error", "runtime", "office:none")]);
    let _ = std::fs::remove_dir_all(&dir);

    // A declared conserved total the initial balances exceed is refused by EDICT (its transaction manager refuses the
    // setup unit that would pass it, edict 9419e4f), and reported at the field.
    let (dir, mut studio) = studio_with("invalid-total", "stock", r#"{}"#);
    let mut doc = studio.project.doc.clone();
    if let Value::Map(m) = &mut doc {
        if let Some(Value::List(res)) = m.get_mut("resources") {
            if let Value::Map(r) = &mut res[0] {
                r.insert("conserved_total".into(), 100.into());
            }
        }
    }
    studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)])));
    reported(&mut studio, &[("resources/example:widget/conserved_total", "error", "runtime", "conservation of example:widget: the unit would take the total to 112, above the declared conserved total 100")]);
    drive(&mut studio, vec![view("Structure"), pick("resource", "example:widget"), see("above the declared conserved total 100")]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T3, second sentence: save and reload preserve unedited fields and references. Definitions carry fields
/// the forms do not show (a note, keys of the author's own, a bare predicate name, a society entry's note); one
/// field is edited in each of six forms in the page and a world action is renamed. The saved project.json holds
/// every field nobody edited as it was, the edited ones as the page set them, and every reference to the renamed
/// action (a work offer's, an actor action's performs) follows the new name. Reloading the project from disk gives
/// the same document and the same package hashes, and the export of the reloaded project is the same world.
#[test]
fn save_and_reload_keep_unedited_fields_and_references() {
    let (dir, mut studio) = studio_with(
        "preserve",
        "blank",
        r#"{
          "project": {"profile": "persistent_society"},
          "units": [{"id": "crate", "label": "Crate", "symbol": "cr"}],
          "predicates": ["stocked", {"id": "owes", "type": "bool", "x_since": "v1"}],
          "resources": [{"id": "local:coin", "label": "Coin", "unit": "crate", "x_shelf": "top"}],
          "event_types": [{"id": "local:sold", "label": "Sold", "fields": [{"name": "buyer", "kind": "value"}]}],
          "world_actions": [{"id": "local:sell", "label": "Sell", "command": "core:emit", "inputs": ["buyer"], "note": "kept as written", "x_rationale": "from the design",
            "parameters": {"event_type": "local:sold"},
            "precondition": {"op": "ne", "args": [{"event_field": "buyer"}, {"event_field": "actor_id"}]},
            "preference": 2}],
          "society": [
            {"id": "setup:market", "command": "core:create_place", "params": {"id": "place:market", "name": "Market"}, "note": "the square"},
            {"id": "setup:ada", "command": "core:create_individual", "params": {"id": "individual:1", "display_name": "Ada", "place": "place:market"}}
          ],
          "offers": [{"id": "offer:stall", "label": "The stall", "place": "place:market", "action": "local:sell", "capacity": 1}],
          "actions": [{"id": "action:sell", "label": "Sell", "performs": {"command": "local:sell", "params": {"buyer": "$actor"}}}],
          "host_actions": [{"id": "local:unload", "x_engine": "godot", "parameters": [{"name": "n", "type": "int"}]}]
        }"#,
    );
    let before = studio.project.doc.clone();
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert!(!diagnostics(&state).iter().any(|(s, _, _)| s == "error"), "{:?}", diagnostics(&state));

    drive(
        &mut studio,
        vec![
            view("Structure"),
            pick("predicate", "stocked"),
            set("fm.type", "bool"),
            pick("unit", "crate"),
            set("fm.label", "Crates"),
            pick("society_entry", "setup:market"),
            set("fm.params.name", "The market"),
            pick("host_action", "local:unload"),
            set("fm.label", "Unload"),
            pick("resource", "local:coin"),
            set("res.expiry_ticks", "12"),
            view("Behaviour"),
            pick("world_action", "local:sell"),
            set("fm.label", "Sell goods"),
            set("id", "local:trade"),
        ],
    );

    // What was saved: the edits, the rename followed everywhere, and everything else as it was.
    let saved = Project::load(&dir).unwrap().doc;
    let at = |doc: &Value, section: &str, i: usize| list(doc, section)[i].clone();
    let parse = |t: &str| json::parse(t).unwrap();
    assert_eq!(at(&saved, "units", 0), parse(r#"{"id": "crate", "label": "Crates", "symbol": "cr"}"#));
    assert_eq!(at(&saved, "predicates", 0), parse(r#"{"id": "stocked", "type": "bool"}"#), "a bare name becomes a definition when its form is edited");
    assert_eq!(at(&saved, "predicates", 1), at(&before, "predicates", 1));
    assert_eq!(at(&saved, "resources", 0), parse(r#"{"id": "local:coin", "label": "Coin", "unit": "crate", "x_shelf": "top", "expiry_ticks": 12}"#));
    assert_eq!(at(&saved, "society", 0), parse(r#"{"id": "setup:market", "command": "core:create_place", "params": {"id": "place:market", "name": "The market"}, "note": "the square"}"#));
    assert_eq!(at(&saved, "society", 1), at(&before, "society", 1));
    assert_eq!(at(&saved, "host_actions", 0), parse(r#"{"id": "local:unload", "label": "Unload", "x_engine": "godot", "parameters": [{"name": "n", "type": "int"}]}"#));
    let mut sell = at(&before, "world_actions", 0);
    if let Value::Map(m) = &mut sell {
        m.insert("id".into(), "local:trade".into());
        m.insert("label".into(), "Sell goods".into());
    }
    assert_eq!(at(&saved, "world_actions", 0), sell, "every field the form did not change is kept");
    assert_eq!(text(&at(&saved, "offers", 0), "action"), "local:trade", "the offer follows the rename");
    assert_eq!(at(&saved, "actions", 0).get("performs").and_then(|p| p.get("command")), Some(&Value::from("local:trade")), "the actor action's performs follows it");
    assert_eq!(at(&saved, "event_types", 0), at(&before, "event_types", 0));

    // Reload: the same document and the same packages.
    let (_, state) = studio.handle("GET", "/api/state", "");
    let hashes = |s: &Value| ["package_hash", "actors_hash", "narrative_hash"].map(|k| s.get(k).cloned().unwrap_or(Value::Null));
    let mut reloaded = StudioState::new(Project::load(&dir).unwrap());
    let (_, again) = reloaded.handle("GET", "/api/state", "");
    assert_eq!(again.get("doc"), Some(&saved));
    assert_eq!(hashes(&again), hashes(&state));
    assert!(hashes(&again)[0] != Value::Null, "the world compiled: {:?}", diagnostics(&again));
    let pkg = validate_and_export(&mut reloaded);
    let trade = pkg.content.actions.iter().find(|a| a.id == "local:trade").expect("the renamed action is packaged");
    assert_eq!(trade.preference, 2);
    // What the author keeps for themselves stays in the project: EDICT takes only the fields it reads (EDICT 14.2).
    assert!(["x_rationale", "note", "label"].iter().all(|k| trade.raw.get(k).is_none()), "{:?}", trade.raw);
    assert_eq!(pkg.content.resource_defs["local:coin"].expiry_ticks, Some(12));
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T1 and T2 for the parameter controls of the society forms that the fixture above does not fill (EDICT
/// `schema` parameter kinds: `entity_type`, `map`, `attribute_map`, `relationship_kind`, `relationship`, `account`,
/// `event_type`, `string_list`, `action_list`, `expression`, `reservation_list`, `belief_list`): each is set through
/// the control the page renders for its kind, in a record or in a setup command, on the stock project. EDICT alone
/// reaches the state they say, and the world then runs on them: the hold refuses the operation it names, the goal's
/// condition completes it once the host's transfer makes it true, and the external task's reservation is held
/// until the task expires and is then released.
#[test]
fn every_society_parameter_control_writes_what_edict_reads() {
    let dir = temp_dir("society-controls");
    let mut studio = StudioState::new(Project::create(&dir, "stock").unwrap());
    let mut steps = vec![package(), set("pk.profile", "persistent_society"), view("Structure")];
    steps.extend([add("Attributes"), set("id", "mood"), set("fm.type", "string"), set("fm.of", "individual")]);
    steps.extend([add("Places"), set("fm.params.name", "Market")]);
    // An individual: attribute_map, map, string_list.
    steps.extend([
        add("Individuals"),
        set("fm.params.display_name", "Ada"),
        set("fm.params.capabilities", "ordering"),
        set("fm.params.attributes", r#"{"mood": "calm"}"#),
        set("fm.params.dispositions", r#"{"bold": 3}"#),
        set("fm.params.needs", r#"{"rest": 200}"#),
        set("fm.params.tags", "trader, local"),
    ]);
    steps.extend([add("Fact definitions"), set("fm.params.predicate", "stocked")]);
    steps.extend([add("Facts"), set("fm.params.subject", "store:north"), set("fm.params.predicate", "stocked"), set("fm.params.value", "true")]);
    // A goal whose condition (an expression) is that the south store holds at least 20 widgets.
    steps.extend([
        add("Goals"),
        set("fm.params.individual", "individual:1"),
        set("fm.params.name", "south_full"),
        set("fm.params.condition.k", "op"),
        set("fm.params.condition.op", "ge"),
        set("fm.params.condition.a0.k", "balance"),
        set("fm.params.condition.a0.a.v", "account:store:south"),
        set("fm.params.condition.a1.v", "20"),
    ]);
    // An external task that holds 2 of the north store's widgets while it is open (reservation_list rows).
    steps.extend([
        add("External tasks"),
        set("fm.params.kind", "audit"),
        set("fm.params.subject", "store:north"),
        set("fm.params.expires_tick", "3"),
        click("fm.params.reservations.add"),
        set("fm.params.reservations.0.account", "account:store:north"),
        set("fm.params.reservations.0.resource", "example:widget"),
        set("fm.params.reservations.0.quantity", "2"),
    ]);
    steps.extend([add("Channels"), set("fm.params.senders", "individual:1"), set("fm.params.recipients", "individual:1, store:north")]);
    // Setup commands, one per remaining kind.
    steps.extend([
        add("Setup commands"),
        set("fm.command", "core:create_entity"),
        set("fm.params.id", "store:east"),
        set("fm.params.type", "example:store"),
        set("fm.params.attrs", r#"{"region": "east", "reorder_point": 4}"#),
    ]);
    steps.extend([
        add("Setup commands"),
        set("fm.command", "core:relate"),
        set("fm.params.id", "rel:acme_east"),
        set("fm.params.kind", "example:supplies"),
        set("fm.params.from", "supplier:acme"),
        set("fm.params.to", "store:east"),
    ]);
    steps.extend([add("Setup commands"), set("fm.command", "core:unrelate"), set("fm.params.id", "rel:acme_south")]);
    steps.extend([
        add("Setup commands"),
        set("fm.command", "core:transfer"),
        set("fm.params.from", "account:supplier:acme"),
        set("fm.params.to", "account:store:south"),
        set("fm.params.resource", "example:widget"),
        set("fm.params.quantity", "7"),
    ]);
    steps.extend([add("Setup commands"), set("fm.command", "core:emit"), set("fm.params.event_type", "example:restocked"), set("fm.params.subjects", "store:south")]);
    steps.extend([
        add("Setup commands"),
        set("fm.command", "core:place_hold"),
        set("fm.params.id", "hold:ada"),
        set("fm.params.entity", "individual:1"),
        set("fm.params.holder", "local:keeper"),
        set("fm.params.refuses", "core:relocate_individual"),
    ]);
    // Two beliefs in one command (belief_list rows): one of a fact, one of a proposition.
    steps.extend([
        add("Setup commands"),
        set("fm.command", "core:set_beliefs"),
        set("fm.params.holder", "individual:1"),
        click("fm.params.beliefs.add"),
        set("fm.params.beliefs.0.fact", "fact:1"),
        set("fm.params.beliefs.0.confidence", "800"),
        click("fm.params.beliefs.add"),
        set("fm.params.beliefs.1.fact", ""),
        set("fm.params.beliefs.1.proposition", r#"{"subject": "store:south", "predicate": "stocked", "value": false}"#),
        set("fm.params.beliefs.1.confidence", "300"),
        set("fm.params.beliefs.1.source", "rumour"),
    ]);
    drive(&mut studio, steps);

    let pkg = validate_and_export(&mut studio);
    // An entry whose command writes a record goes to the package as that record (an entity, a relationship, a
    // hold); the others stay setup commands, in document order.
    assert_eq!(pkg.setup.iter().map(|i| i.action_type.as_str()).collect::<Vec<_>>(), ["core:unrelate", "core:transfer", "core:emit", "core:set_beliefs"]);
    let initial = pkg.initial.to_value();
    for (collection, id) in [("entities", "store:east"), ("relationships", "rel:acme_east"), ("holds", "hold:ada")] {
        assert!(list(&initial, collection).iter().any(|r| r.get("id").and_then(Value::as_str) == Some(id)), "{collection} {id}: {}", json::encode(&initial));
    }
    let mut w = pkg.instantiate(false).unwrap();
    let st = w.state();
    let rec = |c: &str, id: &str| st.rec(c, id).cloned().unwrap_or_else(|| panic!("no {c} {id}"));
    let parse = |t: &str| json::parse(t).unwrap();
    // The individual's maps and lists.
    let ada = rec("individuals", "individual:1");
    assert_eq!(ada.get("attributes"), Some(&parse(r#"{"mood": "calm"}"#)));
    assert_eq!(ada.get("dispositions"), Some(&parse(r#"{"bold": 3}"#)));
    assert_eq!(ada.get("needs"), Some(&parse(r#"{"rest": 200}"#)));
    assert_eq!(ada.get("tags"), Some(&parse(r#"["trader", "local"]"#)));
    assert_eq!(ada.get("capabilities"), Some(&parse(r#"["ordering"]"#)));
    // The entity of the project's own type, with its attributes; the new relationship and the removed one.
    let east = &st.entities["store:east"];
    assert_eq!((east.etype.as_str(), east.attrs.get("region"), east.attrs.get("reorder_point")), ("example:store", Some(&Value::from("east")), Some(&Value::Int(4))));
    let rel = &st.relationships["rel:acme_east"];
    assert_eq!((rel.kind.as_str(), rel.from.as_str(), rel.to.as_str()), ("example:supplies", "supplier:acme", "store:east"));
    assert!(!st.relationships.contains_key("rel:acme_south"), "the unrelate setup command removed it");
    assert!(st.relationships.contains_key("rel:acme_north"));
    // The transfer between accounts, and the reservation the task holds.
    assert_eq!(st.accounts["account:store:south"].balance("example:widget"), 10);
    assert_eq!(st.accounts["account:supplier:acme"].balance("example:widget"), 93);
    assert_eq!((st.accounts["account:store:north"].balance("example:widget"), st.accounts["account:store:north"].available("example:widget")), (12, 10));
    assert_eq!(rec("external_tasks", "external_task:1").get("reservations"), Some(&parse(r#"[{"account": "account:store:north", "resource": "example:widget", "quantity": 2}]"#)));
    // The event the setup emitted, with its subjects.
    let restocked: Vec<Vec<String>> = w.events().iter().filter(|e| e.event_type == "example:restocked").map(|e| e.subject_ids.clone()).collect();
    assert_eq!(restocked, [vec!["store:south".to_string()]]);
    // The channel's lists, the hold, the goal's condition and the two beliefs.
    let ch = rec("channels", "channel:1");
    assert_eq!((ch.get("senders"), ch.get("recipients")), (Some(&parse(r#"["individual:1"]"#)), Some(&parse(r#"["individual:1", "store:north"]"#))));
    let hold = rec("holds", "hold:ada");
    assert_eq!((hold.get("entity"), hold.get("refuses"), hold.get("status")), (Some(&Value::from("individual:1")), Some(&parse(r#"["core:relocate_individual"]"#)), Some(&Value::from("active"))));
    let goal = rec("goals", "goal:individual:1:south_full");
    assert_eq!(goal.get("condition"), Some(&parse(r#"{"op": "ge", "args": [{"balance": {"account": "account:store:south", "resource": "example:widget"}}, 20]}"#)));
    assert_eq!(goal.get("status"), Some(&Value::from("active")), "10 is fewer than 20");
    assert_eq!(rec("beliefs", "belief:individual:1:fact:1").get("confidence"), Some(&Value::Int(800)));
    let rumour = rec("beliefs", "belief:individual:1:store:south:stocked");
    assert_eq!((rumour.get("value"), rumour.get("confidence")), (Some(&Value::Bool(false)), Some(&Value::Int(300))));

    // The world runs on them. Tick 2: the hold refuses moving Ada, and the host tops the south store up to 20,
    // which completes the goal.
    let mut moved = host_command("host:move", "core:relocate_individual", json::parse(r#"{"individual": "individual:1", "place": "place:1"}"#).unwrap());
    moved.actor_ref = Some("individual:1".into());
    w.submit_command(&moved).unwrap();
    w.submit_command(&host_command("host:top_up", "core:transfer", parse(r#"{"from": "account:supplier:acme", "to": "account:store:south", "resource": "example:widget", "quantity": 10}"#))).unwrap();
    w.step().unwrap();
    let refused = w.command_status("host:move").unwrap();
    assert_eq!((refused.status, refused.code), (nexus::Status::Failed, Some(nexus::ErrorCode::PreconditionFailed)));
    assert!(refused.message.contains("held by local:keeper") && refused.message.contains("[hold:ada]"), "the hold refuses it: {}", refused.message);
    assert_eq!(w.state().rec("individuals", "individual:1").and_then(|r| r.get("place_id")).cloned(), Some(Value::Null));
    assert_eq!(w.command_status("host:top_up").unwrap().status, nexus::Status::Completed);
    assert_eq!(w.state().rec("goals", "goal:individual:1:south_full").and_then(|g| g.get("status")).cloned(), Some(Value::from("completed")), "its condition now holds");
    // Tick 3: the task expires and its reservation is released.
    w.step().unwrap();
    assert_eq!(w.state().rec("external_tasks", "external_task:1").and_then(|t| t.get("status")).cloned(), Some(Value::from("expired")));
    assert_eq!(w.state().accounts["account:store:north"].available("example:widget"), 12);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SC-01.T1 and T2 for the rest of a world action's form: its command chosen in the page, the parameters an
/// intent supplies (`inputs`) read by its precondition, and all six score terms (EDICT 14.3: `goal_contribution +
/// expected_benefit + preference - resource_cost - expected_risk - time_cost`). EDICT alone runs the export: an
/// intent that names the action with a parameter its precondition accepts commits the action's event carrying that
/// parameter, and one it does not accept is refused. Removing the input in the page leaves the precondition reading
/// a field no intent supplies, which the studio reports at the precondition.
#[test]
fn a_world_action_reads_the_inputs_an_intent_supplies_and_every_score_term_counts() {
    let dir = temp_dir("world-action-inputs");
    let mut studio = StudioState::new(Project::create(&dir, "blank").unwrap());
    let mut steps = vec![package(), set("pk.profile", "persistent_society"), view("Structure")];
    steps.extend([add("Event types"), set("id", "local:audit")]);
    steps.extend([add("Individuals"), set("fm.params.display_name", "Ada")]);
    steps.extend([
        view("Behaviour"),
        add("World actions"),
        set("id", "local:audit"),
        set("fm.command", "core:emit"),
        set("fm.inputs", "amount"),
        click("fm.parameters.event_type.add"),
        set("fm.parameters.event_type.v", "local:audit"),
        // Only when the intent's amount is more than 2.
        click("fm.precondition.add"),
        set("fm.precondition.k", "op"),
        set("fm.precondition.op", "gt"),
        set("fm.precondition.a0.k", "event_field"),
        set("fm.precondition.a0.f", "amount"),
        set("fm.precondition.a1.v", "2"),
        set("fm.goal_contribution", "7"),
        set("fm.expected_benefit", "5"),
        set("fm.preference", "2"),
        set("fm.resource_cost", "3"),
        set("fm.expected_risk", "4"),
        set("fm.time_cost", "1"),
    ]);
    let state = drive(&mut studio, steps);
    let near: Vec<_> = diagnostics(&state).into_iter().filter(|(_, p, _)| p.starts_with("world_actions/local:audit")).collect();
    assert!(near.is_empty(), "the inputs are declared and the precondition reads one: {near:?}");

    let pkg = validate_and_export(&mut studio);
    let a = pkg.content.actions.iter().find(|a| a.id == "local:audit").expect("the action is packaged");
    assert_eq!(
        (a.command.as_str(), a.goal_contribution, a.expected_benefit, a.preference, a.resource_cost, a.expected_risk, a.time_cost, a.score()),
        ("core:emit", 7, 5, 2, 3, 4, 1, 6)
    );
    let mut w = pkg.instantiate(false).unwrap();
    let mut ok = host_command("host:audit:1", "local:audit", parse_v(r#"{"amount": 3}"#));
    ok.actor_ref = Some("individual:1".into());
    let mut low = host_command("host:audit:2", "local:audit", parse_v(r#"{"amount": 1}"#));
    low.actor_ref = Some("individual:1".into());
    w.submit_command(&ok).unwrap();
    w.submit_command(&low).unwrap();
    w.step().unwrap();
    assert_eq!(w.command_status("host:audit:1").unwrap().status, nexus::Status::Completed);
    let low_status = w.command_status("host:audit:2").unwrap();
    assert_eq!((low_status.status, low_status.code), (nexus::Status::Failed, Some(nexus::ErrorCode::PreconditionFailed)));
    let audits: Vec<Value> = w.events().iter().filter(|e| e.event_type == "local:audit").map(|e| e.payload.get("amount").cloned().unwrap_or(Value::Null)).collect();
    assert_eq!(audits, [Value::Int(3)], "one event, carrying the intent's amount");

    // An edit in the page: no inputs. The precondition now reads a field no intent supplies.
    let state = drive(&mut studio, vec![view("Behaviour"), pick("world_action", "local:audit"), set("fm.inputs", "")]);
    let near: Vec<_> = diagnostics(&state).into_iter().filter(|(_, p, _)| p.starts_with("world_actions/local:audit")).collect();
    assert!(near.iter().any(|(s, p, m)| s == "warning" && p == "world_actions/local:audit/precondition" && m.contains("\"amount\"")), "{near:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn parse_v(t: &str) -> Value {
    json::parse(t).unwrap()
}

/// SC-01.T2 for a resource's expiry (EDICT 12.1 "optional expiry rules"; 17 phase 3 "Resolve due scheduled actions
/// and expirations"; 12.2): an expiry set in the page's resource inspector runs on EDICT alone. Each quantity
/// credited to an account expires that many ticks after its credit: the world removes it in phase 3 and commits
/// resource.expired; a debit takes the credit that expires first; a quantity a host transfers later expires on its
/// own clock; the declared conserved total still holds, counting what expired. Clearing the expiry in the page turns
/// it off: nothing expires.
#[test]
fn an_expiry_authored_in_the_page_runs_on_edict_alone() {
    let dir = temp_dir("expiry");
    let mut studio = StudioState::new(Project::create(&dir, "stock").unwrap());
    drive(&mut studio, vec![view("Structure"), pick("resource", "example:widget"), set("res.expiry_ticks", "3"), set("res.conserved", "true"), set("res.conserved_total", "115")]);
    let pkg = validate_and_export(&mut studio);
    assert_eq!(pkg.content.resource_defs["example:widget"].expiry_ticks, Some(3));

    let mut w = pkg.instantiate(false).unwrap();
    let start = w.tick();
    let bal = |w: &edict::World, holder: &str| w.state().accounts[&format!("account:{holder}")].balance("example:widget");
    // Tick start+1: the host moves 10 from the supplier to the south store; that quantity is a fresh credit there.
    w.submit_command(&host_command("host:refill", "core:transfer", parse_v(r#"{"from": "account:supplier:acme", "to": "account:store:south", "resource": "example:widget", "quantity": 10}"#))).unwrap();
    let mut seen = vec![(w.tick(), bal(&w, "supplier:acme"), bal(&w, "store:north"), bal(&w, "store:south"))];
    for _ in 0..5 {
        w.step().unwrap();
        seen.push((w.tick(), bal(&w, "supplier:acme"), bal(&w, "store:north"), bal(&w, "store:south")));
        w.check_invariants().expect("the conserved total holds, counting what expired");
    }
    let expired: Vec<(i64, String, i64)> = w
        .events()
        .iter()
        .filter(|e| e.event_type == "resource.expired")
        .map(|e| (e.tick as i64, text(&e.payload, "account").to_string(), e.payload.get("quantity").and_then(Value::as_int).unwrap()))
        .collect();
    let s = start as i64;
    // The initial balances were credited when the initial state was reached (tick `start`) and expire at start+3; the
    // 10 the supplier gave at start+1 expire at start+4. The transfer took the supplier's credit that expires first.
    assert_eq!(
        seen.iter().map(|(t, a, n, so)| (*t as i64 - s, *a, *n, *so)).collect::<Vec<_>>(),
        [(0, 100, 12, 3), (1, 90, 12, 13), (2, 90, 12, 13), (3, 0, 0, 10), (4, 0, 0, 0), (5, 0, 0, 0)],
        "{expired:?}"
    );
    let at = |k: i64, acct: &str, q: i64| (s + k, acct.to_string(), q);
    let mut expected = vec![at(3, "account:store:north", 12), at(3, "account:store:south", 3), at(3, "account:supplier:acme", 90), at(4, "account:store:south", 10)];
    let mut got = expired.clone();
    expected.sort();
    got.sort();
    assert_eq!(got, expected);

    // Cleared in the page: the same run, and nothing expires.
    drive(&mut studio, vec![view("Structure"), pick("resource", "example:widget"), set("res.expiry_ticks", "")]);
    let pkg = validate_and_export(&mut studio);
    assert_eq!(pkg.content.resource_defs["example:widget"].expiry_ticks, None);
    let mut w = pkg.instantiate(false).unwrap();
    for _ in 0..6 {
        w.step().unwrap();
    }
    assert!(w.events().iter().all(|e| e.event_type != "resource.expired"));
    assert_eq!((bal(&w, "supplier:acme"), bal(&w, "store:north"), bal(&w, "store:south")), (100, 12, 3));
    let _ = std::fs::remove_dir_all(&dir);
}
