//! Artificial life across the engines, proved on the example project `examples/alife` through the runtime a game
//! uses (`blackaxiom_host::Session`, which `scribe::living` opens on the export). Each run is one join from
//! `blackaxiom-nexus/A_LIFE_REVIEW.md`:
//!
//! - `run:market`: a place offers work, actors find it from what they perceive, and the world gives the one slot to
//!   one of them (G2).
//! - `run:watch`: a collective ranks what its leader believes and orders its members; the world refuses the order
//!   that rested on a wrong belief, and the leader hears of it (G3).
//! - `run:brawl`: only those present know of an event; a bystander who saw it becomes an actor; the event reads as
//!   news; the narrative and the world's setup each keep someone they need (G6, G7, G8).
//! - `run:fade`: a belief fades at its authored rate (G4).
//! - `run:rumour`: a witness tells someone who was not there, over a channel, and the one told believes it (G6).
//! - `run:embodied`: a host watches one actor and plays another, gives it back, and a save in the middle loads to
//!   the same state (G1).
//! - `calibration:work`: the simulated outcomes of an action against the outcomes recorded in play (G5).

use nexus::{json, Value};
use scribe::workspace::{list, text, Project};
use std::path::{Path, PathBuf};

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join("alife")
}

fn project() -> (Project, scribe::Build) {
    let p = Project::load(&example()).unwrap();
    let b = scribe::build(&p.doc);
    assert_eq!(b.errors(), 0, "{:#?}", b.diagnostics());
    (p, b)
}

