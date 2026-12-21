//! scribe new <dir> [--template NAME]     create a project
//! scribe validate <dir>                         compile and list diagnostics
//! scribe run <dir> [id] [--json]                 run world scenarios (EDICT), narrative trials (OMEN), actor runs (ANIMUS)
//! scribe export <dir>                           write the locked package set to dist/: each used module's package,
//!                                               the symbol file, the manifest and the lock of the imports
//! scribe bundle <dir> <file>                    write the project as one bundle of data for a host
//! scribe lock <dir>                             pin the project to its imports as they resolve now
//! scribe run <dir> <living run> --record <file> [--seed N] [--checkpoint-every N]   run it and keep the record of it
//! scribe inspect <record> [summary|checkpoints] [--json]      what a recorded run holds
//! scribe inspect <record> history [--component c,c] [--type t,t] [--entity E] [--actor A] [--from N] [--to N]
//!                                 [--intent I] [--occurrence O] [--graph G] [--correlation C] [--json]
//! scribe inspect <record> state --tick N [--attribute entity=key] [--fact subject=predicate] [--balance entity=resource]
//!                                 [--goal actor] [--plan actor] [--belief actor=fact] [--development graph] [--json]
//! scribe inspect <record> trend <one of the state queries> [--from N] [--to N] [--json]
//! scribe inspect <record> lineage --event ID | --seq N [--json]
//! scribe inspect <record> developments [--tick N] [--json]
//! scribe inspect <record> compare <other record> [--json]     the first difference of two recorded runs (exit 1 if any)
//! scribe inspect <record> branch --tick N --out <file> [--until N] [--steps steps.json]   a separate session from a checkpoint
//! scribe generate <dir> <design.json> [--out F] [--json]   propose content from a design, for review (nothing changes)
//! scribe generate <dir> --accept <proposal.json> [--only id,id]   accept a reviewed proposal, all of it or the changes named
//! scribe generate <dir> --reject <proposal.json>            reject it: the project is unchanged
//! scribe studio <dir> [--port N] [--template T] open the local web studio (creates the project if absent)
//! scribe sigil mark <dir> <id> [--label L]                          declare a plain mark (SIGIL)
//! scribe sigil register <dir> <instance> <namespace> <local> [--scope S] [--label L]   register a reference
//! scribe sigil retire|reinstate <dir> <instance> <namespace> <local>
//! scribe sigil attach|detach <dir> <instance> <namespace> <local> <kind> <symbol> [--scope S]
//! scribe sigil labels <dir> <instance> <namespace> <local> [--json]       the symbols on a reference
//! scribe sigil find <dir> <kind> <symbol> [--json]                        the references carrying a symbol
//! scribe sigil validate <dir> [--json]                                    the catalog's own diagnostics
//! scribe sigil export <dir>                                               write dist/ (sigil.json among the files)
//! scribe sigil read <file>                                                reopen and validate an exported catalog
//! scribe catalog                                print the EDICT command and event catalog

