//! Local HTTP Studio server for SCRIBE (`cng studio`) — multi-workspace Option A UI
//! backed directly by `AuthoringProject`, `Compiler`, `OmenDomain`, and `DebugAdapter`.

use crate::analysis::DebugAdapter;
use crate::compiler::{Compiler, SchemaRegistry};
use crate::project::AuthoringProject;
use crate::templates;
use nexus::{json, Value};
use omen::domain::{DomainConfig, OmenDomain};
use omen::provider::{ReferenceNarrativeWorld, WorldView};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

const STUDIO_HTML: &str = include_str!("studio_ui.html");

pub struct StudioState {
    pub project: AuthoringProject,
    pub registry: SchemaRegistry,
}

impl StudioState {
    pub fn new(template_name: &str) -> Self {
        let project = templates::by_name(template_name).unwrap_or_else(templates::settlement_project);
        let mut registry = SchemaRegistry::reference_default();
        registry.event_types.insert("sim:food_shortage".into());
        registry.event_types.insert("resource.produced".into());
        registry.event_types.insert("resource.transferred".into());
        StudioState { project, registry }
    }

    pub fn state_json(&self) -> Value {
        let comp = Compiler::compile(&self.project, &self.registry);
        let pkg_hash = comp.package.as_ref().map_or(Value::Null, |p| p.package_hash.as_str().into());
        let diags: Vec<Value> = comp
            .diagnostics
            .iter()
            .map(|d| {
                Value::map([
                    ("severity", d.severity.as_str().into()),
                    ("code", d.code.as_str().into()),
                    ("definition_id", d.definition_id.as_str().into()),
                    ("message", d.message.as_str().into()),
                ])
            })
            .collect();
        let graphs: BTreeMap<String, Value> = self
            .project
            .documents
            .iter()
            .filter(|(_, d)| d.kind == "graph")
            .map(|(k, d)| (k.clone(), d.body.clone()))
            .collect();
        let layout: BTreeMap<String, Value> = self
            .project
            .layout
            .node_positions
            .iter()
            .map(|(k, (x, y))| (k.clone(), Value::List(vec![(*x).into(), (*y).into()])))
            .collect();
        let symbols = Value::map([
            ("capabilities", Value::List(self.registry.capabilities.iter().map(|s| s.as_str().into()).collect())),
            ("resources", Value::List(self.registry.resource_types.iter().map(|s| s.as_str().into()).collect())),
            ("events", Value::List(self.registry.event_types.iter().map(|s| s.as_str().into()).collect())),
            ("entities", Value::List(self.registry.entity_types.iter().map(|s| s.as_str().into()).collect())),
        ]);
        Value::map([
            ("semantic_hash", self.project.semantic_hash().as_str().into()),
            ("package_hash", pkg_hash),
            ("diagnostics", Value::List(diags)),
            ("graphs", Value::Map(graphs)),
            ("layout", Value::Map(layout)),
            ("symbols", symbols),
        ])
    }