fn living(p: &Project, b: &scribe::Build, id: &str) -> Value {
    let spec = list(&p.doc, "living_runs").iter().find(|r| text(r, "id") == id).unwrap_or_else(|| panic!("no run {id}")).clone();
    scribe::living::run(b, &p.doc, &spec).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn assert_all_pass(report: &Value) {
    let failed: Vec<String> = list(report, "expectations")
        .iter()
        .filter(|e| e.get("passed") != Some(&Value::Bool(true)))
        .map(|e| format!("{} ({}): observed {}", text(e, "id"), text(e, "label"), json::encode(e.get("observed").unwrap_or(&Value::Null))))
        .collect();
    assert!(failed.is_empty(), "{} failed:\n  {}\n{}", text(report, "run"), failed.join("\n  "), trace(report));
}

/// What happened in a run, one line per event and intent, for a failing assertion.
fn trace(report: &Value) -> String {
    let mut out = String::new();
    for t in list(report, "ticks") {
        let n = t.get("tick").and_then(Value::as_int).unwrap_or(0);
        for s in list(t, "steps") {
            out.push_str(&format!("tick {n} step {} {} {}\n", text(s, "step"), text(s, "status"), text(s, "message")));
        }
        for e in list(t, "events") {
            out.push_str(&format!("tick {n} event {} {}\n", text(e, "type"), json::encode(e.get("payload").unwrap_or(&Value::Null))));
        }
        for i in list(t, "intents") {
            out.push_str(&format!("tick {n} intent {} {} {} -> {} ({})\n", text(i, "actor"), text(i, "action"), json::encode(i.get("parameters").unwrap_or(&Value::Null)), text(i, "status"), text(i, "route")));
        }
        for key in ["promoted", "retired", "fidelity", "host_requests"] {
            if !list(t, key).is_empty() {
                out.push_str(&format!("tick {n} {key} {}\n", json::encode(t.get(key).unwrap())));
            }
        }
    }
    out
}

#[test]
fn the_example_compiles_with_every_section_in_its_package() {
    let (p, b) = project();
    let world = b.world.as_ref().unwrap().package.as_ref().unwrap();
    assert!(world.content.witnessed_events.contains("example:brawl"), "an event type marked witnessed");
    assert_eq!(world.content.reports.len(), 1);
    // The world's state is records (the work on offer, the hold on the captain), and nothing is left to `setup`.
    assert_eq!((world.initial.entries("offers").len(), world.initial.entries("holds").len()), (1, 1));
    assert!(world.setup.is_empty());
    let actors = b.actors.as_ref().unwrap().package.as_ref().unwrap();
    assert_eq!((actors.belief_decay.len(), actors.collectives.len()), (1, 1));
    assert_eq!(actors.fidelity.as_ref().map(|f| f.rules.len()), Some(1));
    assert!(actors.perception_rules.iter().any(|r| r.id == "perception:affordance_available"), "the affordances preset");
    let take = actors.actions.iter().find(|a| a.id == "action:take_work").unwrap();
    assert_eq!(take.parameters[0].also.len(), 2, "a target's further conditions");
    let bindings = scribe::actors::bindings(&p.doc);
    assert_eq!(list(&bindings, "promotions").len(), 1);
    assert_eq!(bindings.get("perceive_setup"), Some(&Value::Bool(true)));
    // The role's hold reaches the narrative the bundle carries.
    let bundle = scribe::bundle::export(&b, &p.doc, None).unwrap();
    assert!(json::encode(bundle.get("narrative").unwrap()).contains("must be heard"));
}

#[test]
fn mistakes_in_the_new_sections_are_reported_where_they_are() {
    let (p, _) = project();
    let broken = |edit: &dyn Fn(&mut std::collections::BTreeMap<nexus::Text, Value>)| {
        let mut doc = p.doc.clone();
        if let Value::Map(m) = &mut doc {
            edit(m);
        }
        scribe::build(&doc).diagnostics()
    };
    let has = |d: &[scribe::world::Diagnostic], path: &str, part: &str| d.iter().any(|x| x.path.starts_with(path) && x.message.contains(part));
    let d = broken(&|m| {
        m.insert("promotions".into(), json::parse(r#"[{"id":"promotion:x","event_type":"example:brawl","archetype":"archetype:nobody"}]"#).unwrap());
    });
    assert!(has(&d, "promotions/promotion:x", "archetype"), "{d:#?}");
    let d = broken(&|m| {
        m.insert("offers".into(), json::parse(r#"[{"id":"offer:x","place":"place:nowhere","action":"example:trade"}]"#).unwrap());
    });
    assert!(has(&d, "offers/offer:x", "place:nowhere"), "the world refuses an offer at no place: {d:#?}");
    let d = broken(&|m| {
        m.insert("holds".into(), json::parse(r#"[{"id":"hold:x","entity":"individual:eve","holder":"example:x","refuses":[]}]"#).unwrap());
    });
    assert!(has(&d, "holds/hold:x", "refuses"), "{d:#?}");
    let d = broken(&|m| {
        m.insert("reports".into(), json::parse(r#"[{"id":"report:x","event_type":"example:brawl","severity":"loud","title":"t"}]"#).unwrap());
    });
    assert!(has(&d, "reports/report:x", "severity"), "{d:#?}");
    let d = broken(&|m| {
        m.insert("belief_decay".into(), json::parse(r#"[{"id":"decay:x","predicate":"brawl_by","per_tick":-5}]"#).unwrap());
    });
    assert!(has(&d, "belief_decay/decay:x", ""), "{d:#?}");
    let d = broken(&|m| {
        m.insert("collectives".into(), json::parse(r#"[{"id":"collective:x","group":"group:none","targets":{"believed":"trouble"},"assigns":"ordered_to"}]"#).unwrap());
    });
    assert!(has(&d, "collectives/collective:x", "group:none"), "{d:#?}");
    let d = broken(&|m| {
        m.insert("calibrations".into(), json::parse(r#"[{"id":"calibration:x","run":"run:none","seeds":[1],"checks":[]}]"#).unwrap());
    });
    assert!(has(&d, "calibrations/calibration:x", "run:none"), "{d:#?}");
    let d = broken(&|m| {
        m.insert("perception_presets".into(), json::parse(r#"["telepathy"]"#).unwrap());
    });
    assert!(has(&d, "perception_presets", "telepathy"), "{d:#?}");
}

#[test]
fn a_place_offers_work_and_the_world_gives_its_one_slot_to_one_actor() {
    let (p, b) = project();
    let r = living(&p, &b, "run:market");
    assert_all_pass(&r);
    // The offer was found by perception, not handed over: the intent's basis names the beliefs that chose it.
    let take = list(&r, "ticks").iter().flat_map(|t| list(t, "intents").to_vec()).find(|i| text(i, "action") == "action:take_work").unwrap();
    assert_eq!(take.get("parameters").and_then(|p| p.get("target")), Some(&"offer:stall".into()));
    let basis = json::encode(take.get("basis").unwrap());
    for belief in ["offer:stall.available", "offer:stall.offers", "offer:stall.at"] {
        assert!(basis.contains(belief), "the basis cites {belief}: {basis}");
    }
}

#[test]
fn a_collective_orders_its_members_and_the_world_refuses_what_its_leader_got_wrong() {
    let (p, b) = project();
    let r = living(&p, &b, "run:watch");
    assert_all_pass(&r);
    let patrols: Vec<Value> = list(&r, "ticks").iter().flat_map(|t| list(t, "intents").to_vec()).filter(|i| text(i, "action") == "action:patrol").collect();
    let to = |status: &str| -> Vec<String> { patrols.iter().filter(|i| text(i, "status") == status).map(|i| text(i.get("parameters").unwrap(), "target").to_string()).collect() };
    assert_eq!(to("committed"), vec!["site:north".to_string()]);
    assert!(to("failed").contains(&"site:south".to_string()), "{:?}", to("failed"));
    // The assignments are there to read, each with its target and how it ended.
    let ended = |target: &str, status: &str| list(&Value::map([("a", r.get("assignments").cloned().unwrap())]), "a").iter().any(|a| text(a, "target") == target && text(a, "status") == status);
    assert!(ended("site:north", "fulfilled") && ended("site:south", "failed"), "{}", json::encode(r.get("assignments").unwrap()));
}

#[test]
fn only_those_present_know_of_an_event_and_a_bystander_who_saw_it_becomes_an_actor() {
    let (p, b) = project();
    let r = living(&p, &b, "run:brawl");
    assert_all_pass(&r);
    let promoted: Vec<Value> = list(&r, "ticks").iter().flat_map(|t| list(t, "promoted").to_vec()).collect();
    assert_eq!(promoted.len(), 1, "{promoted:?}");
    assert_eq!((text(&promoted[0], "rule"), text(&promoted[0], "actor")), ("promotion:witness", "agent:dee"));
    // The identity map has the new actor with its individual.
    let map = r.get("actors").cloned().unwrap();
    assert!(map.as_list().unwrap().iter().any(|a| text(a, "actor") == "agent:dee" && text(a, "entity") == "individual:dee"), "{}", json::encode(&map));
    // The news is worded by the project's template and names who could tell of it.
    let news: Vec<Value> = list(&r, "ticks").iter().flat_map(|t| list(t, "reports").to_vec()).collect();
    assert_eq!(text(&news[0], "title"), "Brawl at place:market");
    let sources: Vec<&str> = list(&news[0], "sources").iter().filter_map(Value::as_str).collect();
    assert_eq!(sources, vec!["individual:ada", "individual:ben", "individual:dee"]);
    // Both refusals name who holds the person and why.
    let refused: Vec<String> = list(&r, "ticks").iter().flat_map(|t| list(t, "steps").to_vec()).filter(|s| text(s, "status") == "failed").map(|s| text(&s, "message").to_string()).collect();
    assert!(refused.iter().any(|m| m.contains("must be heard")), "{refused:?}");
    assert!(refused.iter().any(|m| m.contains("the watch needs its captain")), "{refused:?}");
}

#[test]
fn a_belief_fades_at_its_authored_rate_and_others_are_kept() {
    let (p, b) = project();
    assert_all_pass(&living(&p, &b, "run:fade"));
}

#[test]
fn a_host_plays_one_actor_and_gives_it_back_and_a_save_in_the_middle_loads_the_same() {
    let (p, b) = project();
    let r = living(&p, &b, "run:embodied");
    assert_all_pass(&r);
    assert_eq!(r.get("reloaded_at"), Some(&Value::Int(4)), "the run carried on from its own save");
    // The same actor, the same action: carried out by the host while claimed, each record saying who did it.
    let records = list(r.get("telemetry").unwrap(), "records").to_vec();
    let by_host: Vec<&Value> = records.iter().filter(|x| text(x, "executor") == "host:view").collect();
    assert!(by_host.iter().all(|x| text(x, "actor") == "agent:ben"));
    assert_eq!(by_host.iter().find(|x| text(x, "action") == "action:take_work").and_then(|x| x.get("measures")).and_then(|m| m.get("effort")), Some(&Value::Int(3)));
    // The policy moved the watched actor, and the host's claim and release are in the tick reports.
    let changes: Vec<Value> = list(&r, "ticks").iter().flat_map(|t| list(t, "fidelity").to_vec()).collect();
    assert!(changes.iter().any(|c| text(c, "actor") == "agent:ada" && text(c, "profile") == "embodied" && text(c, "reason") == "detail:watched"), "{changes:?}");
    // The recorded telemetry in the example is what this run produces.
    let saved = json::parse(&std::fs::read_to_string(example().join("telemetry").join("play.json")).unwrap()).unwrap();
    assert_eq!(saved.get("records"), r.get("telemetry").unwrap().get("records"), "regenerate examples/alife/telemetry/play.json from run:embodied");
}

#[test]
fn simulated_outcomes_are_compared_with_recorded_play_within_stated_tolerances() {
    let (p, b) = project();
    let spec = list(&p.doc, "calibrations")[0].clone();
    let r = scribe::calibration::run(&b, &p.doc, &spec, Some(&p.dir)).unwrap();
    assert_eq!(r.get("failed"), Some(&Value::Int(0)), "{}", json::encode(&r));
    let work = list(&r, "checks").iter().find(|c| text(c, "id") == "check:take_work").cloned().unwrap();
    let side = |which: &str, key: &str| work.get(which).and_then(|a| a.get(key)).and_then(Value::as_int);
    assert_eq!((side("abstract", "samples"), side("abstract", "success_permille")), (Some(8), Some(500)), "four seeds, two traders each, and one of two gets the place");
    assert_eq!((side("embodied", "samples"), side("embodied", "success_permille")), (Some(1), Some(1000)), "only what the host carried out counts as played");
    // Played, the action waits for the world to answer the host: one tick longer than simulated, inside the tolerance.
    assert_eq!((side("abstract", "mean_duration_milli"), side("embodied", "mean_duration_milli")), (Some(1000), Some(2000)));

    // The same comparison with a tighter tolerance fails, and says what is outside it.
    let mut tight = spec.clone();
    if let Value::Map(m) = &mut tight {
        m.insert("checks".into(), json::parse(r#"[{"id":"check:tight","action":"action:take_work","min_samples":1,"max_success_delta":100,"max_duration_delta":0}]"#).unwrap());
    }
    let r = scribe::calibration::run(&b, &p.doc, &tight, Some(&p.dir)).unwrap();
    assert_eq!(r.get("failed"), Some(&Value::Int(1)));
    let reason = text(&list(&r, "checks")[0], "reason").to_string();
    assert!(reason.contains("success_permille") && reason.contains("mean_duration_milli"), "{reason}");

    // Records given inline, and too few of them: a failure to measure, not a pass.
    let mut inline = spec.clone();
    if let Value::Map(m) = &mut inline {
        m.remove("recorded");
        m.insert("recorded_records".into(), json::parse(r#"[{"action":"action:take_work","executor":"host:view","ok":true,"code":"OK","duration":1,"measures":{}}]"#).unwrap());
        m.insert("checks".into(), json::parse(r#"[{"id":"check:few","action":"action:take_work","min_samples":5,"max_success_delta":1000,"max_duration_delta":9}]"#).unwrap());
    }
    let r = scribe::calibration::run(&b, &p.doc, &inline, None).unwrap();
    assert!(text(&list(&r, "checks")[0], "reason").starts_with("too few outcomes"));
}

/// The studio runs a living run and a calibration for its forms, and reports a mistake in one of the new sections
/// with the path of the definition it is in.
#[test]
fn the_studio_runs_living_runs_and_calibrations_and_reports_mistakes_by_path() {
    use scribe::studio::StudioState;
    let mut studio = StudioState::new(Project::load(&example()).unwrap());
    let (status, report) = studio.handle("POST", "/api/living_run", r#"{"run_id":"run:watch"}"#);
    assert_eq!((status, report.get("failed")), (200, Some(&Value::Int(0))), "{}", json::encode(&report));
    let (status, report) = studio.handle("POST", "/api/calibration", r#"{"calibration_id":"calibration:work"}"#);
    assert_eq!((status, report.get("failed")), (200, Some(&Value::Int(0))), "{}", json::encode(&report));
    assert_eq!(studio.handle("POST", "/api/living_run", r#"{"run_id":"run:none"}"#).0, 400);

    // A collective for a group nobody is in: a warning on the collective, and the project still runs.
    let state = studio.state_json();
    let diagnostics = |s: &Value| -> Vec<(String, String)> { list(s, "diagnostics").iter().map(|d| (text(d, "severity").to_string(), text(d, "path").to_string())).collect() };
    assert!(!diagnostics(&state).iter().any(|(_, p)| p.starts_with("collectives/")), "{:?}", diagnostics(&state));
    let mut doc = studio.project.doc.clone();
    if let Value::Map(m) = &mut doc {
        m.insert("collectives".into(), json::parse(r#"[{"id":"collective:lost","group":"group:nobody","targets":{"believed":"trouble"},"assigns":"ordered_to"}]"#).unwrap());
    }
    // The studio saves the project it is given, so this test works on a copy of the example.
    let dir = std::env::temp_dir().join(format!("scribe_alife_studio_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(example().join("project.json"), dir.join("project.json")).unwrap();
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    assert_eq!(studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", doc)]))).0, 200);
    let state = studio.state_json();
    assert!(diagnostics(&state).contains(&("warning".to_string(), "collectives/collective:lost".to_string())), "{:?}", diagnostics(&state));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Headless and through the authoring interface give one report (SC-02.T3): `scribe run examples/alife run:watch
/// --json`, `scribe::living::run` on the same document and build, and the page's `POST /api/living_run` return the
/// same JSON.
#[test]
fn the_cli_and_the_studio_give_the_same_report_for_one_run() {
    use scribe::studio::StudioState;
    let (p, b) = project();
    let headless = json::encode(&living(&p, &b, "run:watch"));
    let mut studio = StudioState::new(p.clone());
    let (status, report) = studio.handle("POST", "/api/living_run", r#"{"run_id":"run:watch"}"#);
    assert_eq!(status, 200, "{report:?}");
    assert_eq!(json::encode(&report), headless, "the page's report is the headless one");
    let dir = example().to_string_lossy().into_owned();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(["run", &dir, "run:watch", "--json"]).output().unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(json::encode(&json::parse(&String::from_utf8_lossy(&out.stdout)).unwrap()), headless, "the CLI's report is the headless one");
}

/// Word of mouth through the whole runtime: the bystander promoted for seeing the brawl tells the captain over a
/// channel, the world delivers it a tick later, and the captain's actor believes it through the link's world-belief
/// sensor, at the confidence the channel carried and with the teller as its source.
#[test]
fn a_witness_passes_word_on_and_the_one_told_believes_it() {
    let (p, b) = project();
    let r = living(&p, &b, "run:rumour");
    assert_all_pass(&r);
    let events = |r: &Value, ty: &str| -> Vec<(i64, Value)> {
        list(r, "ticks").iter().flat_map(|t| list(t, "events").iter().filter(|e| text(e, "type") == ty).map(|e| (t.get("tick").and_then(Value::as_int).unwrap_or(0), e.clone())).collect::<Vec<_>>()).collect()
    };
    let (sent, arrived) = (events(&r, "information.transmitted"), events(&r, "information.delivered"));
    assert_eq!((sent.len(), arrived.len()), (1, 1));
    assert!(arrived[0].0 > sent[0].0, "the channel takes a tick: sent {} arrived {}", sent[0].0, arrived[0].0);
    let said = arrived[0].1.get("payload").unwrap();
    assert_eq!((text(said, "sender"), text(said, "recipient"), text(said, "predicate")), ("individual:dee", "individual:eve", "brawl_by"));
    assert_eq!(said.get("confidence"), Some(&Value::Int(720)), "sent at 900 over a channel that carries 800 in 1000");

    // The world delivered it; the captain's actor holds it because the world says the captain was told.
    let records = list(r.get("telemetry").unwrap(), "records").to_vec();
    assert!(records.iter().any(|x| text(x, "actor") == "agent:dee" && text(x, "action") == "action:tell" && x.get("ok") == Some(&Value::Bool(true))), "{records:?}");
}
