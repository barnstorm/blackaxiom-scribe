//! scribe new <dir> [--template NAME]     create a project
//! scribe validate <dir>                         compile and list diagnostics
//! scribe run <dir> [id] [--json]                 run world scenarios (EDICT), narrative trials (OMEN), actor runs (ANIMUS)
//! scribe export <dir>                           write the locked package set to dist/: each used module's package,
//!                                               the symbol file, the manifest and the lock of the imports
//! scribe bundle <dir> <file>                    write the project as one bundle of data for a host
//! scribe lock <dir>                             pin the project to its imports as they resolve now
//! scribe generate <dir> <design.json> [--out F] [--json]   propose content from a design, for review (nothing changes)
//! scribe generate <dir> --accept <proposal.json> [--only id,id]   accept a reviewed proposal, all of it or the changes named
//! scribe generate <dir> --reject <proposal.json>            reject it: the project is unchanged
//! scribe studio <dir> [--port N] [--template T] open the local web studio (creates the project if absent)
//! scribe catalog                                print the EDICT command and event catalog

use scribe::workspace::{list, pretty, text, Project, PROJECT_FILE};
use scribe::world::Severity;
use nexus::Value;
use std::path::Path;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn print_diagnostics(diagnostics: &[scribe::world::Diagnostic]) {
    for d in diagnostics {
        let sev = if d.severity == Severity::Error { "error" } else { "warning" };
        println!("{sev} [{}] {}: {}", d.source, d.path, d.message);
    }
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let dir = || args.get(1).filter(|a| !a.starts_with("--")).map(|s| Path::new(s).to_path_buf()).ok_or("missing project directory");
    match cmd {
        "new" => {
            let p = Project::create(&dir()?, &arg(&args, "--template").unwrap_or_else(|| "stock".into()))?;
            println!("created {}", p.dir.join(PROJECT_FILE).display());
            Ok(true)
        }
        "validate" => {
            let p = Project::load(&dir()?)?;
            let b = p.build();
            print_diagnostics(&b.diagnostics());
            if let Some(pkg) = b.world.as_ref().and_then(|w| w.package.as_ref()) {
                println!("world valid, package {}", pkg.package_hash());
            }
            if let Some(pkg) = b.narrative.as_ref().and_then(|n| n.package.as_ref()) {
                println!("narrative valid, package {}", pkg.package_hash);
            }
            if let Some(pkg) = b.actors.as_ref().and_then(|a| a.package.as_ref()) {
                println!("actors valid, package {}", pkg.package_hash());
            }
            if b.errors() > 0 {
                println!("{} error(s)", b.errors());
            }
            Ok(b.errors() == 0)
        }
        "bundle" => {
            // The project as one runnable bundle of data for a host (NEXUS's format and hash). A host is an implementor
            // of slots, never the reason for an export's shape: the per-module packages and the symbol file are the
            // exports a host composes itself; the bundle is them together. scribe bundle <dir> <file>.
            let p = Project::load(&dir()?)?;
            let out = args.get(2).filter(|a| !a.starts_with("--")).ok_or("missing output file (scribe bundle <project> <file>)")?;
            let b = p.build();
            if b.errors() > 0 {
                print_diagnostics(&b.diagnostics());
                return Err(format!("{} error(s) must be fixed before an export", b.errors()));
            }
            let bundle = scribe::bundle::export(&b, &p.doc, None)?;
            std::fs::write(out, nexus::json::encode(&bundle)).map_err(|e| format!("{out}: {e}"))?;
            println!("exported {out}, bundle {}", bundle.get("hash").and_then(Value::as_str).unwrap_or(""));
            Ok(true)
        }
        "lock" => {
            // Accepting what the imports resolve to now is an explicit act (AA-027): the lock beside the document is
            // written again, and what changed against the old one is listed.
            let p = Project::load(&dir()?)?;
            let result = scribe::imports::write_lock(&p.dir, &p.doc)?;
            for c in list(&result, "changed") {
                println!("changed {}: {} {} -> {} {}", text(c, "package"), text(c, "locked_version"), text(c, "locked_hash"), text(c, "found_version"), text(c, "found_hash"));
            }
            let lock = result.get("lock").cloned().unwrap_or(Value::Null);
            println!("locked {} package(s), lock {}", list(&lock, "packages").len(), text(&lock, "lockfile_hash"));
            Ok(true)
        }
        "generate" => {
            // Content from a design, in three acts the author takes separately: propose (review), accept, reject.
            use scribe::generate::{self, Decision, GenerationProposal};
            let mut p = Project::load(&dir()?)?;
            let read = |file: &str| -> Result<Value, String> {
                let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
                nexus::json::parse(&text).map_err(|e| format!("{file}: {}", e.message))
            };
            let (accept, reject) = (arg(&args, "--accept"), arg(&args, "--reject"));
            if let Some(file) = accept.as_ref().or(reject.as_ref()) {
                let proposal = GenerationProposal::from_value(&read(file)?).map_err(|e| format!("{file}: {e}"))?;
                let decision = match (&reject, arg(&args, "--only")) {
                    (Some(_), _) => Decision::Reject,
                    (None, Some(ids)) => Decision::Accept(ids.split(',').map(|i| i.trim().to_string()).filter(|i| !i.is_empty()).collect()),
                    (None, None) => Decision::AcceptAll,
                };
                let out = generate::apply_in(Some(&p.dir), &p.doc, &proposal, &decision).map_err(|r| generate::refusal_text(&r))?;
                if out.applied.is_empty() {
                    println!("rejected proposal {}: the project is unchanged", &proposal.id[..proposal.id.len().min(12)]);
                    return Ok(true);
                }
                p.doc = out.doc;
                p.save_doc()?;
                for id in &out.applied {
                    println!("accepted {id}");
                }
                for id in &out.left {
                    println!("left {id}");
                }
                print_diagnostics(&out.diagnostics);
                println!("accepted {} change(s) of proposal {}, left {}; saved {}", out.applied.len(), &proposal.id[..proposal.id.len().min(12)], out.left.len(), p.dir.join(PROJECT_FILE).display());
                return Ok(true);
            }
            let design = args.get(2).filter(|a| !a.starts_with("--")).ok_or("missing design file (scribe generate <project> <design.json>)")?;
            let proposal = generate::propose_in(Some(&p.dir), &p.doc, &read(design)?);
            if let Some(out) = arg(&args, "--out") {
                std::fs::write(&out, pretty(&proposal.to_value())).map_err(|e| format!("{out}: {e}"))?;
            }
            if args.iter().any(|a| a == "--json") {
                print!("{}", pretty(&proposal.to_value()));
            } else {
                println!("{}", proposal.review());
            }
            Ok(proposal.errors() == 0)
        }
        "run" => {
            let p = Project::load(&dir()?)?;
            let b = p.build();
            if b.errors() > 0 {
                print_diagnostics(&b.diagnostics());
                return Err(format!("{} error(s) must be fixed before a run", b.errors()));
            }
            // The runs read the document the modules were compiled from: the project's own with its imports in place.
            let p = Project { doc: b.composed.clone(), ..p };
            let wanted = args.get(2).filter(|a| !a.starts_with("--"));
            let json = args.iter().any(|a| a == "--json");
            let world_pkg = b.world.as_ref().and_then(|w| w.package.as_ref());
            let mut all = true;
            let mut ran = 0;
            for s in list(&p.doc, "scenarios").iter().filter(|s| wanted.map_or(true, |w| text(s, "id") == w)) {
                let Some(pkg) = world_pkg else { break };
                ran += 1;
                let report = scribe::world::run::run(pkg, &p.doc, s)?;
                let ok = report.get("ok").and_then(Value::as_bool).unwrap_or(false);
                all &= ok;
                if json {
                    print!("{}", pretty(&report));
                    continue;
                }
                println!("{} {} ({})", if ok { "PASS" } else { "FAIL" }, text(s, "id"), text(s, "label"));
                for t in list(&report, "ticks") {
                    for c in list(t, "commands") {
                        let met = c.get("expect_met").and_then(Value::as_bool).unwrap_or(true);
                        let why = if text(c, "message").is_empty() { String::new() } else { format!(" - {} {}", text(c, "code"), text(c, "message")) };
                        println!("  tick {} {} {}{why}{}", t.get("tick").and_then(Value::as_int).unwrap_or(0), text(c, "step_id"), text(c, "status"), if met { "" } else { "  (not as expected)" });
                    }
                    for r in list(t, "rules").iter().filter(|r| text(r, "outcome") != "condition_false") {
                        println!("    rule {} {} on {} {}", text(r, "rule_id"), text(r, "outcome"), text(r, "trigger_type"), text(r, "message"));
                    }
                    for c in list(t, "checks").iter().filter(|c| text(c, "result") != "pass") {
                        println!("    check {} {} {}", text(c, "id"), text(c, "result"), text(c, "message"));
                    }
                }
            }
            for r in list(&p.doc, "living_runs").iter().filter(|r| wanted.map_or(true, |w| text(r, "id") == w)) {
                ran += 1;
                let report = scribe::living::run(&b, &p.doc, r)?;
                let ok = report.get("failed").and_then(Value::as_int) == Some(0);
                all &= ok;
                if json {
                    print!("{}", pretty(&report));
                    continue;
                }
                println!("{} {} ({})", if ok { "PASS" } else { "FAIL" }, text(r, "id"), text(r, "label"));
                for e in list(&report, "expectations") {
                    let passed = e.get("passed").and_then(Value::as_bool).unwrap_or(false);
                    println!("  {} {} {}: observed {}", if passed { "ok  " } else { "FAIL" }, text(e, "id"), text(e, "label"), nexus::json::encode(e.get("observed").unwrap_or(&Value::Null)));
                    // Why it failed: the component and the condition, what was expected, and the causal references.
                    let Some(f) = e.get("failure") else { continue };
                    println!("       {}: {} (expected {})", text(f, "component"), text(f, "condition"), nexus::json::encode(f.get("expected").unwrap_or(&Value::Null)));
                    for r in list(f, "trace") {
                        let part = |k: &str, words: &str| r.get(k).and_then(Value::as_str).map_or(String::new(), |v| format!(" {words} {v}"));
                        let journal = r.get("journal").map_or(String::new(), |j| format!(" {} journal {} {}", text(j, "component"), text(j, "event"), text(j, "type")));
                        println!("       tick {}{}{}{}{journal}", r.get("tick").and_then(Value::as_int).unwrap_or(0), part("intent", "intent"), part("world_event", "world event"), part("occurrence", "occurrence"));
                    }
                }
            }
            for c in list(&p.doc, "calibrations").iter().filter(|c| wanted.map_or(true, |w| text(c, "id") == w)) {
                ran += 1;
                let report = scribe::calibration::run(&b, &p.doc, c, Some(&p.dir))?;
                let ok = report.get("failed").and_then(Value::as_int) == Some(0);
                all &= ok;
                if json {
                    print!("{}", pretty(&report));
                    continue;
                }
                println!(
                    "{} {} ({}): {} abstract and {} embodied outcomes",
                    if ok { "PASS" } else { "FAIL" },
                    text(c, "id"),
                    text(c, "label"),
                    report.get("abstract_records").and_then(Value::as_int).unwrap_or(0),
                    report.get("embodied_records").and_then(Value::as_int).unwrap_or(0)
                );
                for k in list(&report, "checks") {
                    let passed = k.get("passed").and_then(Value::as_bool).unwrap_or(false);
                    println!("  {} {} {}: {}", if passed { "ok  " } else { "FAIL" }, text(k, "id"), text(k, "action"), text(k, "reason"));
                    for f in list(k, "findings") {
                        let int = |key: &str| f.get(key).and_then(Value::as_int).unwrap_or(0);
                        println!("       {} abstract {} embodied {} (differs by {}, {} allowed)", text(f, "what"), int("abstract"), int("embodied"), int("delta"), int("allowed"));
                    }
                }
            }
            for t in list(&p.doc, "trials").iter().filter(|t| wanted.map_or(true, |w| text(t, "id") == w)) {
                let Some(pkg) = b.narrative.as_ref().and_then(|n| n.package.as_ref()) else { break };
                ran += 1;
                let report = scribe::narrative::run(pkg, &p.doc, t, world_pkg)?;
                if json {
                    print!("{}", pretty(&report));
                    continue;
                }
                let summary = report.get("summary").cloned().unwrap_or(Value::Null);
                println!("TRIAL {} ({}): graph {}", text(t, "id"), text(t, "label"), text(&summary, "instance_status"));
                for tick in list(&report, "ticks") {
                    for o in list(tick, "occurred") {
                        println!("  tick {} {} {} {}", tick.get("tick").and_then(Value::as_int).unwrap_or(0), text(o, "node"), text(o, "status"), text(o, "outcome"));
                    }
                }
            }
            for r in list(&p.doc, "actor_runs").iter().filter(|r| wanted.map_or(true, |w| text(r, "id") == w)) {
                let Some(pkg) = b.actors.as_ref().and_then(|a| a.package.as_ref()) else { break };
                ran += 1;
                let report = scribe::actors::run(pkg, &p.doc, r, world_pkg)?;
                if json {
                    print!("{}", pretty(&report));
                    continue;
                }
                println!("ACTORS {} ({})", text(r, "id"), text(r, "label"));
                for tick in list(&report, "ticks") {
                    let n = tick.get("tick").and_then(Value::as_int).unwrap_or(0);
                    for a in list(tick, "actors") {
                        for e in list(a, "events") {
                            let detail = match text(e, "kind") {
                                "goal" => format!("goal {}", text(e, "goal")),
                                "plan" => format!("plan {}", list(e, "steps").iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" > ")),
                                kind => format!("{kind} {} {}", text(e, "action"), text(e, "reason")),
                            };
                            println!("  tick {n} {} {detail}", text(a, "id"));
                        }
                    }
                    for w in list(tick, "world") {
                        println!("    world {} {} {}", text(w, "command"), text(w, "status"), text(w, "message"));
                    }
                }
            }
            if ran == 0 {
                return Err("no matching scenario, living run, calibration, trial or actors run".into());
            }
            Ok(all)
        }
        "export" => {
            let p = Project::load(&dir()?)?;
            for f in scribe::export(&p.dir, &p.doc)? {
                println!("wrote {}", f.display());
            }
            Ok(true)
        }
        "studio" => {
            let d = dir()?;
            let project = if d.join(PROJECT_FILE).exists() {
                Project::load(&d)?
            } else {
                Project::create(&d, &arg(&args, "--template").unwrap_or_else(|| "stock".into()))?
            };
            let port = arg(&args, "--port").and_then(|p| p.parse().ok()).unwrap_or(7879);
            scribe::studio::serve(port, project, arg(&args, "--ui"))?;
            Ok(true)
        }
        "catalog" => {
            print!("{}", pretty(&edict::schema::catalog()));
            Ok(true)
        }
        _ => {
            println!("usage: scribe new|validate|run|export|bundle|lock|generate|studio <dir> ...  |  scribe catalog");
            Ok(false)
        }
    }
}

fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    }
}