use scribe::workspace::{list, pretty, text, Project, PROJECT_FILE};
use nexus::Value;
use std::path::Path;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// Each diagnostic as one line: where in `project.json` (line and column), its severity, code, path and message.
fn print_diagnostics(diagnostics: &[scribe::world::Diagnostic]) {
    for d in diagnostics {
        println!("{}", d.render());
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
        // `scribe validate <dir> [--json]`: every diagnostic with its code, its field and its place in project.json
        // (SCRIBE 18). Without --json one line each; with it, the same as data: {ok, errors, warnings, diagnostics,
        // modules}. Exit 0 with no error, 1 with one.
        "validate" => {
            let p = Project::load(&dir()?)?;
            let b = p.build();
            let diagnostics = b.diagnostics();
            if args.iter().any(|a| a == "--json") {
                let module = |compiled: bool, hash: Option<String>| Value::map([("compiled", compiled.into()), ("package_hash", hash.map_or(Value::Null, |h| h.as_str().into()))]);
                let world = b.world.as_ref().and_then(|w| w.package.as_ref());
                let narrative = b.narrative.as_ref().and_then(|n| n.package.as_ref());
                let actors = b.actors.as_ref().and_then(|a| a.package.as_ref());
                print!(
                    "{}",
                    pretty(&Value::map([
                        ("ok", (b.errors() == 0).into()),
                        ("errors", (b.errors() as i64).into()),
                        ("warnings", ((diagnostics.len() - b.errors()) as i64).into()),
                        ("diagnostics", Value::List(diagnostics.iter().map(|d| d.to_value()).collect())),
                        ("modules", Value::map([
                            ("world", module(world.is_some(), world.map(|p| p.package_hash().to_string()))),
                            ("narrative", module(narrative.is_some(), narrative.map(|p| p.package_hash.clone()))),
                            ("actors", module(actors.is_some(), actors.map(|p| p.package_hash().to_string()))),
                        ])),
                    ]))
                );
            } else {
                print_diagnostics(&diagnostics);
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
        "inspect" => {
            // A recorded run, read: nothing here writes the record. A branch is written to a file of its own.
            use scribe::inspect;
            let file = args.get(1).filter(|a| !a.starts_with("--")).ok_or("missing record file (scribe inspect <record> [view])")?;
            let read = |file: &str| -> Result<Value, String> {
                let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
                nexus::json::parse(&text).map_err(|e| format!("{file}: {}", e.message))
            };
            let record = read(file)?;
            let verb = args.get(2).filter(|a| !a.starts_with("--")).map(String::as_str).unwrap_or("summary");
            let json = args.iter().any(|a| a == "--json");
            let refuse = |r: Value| inspect::refusal_text(&r);
            let number = |flag: &str| -> Result<Option<i64>, String> { arg(&args, flag).map(|n| n.parse::<i64>().map_err(|_| format!("{flag} takes a whole number, not {n:?}"))).transpose() };
            // Every value given for a flag that may be given more than once.
            let every = |flag: &str| -> Vec<String> { args.iter().enumerate().filter(|(_, a)| *a == flag).filter_map(|(i, _)| args.get(i + 1).cloned()).collect() };
            let mut given: std::collections::BTreeMap<nexus::Text, Value> = std::collections::BTreeMap::new();
            for key in ["tick", "from", "to", "seq"] {
                if let Some(n) = number(&format!("--{key}"))? {
                    given.insert(key.into(), n.into());
                }
            }
            if let Some(id) = arg(&args, "--event") {
                given.insert("event".into(), id.as_str().into());
            }
            // The state queries, as an expectation names each: `--attribute store:1=guarded`.
            let mut queries = Vec::new();
            for (flag, first, second) in [("attribute", "entity", "key"), ("fact", "subject", "predicate"), ("balance", "entity", "resource"), ("goal", "actor", ""), ("plan", "actor", ""), ("belief", "actor", "fact"), ("development", "graph", "")] {
                for v in every(&format!("--{flag}")) {
                    let (a, b) = match (second, v.split_once('=')) {
                        ("", _) => (v.as_str(), ""),
                        (_, Some((a, b))) => (a, b),
                        (_, None) => return Err(format!("--{flag} takes {first}={second}, not {v:?}")),
                    };
                    let mut q = vec![("kind", Value::from(flag)), (first, a.into())];
                    if !second.is_empty() {
                        q.push((second, b.into()));
                    }
                    queries.push(Value::map(q));
                }
            }
            if verb == "trend" {
                if queries.len() != 1 {
                    return Err(format!("a trend follows one query; {} were given (--attribute entity=key, --fact subject=predicate, --balance entity=resource, --goal actor, ...)", queries.len()));
                }
                given.insert("query".into(), queries.remove(0));
                // A trend's range is its own: from and to are already read.
            }
            given.insert("queries".into(), Value::List(queries));
            if verb == "history" {
                let mut filter = std::collections::BTreeMap::new();
                for key in ["component", "type"] {
                    if let Some(v) = arg(&args, &format!("--{key}")) {
                        let l: Vec<Value> = v.split(',').map(|x| x.trim().into()).collect();
                        filter.insert(key.into(), if l.len() == 1 { l[0].clone() } else { Value::List(l) });
                    }
                }
                for key in ["entity", "actor", "intent", "occurrence", "graph", "correlation"] {
                    if let Some(v) = arg(&args, &format!("--{key}")) {
                        filter.insert(key.into(), v.as_str().into());
                    }
                }
                for key in ["from", "to"] {
                    if let Some(n) = given.remove(key) {
                        filter.insert(key.into(), n);
                    }
                }
                given.insert("filter".into(), Value::Map(filter.into()));
            }
            let show = |name: &str, v: &Value| {
                if json {
                    print!("{}", pretty(v));
                } else {
                    println!("{}", inspect::render(name, v));
                }
            };
            match verb {
                "compare" => {
                    let other = args.get(3).filter(|a| !a.starts_with("--")).ok_or("missing the other record (scribe inspect <record> compare <other record>)")?;
                    let found = inspect::compare(&record, &read(other)?).map_err(refuse)?;
                    show("compare", &found);
                    Ok(found.get("identical") == Some(&Value::Bool(true)))
                }
                "branch" => {
                    let tick = number("--tick")?.ok_or("a branch starts from a checkpoint: name its tick (--tick N)")?;
                    let out = arg(&args, "--out").ok_or("a branch is a record of its own: name the file to write it to (--out <file>)")?;
                    // The original is not written: not by the branch, and not by naming it as the branch's file.
                    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(file), std::fs::canonicalize(&out)) {
                        if a == b {
                            return Err(format!("--out names the record itself ({file}): a branch is written to a file of its own and the original is left as it is"));
                        }
                    }
                    let mut changes = std::collections::BTreeMap::new();
                    if let Some(n) = number("--until")? {
                        changes.insert("until".into(), Value::Int(n));
                    }
                    if let Some(steps) = arg(&args, "--steps") {
                        changes.insert("steps".into(), read(&steps)?);
                    }
                    let branch = inspect::branch(&record, tick, &Value::Map(changes.into())).map_err(refuse)?;
                    std::fs::write(&out, nexus::json::encode(&branch)).map_err(|e| format!("{out}: {e}"))?;
                    let summary = inspect::summary(&branch).map_err(refuse)?;
                    if json {
                        print!("{}", pretty(&summary));
                    } else {
                        println!("{}", inspect::render("summary", &summary));
                        println!("saved {out}; {file} is as it was");
                    }
                    Ok(true)
                }
                view => {
                    let found = inspect::view(&record, view, &Value::Map(given.into())).map_err(refuse)?;
                    show(view, &found);
                    Ok(true)
                }
            }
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
            // A run can be kept: `--record <file>` writes the record of the one living run named (`scribe inspect`
            // reads it).
            let record_to = arg(&args, "--record");
            if record_to.is_some() && list(&p.doc, "living_runs").iter().filter(|r| wanted.map_or(false, |w| text(r, "id") == w)).count() != 1 {
                return Err("--record keeps the record of one living run: name it (scribe run <project> <living run> --record <file>)".into());
            }
            for r in list(&p.doc, "living_runs").iter().filter(|r| wanted.map_or(true, |w| text(r, "id") == w)) {
                ran += 1;
                let report = match &record_to {
                    None => scribe::living::run(&b, &p.doc, r)?,
                    Some(file) => {
                        let mut options = std::collections::BTreeMap::new();
                        for (flag, key) in [("--seed", "seed"), ("--checkpoint-every", "checkpoint_every")] {
                            if let Some(n) = arg(&args, flag) {
                                options.insert(key.into(), Value::Int(n.parse::<i64>().map_err(|_| format!("{flag} takes a whole number, not {n:?}"))?));
                            }
                        }
                        let record = scribe::living::record(&b, &p.doc, r, &Value::Map(options.into()))?;
                        std::fs::write(file, nexus::json::encode(&record)).map_err(|e| format!("{file}: {e}"))?;
                        if !json {
                            println!("recorded {} as {} in {file}", text(r, "id"), &text(&record, "id")[..12]);
                        }
                        record.get("report").cloned().unwrap_or(Value::Null)
                    }
                };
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
                let summary = report.get("summary").cloned().unwrap_or(Value::Null);
                // A trial with expectations passes or fails by them; one without has nothing to fail.
                let ok = text(&summary, "verdict") != "failed";
                all &= ok;
                if json {
                    print!("{}", pretty(&report));
                    continue;
                }
                println!("{} TRIAL {} ({}): graph {}", if ok { "PASS" } else { "FAIL" }, text(t, "id"), text(t, "label"), text(&summary, "instance_status"));
                for e in list(&report, "expectations") {
                    let passed = e.get("passed").and_then(Value::as_bool).unwrap_or(false);
                    let what = ["node", "role", "proposition", "obligation", "status"].iter().map(|k| text(e, k)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
                    println!("  {} {} {}: {}", if passed { "ok  " } else { "FAIL" }, text(e, "op"), what, text(e, "found"));
                }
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
        "sigil" => {
            // The project's semantic marks and associations (SIGIL S08): author, inspect, validate and export from
            // the command line; the studio's Catalog panel does the same through one endpoint. Every edit is one
            // operation on project.json, refused whole when it is not valid against the project as it stands.
            use scribe::catalog;
            let sub = args.get(1).map(String::as_str).unwrap_or("");
            let dir = || args.get(2).filter(|a| !a.starts_with("--")).map(|s| Path::new(s).to_path_buf()).ok_or("missing project directory");
            let word = |i: usize, what: &str| -> Result<String, String> {
                args.get(i).filter(|a| !a.starts_with("--")).cloned().ok_or(format!("missing {what}"))
            };
            let triple = || -> Result<(String, String, String), String> { Ok((word(3, "instance id")?, word(4, "namespace")?, word(5, "local id")?)) };
            let json_out = args.iter().any(|a| a == "--json");
            let apply_edit = |op: catalog::Edit| -> Result<bool, String> {
                let dir = dir()?;
                let mut p = Project::load(&dir)?;
                let before = pretty(&p.doc);
                let doc = catalog::apply(Some(&p.dir), &p.doc, &op).map_err(|r| catalog::refusal_text(&r))?;
                if pretty(&doc) == before {
                    return Ok(false);
                }
                p.doc = doc;
                p.save_doc()?;
                Ok(true)
            };
            match sub {
                "mark" => {
                    let id = word(3, "mark id (namespace:name)")?;
                    let label = arg(&args, "--label").unwrap_or_default();
                    if apply_edit(catalog::Edit::Mark { id: id.clone(), label })? {
                        println!("declared mark {id}");
                    } else {
                        println!("the mark {id} is already declared");
                    }
                    Ok(true)
                }
                "unmark" => {
                    let id = word(3, "mark id")?;
                    if apply_edit(catalog::Edit::Unmark { id: id.clone() })? {
                        println!("removed mark {id} and the associations that used it");
                    } else {
                        println!("the mark {id} is not declared");
                    }
                    Ok(true)
                }
                "register" => {
                    let (instance_id, namespace, local_id) = triple()?;
                    let scope = arg(&args, "--scope");
                    let label = arg(&args, "--label").unwrap_or_default();
                    if apply_edit(catalog::Edit::Register { instance_id: instance_id.clone(), namespace: namespace.clone(), local_id: local_id.clone(), scope, label })? {
                        println!("registered {instance_id}/{namespace}:{local_id}");
                    } else {
                        println!("{instance_id}/{namespace}:{local_id} is already registered");
                    }
                    Ok(true)
                }
                "retire" | "reinstate" => {
                    let (instance_id, namespace, local_id) = triple()?;
                    let retiring = sub == "retire";
                    let op = if retiring {
                        catalog::Edit::Retire { instance_id: instance_id.clone(), namespace: namespace.clone(), local_id: local_id.clone() }
                    } else {
                        catalog::Edit::Reinstate { instance_id: instance_id.clone(), namespace: namespace.clone(), local_id: local_id.clone() }
                    };
                    if apply_edit(op)? {
                        println!("{} {instance_id}/{namespace}:{local_id}", if retiring { "retired" } else { "reinstated" });
                    } else {
                        println!("{instance_id}/{namespace}:{local_id} was already {}", if retiring { "retired" } else { "active" });
                    }
                    Ok(true)
                }
                "attach" | "detach" => {
                    let (instance_id, namespace, local_id) = triple()?;
                    let kind = word(6, "symbol kind (for example mark)")?;
                    let symbol = word(7, "symbol id")?;
                    let scope = arg(&args, "--scope");
                    let attaching = sub == "attach";
                    let op = if attaching {
                        catalog::Edit::Attach { instance_id: instance_id.clone(), namespace: namespace.clone(), local_id: local_id.clone(), kind: kind.clone(), symbol: symbol.clone(), scope }
                    } else {
                        catalog::Edit::Detach { instance_id: instance_id.clone(), namespace: namespace.clone(), local_id: local_id.clone(), kind: kind.clone(), symbol: symbol.clone(), scope }
                    };
                    if apply_edit(op)? {
                        println!("{} the {kind} {symbol} {instance_id}/{namespace}:{local_id}", if attaching { "attached" } else { "detached" });
                    } else {
                        println!("already so: nothing changed");
                    }
                    Ok(true)
                }
                "labels" => {
                    let p = Project::load(&dir()?)?;
                    let (instance_id, namespace, local_id) = triple()?;
                    let b = p.build();
                    let Some(c) = b.catalog.as_ref() else { return Err("this project declares no marks, references or associations".into()) };
                    let found = c.labels((&instance_id, &namespace, &local_id));
                    if json_out {
                        print!(
                            "{}",
                            pretty(&Value::map([(
                                "labels",
                                Value::List(found.iter().map(|(k, id)| Value::map([("kind", k.as_str().into()), ("id", id.as_str().into())])).collect()),
                            )]))
                        );
                    } else {
                        for (k, id) in &found {
                            println!("{} {}", k.as_str(), id);
                        }
                        if found.is_empty() {
                            println!("(no symbols: the reference is unknown, retired or unmarked)");
                        }
                    }
                    Ok(true)
                }
                "find" => {
                    let p = Project::load(&dir()?)?;
                    let kind = word(3, "symbol kind (for example mark)")?;
                    let symbol = word(4, "symbol id")?;
                    let kind = nexus::SymbolKind::parse(&kind).ok_or_else(|| format!("unknown symbol kind {kind:?}"))?;
                    let b = p.build();
                    let Some(c) = b.catalog.as_ref() else { return Err("this project declares no marks, references or associations".into()) };
                    let found = c.find(kind, &symbol);
                    if json_out {
                        print!("{}", pretty(&Value::map([("references", Value::List(found.iter().map(|r| r.to_value()).collect()))])));
                    } else {
                        for r in &found {
                            println!("{}  (scope {})", r.name(), r.scope);
                        }
                        if found.is_empty() {
                            println!("(no references carry the {} {})", kind.as_str(), symbol);
                        }
                    }
                    Ok(true)
                }
                "validate" => {
                    let p = Project::load(&dir()?)?;
                    let b = p.build();
                    let Some(c) = b.catalog.as_ref() else {
                        println!("no catalog: the project declares no marks, references or associations");
                        return Ok(true);
                    };
                    for d in &c.diagnostics {
                        println!("{}", d.render());
                    }
                    let errors = c.diagnostics.iter().filter(|d| d.severity == scribe::world::Severity::Error).count();
                    if json_out {
                        print!(
                            "{}",
                            pretty(&Value::map([
                                ("ok", (errors == 0).into()),
                                ("errors", (errors as i64).into()),
                                ("diagnostics", Value::List(c.diagnostics.iter().map(|d| d.to_value()).collect())),
                                ("counts", Value::map([
                                    ("marks", (c.marks.len() as i64).into()),
                                    ("references", (c.references.len() as i64).into()),
                                    ("associations", (c.associations.len() as i64).into()),
                                    ("private_scopes", (c.private_scopes.len() as i64).into()),
                                ])),
                            ]))
                        );
                    } else if errors == 0 {
                        println!(
                            "the catalog is valid: {} mark(s), {} reference(s), {} association(s), {} private scope(s)",
                            c.marks.len(),
                            c.references.len(),
                            c.associations.len(),
                            c.private_scopes.len()
                        );
                    } else {
                        println!("{} error(s)", errors);
                    }
                    Ok(errors == 0)
                }
                "export" => {
                    let p = Project::load(&dir()?)?;
                    for f in scribe::export(&p.dir, &p.doc)? {
                        println!("wrote {}", f.display());
                    }
                    Ok(true)
                }
                "read" => {
                    let file = args.get(2).filter(|a| !a.starts_with("--")).ok_or("missing catalog file (scribe sigil read <file>)")?;
                    let raw = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
                    let v = nexus::json::parse(&raw).map_err(|e| format!("{file}: {}", e.message))?;
                    match catalog::read_file(&v) {
                        Ok(read) => {
                            if json_out {
                                print!(
                                    "{}",
                                    pretty(&Value::map([
                                        ("ok", true.into()),
                                        ("marks", (read.catalog.marks.len() as i64).into()),
                                        ("references", (read.catalog.references.len() as i64).into()),
                                        ("associations", (read.catalog.associations.len() as i64).into()),
                                        ("imports", (read.imports.len() as i64).into()),
                                    ]))
                                );
                            } else {
                                println!(
                                    "valid: {} mark(s), {} reference(s), {} association(s), {} import(s)",
                                    read.catalog.marks.len(),
                                    read.catalog.references.len(),
                                    read.catalog.associations.len(),
                                    read.imports.len()
                                );
                            }
                            Ok(true)
                        }
                        Err(problems) => {
                            for problem in &problems {
                                println!("{problem}");
                            }
                            Err(format!("{} problem(s) in {file}", problems.len()))
                        }
                    }
                }
                _ => {
                    println!("usage: scribe sigil <mark|unmark|register|retire|reinstate|attach|detach|labels|find|validate|export> <dir> ...  |  scribe sigil read <file>");
                    Ok(false)
                }
            }
        }
        "catalog" => {
            print!("{}", pretty(&edict::schema::catalog()));
            Ok(true)
        }
        _ => {
            println!("usage: scribe new|validate|run|inspect|export|bundle|lock|generate|studio|sigil <dir> ...  |  scribe catalog");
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