    pub fn handle_api(&mut self, method: &str, path: &str, body: &str) -> Value {
        let req = if body.trim().is_empty() { Value::map([]) } else { json::parse(body).unwrap_or_else(|_| Value::map([])) };
        match (method, path) {
            ("GET", "/api/state") => self.state_json(),
            ("POST", "/api/load_template") => {
                let name = req.get("name").and_then(Value::as_str).unwrap_or("settlement");
                if let Some(p) = templates::by_name(name) {
                    self.project = p;
                }
                self.state_json()
            }
            ("POST", "/api/layout") => {
                if let (Some(nid), Some(x), Some(y)) = (
                    req.get("node_id").and_then(Value::as_str),
                    req.get("x").and_then(Value::as_int),
                    req.get("y").and_then(Value::as_int),
                ) {
                    self.project.layout.move_node(nid, x, y);
                }
                self.state_json()
            }
            ("POST", "/api/add_node") => {
                let gid = req.get("graph_id").and_then(Value::as_str).unwrap_or("");
                let nid = req.get("node_id").and_then(Value::as_str).unwrap_or("");
                if let Some(mut doc) = self.project.documents.get(gid).cloned() {
                    if let Value::Map(gm) = &mut doc.body {
                        let nodes = gm.entry("nodes".to_string()).or_insert_with(|| Value::List(vec![]));
                        if let Value::List(list) = nodes {
                            if !list.iter().any(|n| n.get("id").and_then(Value::as_str) == Some(nid)) {
                                list.push(Value::map([
                                    ("id", nid.into()),
                                    ("kind", "narrative".into()),
                                    ("policy", "hybrid".into()),
                                    ("priority", 20.into()),
                                    ("eligibility", Value::map([("op", "lit".into()), ("value", "true".into())])),
                                    ("outcomes", Value::List(vec![Value::map([("id", "done".into()), ("order", 1.into())])])),
                                ]));
                            }
                        }
                    }
                    doc.revision += 1;
                    let mut updates = BTreeMap::new();
                    updates.insert(gid.to_string(), Some(doc));
                    let _ = self.project.apply_edit(&format!("add_node:{nid}"), updates);
                }
                self.state_json()
            }
            ("POST", "/api/add_edge") => {
                let gid = req.get("graph_id").and_then(Value::as_str).unwrap_or("");
                let src = req.get("source").and_then(Value::as_str).unwrap_or("");
                let dst = req.get("target").and_then(Value::as_str).unwrap_or("");
                let kind = req.get("kind").and_then(Value::as_str).unwrap_or("requires");
                if !src.is_empty() && !dst.is_empty() && src != dst {
                    if let Some(mut doc) = self.project.documents.get(gid).cloned() {
                        if let Value::Map(gm) = &mut doc.body {
                            let edges = gm.entry("edges".to_string()).or_insert_with(|| Value::List(vec![]));
                            if let Value::List(list) = edges {
                                let eid = format!("e:{src}->{dst}:{kind}");
                                list.push(Value::map([
                                    ("id", eid.as_str().into()),
                                    ("source", src.into()),
                                    ("target", dst.into()),
                                    ("kind", kind.into()),
                                ]));
                            }
                        }
                        doc.revision += 1;
                        let mut updates = BTreeMap::new();
                        updates.insert(gid.to_string(), Some(doc));
                        let _ = self.project.apply_edit(&format!("add_edge:{src}:{dst}"), updates);
                    }
                }
                self.state_json()
            }
            ("POST", "/api/edit_node") => {
                let gid = req.get("graph_id").and_then(Value::as_str).unwrap_or("");
                let nid = req.get("node_id").and_then(Value::as_str).unwrap_or("");
                if let Some(mut doc) = self.project.documents.get(gid).cloned() {
                    if let Value::Map(gm) = &mut doc.body {
                        if let Some(Value::List(nodes)) = gm.get_mut("nodes") {
                            for n in nodes.iter_mut() {
                                if n.get("id").and_then(Value::as_str) == Some(nid) {
                                    if let Value::Map(nm) = n {
                                        if let Some(k) = req.get("kind") { nm.insert("kind".into(), k.clone()); }
                                        if let Some(p) = req.get("policy") { nm.insert("policy".into(), p.clone()); }
                                        if let Some(pr) = req.get("priority") { nm.insert("priority".into(), pr.clone()); }
                                        if let Some(el) = req.get("eligibility") { nm.insert("eligibility".into(), el.clone()); }
                                    }
                                }
                            }
                        }
                    }
                    doc.revision += 1;
                    let mut updates = BTreeMap::new();
                    updates.insert(gid.to_string(), Some(doc));
                    let _ = self.project.apply_edit(&format!("edit:{nid}"), updates);
                }
                self.state_json()
            }
            ("POST", "/api/undo") => {
                let _ = self.project.undo();
                self.state_json()
            }
            ("POST", "/api/redo") => {
                let _ = self.project.redo();
                self.state_json()
            }
            ("POST", "/api/symbols") => {
                if let Some(ev) = req.get("event_type").and_then(Value::as_str) {
                    self.registry.event_types.insert(ev.into());
                }
                if let Some(r) = req.get("resource_type").and_then(Value::as_str) {
                    self.registry.resource_types.insert(r.into());
                }
                if let Some(c) = req.get("capability").and_then(Value::as_str) {
                    self.registry.capabilities.insert(c.into());
                }
                if let Some(e) = req.get("entity_type").and_then(Value::as_str) {
                    self.registry.entity_types.insert(e.into());
                }
                self.state_json()
            }
            ("POST", "/api/compile") => {
                let comp = Compiler::compile(&self.project, &self.registry);
                match comp.package {
                    Some(pkg) => {
                        let bytes = pkg.encode_binary();
                        let out_path = req.get("out_path").and_then(Value::as_str).unwrap_or("out.cngb");
                        if let Some(parent) = std::path::Path::new(out_path).parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        match std::fs::write(out_path, &bytes) {
                            Ok(()) => Value::map([
                                ("ok", true.into()),
                                ("package_hash", pkg.package_hash.as_str().into()),
                                ("bytes", (bytes.len() as i64).into()),
                                ("out_path", out_path.into()),
                            ]),
                            Err(e) => Value::map([("ok", false.into()), ("error", e.to_string().as_str().into())]),
                        }
                    }
                    None => Value::map([("ok", false.into()), ("error", "validation failed".into())]),
                }
            }
            ("POST", "/api/explain") => {
                let gid = req.get("graph_id").and_then(Value::as_str).unwrap_or("");
                let nid = req.get("node_id").and_then(Value::as_str).unwrap_or("");
                let trust = req.get("trust").and_then(Value::as_int).unwrap_or(550);
                let ev_type = req.get("event_type").and_then(Value::as_str).unwrap_or("");
                let Some(pkg) = Compiler::compile(&self.project, &self.registry).package else {
                    return Value::map([("error", "compile failed".into())]);
                };
                let Ok(pack) = pkg.lower_to_omen() else {
                    return Value::map([("error", "lower failed".into())]);
                };
                let mut world = ReferenceNarrativeWorld::new("preview");
                world.add_entity("person:1", "individual", true);
                world.add_entity("person:2", "individual", true);
                world.set_relationship("person:1", "person:2", "trust", trust);
                if !ev_type.is_empty() {
                    world.emit_event(ev_type, Value::map([]));
                }
                let Ok(mut dom) = OmenDomain::create_domain(DomainConfig::new("prev", "preview", 1), pack, &world.capabilities()) else {
                    return Value::map([("error", "domain init failed".into())]);
                };
                let Ok(iid) = dom.instantiate_graph(gid, BTreeMap::new(), "p:1") else {
                    return Value::map([("error", "instantiate failed".into())]);
                };
                if !ev_type.is_empty() {
                    let _ = dom.process_epoch(&world, 0);
                    dom.instances.get_mut(&iid).unwrap().seen_event_types.insert(ev_type.into());
                }
                match DebugAdapter::explain_candidate(&dom, &iid, nid, &world) {
                    Ok(ex) => Value::map([
                        ("node_id", ex.node_id.as_str().into()),
                        ("status", format!("{:?}", ex.status).to_lowercase().as_str().into()),
                        ("reason", ex.reason.as_str().into()),
                        (
                            "leaves",
                            Value::List(
                                ex.eval
                                    .leaves
                                    .into_iter()
                                    .map(|l| Value::map([("predicate", l.predicate.as_str().into()), ("value", l.value.as_str().into()), ("reason", l.reason.as_str().into())]))
                                    .collect(),
                            ),
                        ),
                    ]),
                    Err(e) => Value::map([("error", e.message.as_str().into())]),
                }
            }
            ("POST", "/api/analyze") => {
                let gid = req.get("graph_id").and_then(Value::as_str).unwrap_or("");
                let target = req.get("target_node").and_then(Value::as_str).unwrap_or("");
                let Some(pkg) = Compiler::compile(&self.project, &self.registry).package else {
                    return Value::map([("error", "compile failed".into())]);
                };
                match DebugAdapter::analyze_reachability(&pkg, gid, target, 1000) {
                    Ok(rep) => Value::map([
                        ("target_node", rep.target_node.as_str().into()),
                        ("classification", format!("{:?}", rep.classification).as_str().into()),
                        ("states_explored", (rep.states_explored as i64).into()),
                        ("witness_path", Value::List(rep.witness_path.into_iter().map(Value::from).collect())),
                    ]),
                    Err(e) => Value::map([("error", e.message.as_str().into())]),
                }
            }
            _ => Value::map([("error", "not found".into())]),
        }
    }
}

/// Runs the local SCRIBE Studio HTTP server on `127.0.0.1:<port>`.
pub fn serve(port: u16, template_name: &str) -> std::result::Result<(), String> {
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).map_err(|e| format!("bind {addr}: {e}"))?;
    println!("BlackAxiom SCRIBE Studio running at http://{addr} (template: {template_name})");
    let mut state = StudioState::new(template_name);

    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut req_line = String::new();
        if reader.read_line(&mut req_line).is_err() || req_line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = req_line.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let (method, path) = (parts[0], parts[1]);
        let mut content_len = 0usize;
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    content_len = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body_bytes = vec![0u8; content_len.min(1_048_576)];
        if content_len > 0 {
            let _ = reader.read_exact(&mut body_bytes);
        }
        let body = String::from_utf8_lossy(&body_bytes);

        let (ctype, payload) = if method == "GET" && (path == "/" || path == "/index.html") {
            ("text/html; charset=utf-8", STUDIO_HTML.to_string())
        } else {
            ("application/json; charset=utf-8", json::encode(&state.handle_api(method, path, &body)))
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
    }
    Ok(())
}
