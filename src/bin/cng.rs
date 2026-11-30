//! Headless SCRIBE `cng` CLI (spec 25, S-27).
//! Exit codes: 0 = success, 1 = validation/assertion failure, 2 = invalid args, 3 = incomplete/infra.

use nexus::json;
use scribe::{templates, Compiler, PortablePackage, SchemaRegistry};

fn run() -> Result<(), (i32, String)> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    match cmd {
        "validate" => {
            let tmpl = args.get(1).map(String::as_str).unwrap_or("inquiry");
            let proj = templates::by_name(tmpl).ok_or((2, format!("unknown template {tmpl}")))?;
            let res = Compiler::compile(&proj, &SchemaRegistry::reference_default());
            if let Some(pkg) = res.package {
                println!("{{\"valid\":true,\"package_hash\":\"{}\"}}", pkg.package_hash);
                Ok(())
            } else {
                Err((1, format!("validation failed: {} diagnostics", res.diagnostics.len())))
            }
        }
        "compile" => {
            let tmpl = args.get(1).map(String::as_str).unwrap_or("inquiry");
            let out = args.get(2).ok_or((2, "usage: cng compile <template> <out.cngb>".into()))?;
            let proj = templates::by_name(tmpl).ok_or((2, format!("unknown template {tmpl}")))?;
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
            let tmpl = args.get(1).map(String::as_str).unwrap_or("inquiry");
            let graph = args.get(2).map(String::as_str).unwrap_or("example:inquiry");
            let target = args.get(3).map(String::as_str).unwrap_or("example:close_inquiry");
            let proj = templates::by_name(tmpl).ok_or((2, format!("unknown template {tmpl}")))?;
            let pkg = Compiler::compile(&proj, &SchemaRegistry::reference_default()).package.ok_or((1, "compile failed".into()))?;
            let rep = scribe::DebugAdapter::analyze_reachability(&pkg, graph, target, 1000).map_err(|e| (1, e.message))?;
            println!("{{\"target\":\"{}\",\"classification\":\"{:?}\",\"states\":{}}}", rep.target_node, rep.classification, rep.states_explored);
            Ok(())
        }
        "studio" => {
            let port: u16 = args
                .iter()
                .position(|a| a == "--port")
                .and_then(|i| args.get(i + 1))
                .and_then(|p| p.parse().ok())
                .unwrap_or(7878);
            let tmpl = args
                .iter()
                .position(|a| a == "--template")
                .and_then(|i| args.get(i + 1))
                .map(String::as_str)
                .unwrap_or("settlement");
            scribe::studio::serve(port, tmpl).map_err(|e| (3, e))?;
            Ok(())
        }
        _ => {
            println!("usage: cng studio [--port 7878] [--template settlement] | validate | compile | inspect | diff | analyze");
            Ok(())
        }
    }
}

fn main() {
    if let Err((code, msg)) = run() {
        eprintln!("error: {msg}");
        std::process::exit(code);
    }
}
