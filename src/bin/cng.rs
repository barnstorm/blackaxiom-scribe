//! Headless SCRIBE `cng` CLI (spec 25, S-27).
//! Exit codes: 0 = success, 1 = validation/assertion failure, 2 = invalid args, 3 = incomplete/infra.

use nexus::json;
use scribe::{templates, AuthoringProject, Compiler, PortablePackage, SchemaRegistry};
use std::path::Path;

/// What `cng validate|compile|analyze` compile: a built-in template by name, or a studio project by its folder
/// (SCRIBE 25: `cng validate <project>`), its narrative read as the studio does.
fn project_of(name: &str) -> Result<AuthoringProject, (i32, String)> {
    if Path::new(name).join(scribe::workspace::PROJECT_FILE).exists() {
        let p = scribe::workspace::Project::load(Path::new(name)).map_err(|e| (2, e))?;
        return Ok(scribe::project_of(&p.doc).map_err(|e| (2, e))?);
    }
    templates::by_name(name).ok_or((2, format!("unknown template or project {name:?} (templates: {})", scribe::workspace::TEMPLATES.join(", "))))
}

/// The commands of SCRIBE 25 that are not built: what stands in for each, and where the deferral stands.
const NOT_BUILT: &[(&str, &str)] = &[
    ("batch", "batch simulation and coverage (SCRIBE 23) is not built (D3 (a); its release scope is BA-CAR-002 SC-R03.T5, awaiting the owner). One run is `scribe run <project> <run>`; a calibration over seeds is a `calibrations` entry of the project."),
    ("test", "`scribe run <project> [run|scenario|trial]` runs a project's scenarios, trials, actors runs and living runs, and exits 1 when an expectation fails."),
    ("replay", "replay of a recorded run is `scribe inspect <record>` (history, state, compare, branch)."),
    ("migrate", "schema migration (SCRIBE 24, S-28) is not built; a project of another format version is refused when it is opened."),
    ("studio", "the studio is `scribe studio <project-dir> [--template NAME] [--port N]`."),
];

fn run() -> Result<(), (i32, String)> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    // A command that is named and not built is refused with what stands in for it, never a silent success.
    if let Some((_, instead)) = NOT_BUILT.iter().find(|(c, _)| *c == cmd) {
        return Err((2, format!("cng {cmd}: {instead}")));
    }
    match cmd {
        "validate" => {
            let proj = project_of(args.get(1).map(String::as_str).unwrap_or("inquiry"))?;
            let res = Compiler::compile(&proj, &SchemaRegistry::reference_default());
            if let Some(pkg) = res.package {
                println!("{{\"valid\":true,\"package_hash\":\"{}\"}}", pkg.package_hash);
                Ok(())
            } else {
                for d in &res.diagnostics {
                    println!("{} [{}] {}: {}", d.severity, d.code, d.definition_id, d.message);
                }
                Err((1, format!("validation failed: {} diagnostics", res.diagnostics.len())))
            }
        }
        "compile" => {
            let out = args.get(2).ok_or((2, "usage: cng compile <template|project> <out.cngb>".into()))?;
            let proj = project_of(args.get(1).map(String::as_str).unwrap_or("inquiry"))?;
            let res = Compiler::compile(&proj, &SchemaRegistry::reference_default());
            let pkg = res.package.ok_or((1, "compilation failed".into()))?;
            std::fs::write(out, pkg.encode_binary()).map_err(|e| (3, e.to_string()))?;
            println!("{{\"compiled\":true,\"out\":\"{out}\",\"package_hash\":\"{}\"}}", pkg.package_hash);
            Ok(())
        }
        "inspect" => {
            let path = args.get(1).ok_or((2, "usage: cng inspect <pkg.cngb>".into()))?;
            let bytes = std::fs::read(path).map_err(|e| (3, e.to_string()))?;
            let pkg = PortablePackage::decode_binary(&bytes).map_err(|e| (1, e.message))?;
            println!("{}", json::encode(&pkg.to_value()));
            Ok(())
        }
        "diff" => {
            let a = args.get(1).ok_or((2, "usage: cng diff <a.cngb> <b.cngb>".into()))?;
            let b = args.get(2).ok_or((2, "usage: cng diff <a.cngb> <b.cngb>".into()))?;
            let pa = PortablePackage::decode_binary(&std::fs::read(a).map_err(|e| (3, e.to_string()))?).map_err(|e| (1, e.message))?;
            let pb = PortablePackage::decode_binary(&std::fs::read(b).map_err(|e| (3, e.to_string()))?).map_err(|e| (1, e.message))?;
            println!("{{\"same\":{},\"hash_a\":\"{}\",\"hash_b\":\"{}\"}}", pa.package_hash == pb.package_hash, pa.package_hash, pb.package_hash);
            Ok(())
        }
        "analyze" => {
            let graph = args.get(2).map(String::as_str).unwrap_or("example:inquiry");
            let target = args.get(3).map(String::as_str).unwrap_or("example:close_inquiry");
            let proj = project_of(args.get(1).map(String::as_str).unwrap_or("inquiry"))?;
            let pkg = Compiler::compile(&proj, &SchemaRegistry::reference_default()).package.ok_or((1, "compile failed".into()))?;
            let rep = scribe::DebugAdapter::analyze_reachability(&pkg, graph, target, 1000).map_err(|e| (1, e.message))?;
            println!("{{\"target\":\"{}\",\"classification\":\"{:?}\",\"states\":{}}}", rep.target_node, rep.classification, rep.states_explored);
            Ok(())
        }
        _ => {
            println!("usage: cng validate|compile|analyze <template|project> [...] | inspect <pkg.cngb> | diff <a.cngb> <b.cngb>");
            println!("not built (each refused with what stands in for it): {}", NOT_BUILT.iter().map(|(c, _)| *c).filter(|c| *c != "studio").collect::<Vec<_>>().join(", "));
            if cmd.is_empty() {
                Ok(())
            } else {
                Err((2, format!("cng {cmd}: no such command")))
            }
        }
    }
}

fn main() {
    if let Err((code, msg)) = run() {
        eprintln!("error: {msg}");
        std::process::exit(code);
    }
}
