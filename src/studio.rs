//! Local web studio (`scribe studio <dir>`): a small HTTP server over one project directory.
//!
//! The browser edits the project document; every change is posted here, compiled against the engine runtimes,
//! written to disk, and pushed onto an undo stack. Every view works on the same document, so a definition
//! made in one view is immediately available in the others. Runs execute on fresh runtime instances.

use crate::workspace::{list, text, Project, PROJECT_FORMAT, TEMPLATES};
use crate::Build;
use nexus::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const STUDIO_HTML: &str = include_str!("studio_ui.html");
const UNDO_LIMIT: usize = 200;
/// The recorded runs the studio holds for the page's inspector, the oldest dropped first.
const RECORD_LIMIT: usize = 12;
/// The states the structural reachability analysis may explore (its bound: past it, the answer is Unknown).
const REACH_STATES: usize = 2000;

pub struct StudioState {
    pub project: Project,
    built: Build,
    undo: Vec<Value>,
    redo: Vec<Value>,
    /// The recorded runs the inspector reads, by id, in the order they were made.
    records: Vec<(String, Value)>,
}

fn err(message: impl Into<String>) -> (u16, Value) {
    (400, Value::map([("error", message.into().as_str().into())]))
}

impl StudioState {
    pub fn new(project: Project) -> Self {
        // From the project's folder, so that its imports resolve.
        let built = project.build();
        StudioState { project, built, undo: Vec::new(), redo: Vec::new(), records: Vec::new() }
    }

    pub fn state_json(&self) -> Value {
        let world = self.built.world.as_ref();
        let narrative = self.built.narrative.as_ref();
        let actors = self.built.actors.as_ref();
        Value::map([
            ("dir", self.project.dir.display().to_string().as_str().into()),
            ("doc", self.project.doc.clone()),
            ("layout", self.project.layout.clone()),
            ("diagnostics", Value::List(self.built.diagnostics().iter().map(|d| d.to_value()).collect())),
            // Each request of the progressions that names an actor, read against the execution authority NEXUS would
            // hold (`crate::authority`), for the progression form's Execution authority section.
            ("execution_requests", self.built.authority.requests.clone()),
            ("package_hash", world.and_then(|w| w.package.as_ref()).map_or(Value::Null, |p| p.package_hash().into())),
            ("narrative_hash", narrative.and_then(|n| n.package.as_ref()).map_or(Value::Null, |p| p.package_hash.as_str().into())),
            ("actors_hash", actors.and_then(|a| a.package.as_ref()).map_or(Value::Null, |p| p.package_hash().into())),
            ("rule_order", Value::List(world.iter().flat_map(|w| w.rule_order.iter()).map(|s| s.as_str().into()).collect())),
            // The index reads the composed document: an imported definition is listed with its owner, told from a
            // local one (AA-022).
            ("symbols", crate::symbols::index(&self.built.composed)),
            ("imports", self.imports_json()),
            // The marks and associations the project authors (SIGIL S08): the page's Catalog panel edits them.
            ("sigil", self.built.catalog.as_ref().map_or(Value::Null, |c| c.view.clone())),
            ("catalog", edict::schema::catalog()),
            // The world view's forms, as data the page renders (`crate::forms`).
            ("forms", crate::forms::catalog()),
            ("can_undo", (!self.undo.is_empty()).into()),
            ("can_redo", (!self.redo.is_empty()).into()),
            ("templates", Value::List(TEMPLATES.iter().map(|t| Value::from(*t)).collect())),
        ])
    }

    /// What the project's imports resolved to, for the page: each dependency as pinned, NEXUS's lock hash,
    /// whether a lock stands beside the document, and every refusal with both sides named.
    fn imports_json(&self) -> Value {
        let i = &self.built.imports;
        Value::map([
            ("declared", Value::List(list(&self.project.doc, "imports").to_vec())),
            ("packages", Value::List(i.packages.iter().map(|m| Value::map([("pack_id", m.pack_id.as_str().into()), ("version", m.version.as_str().into()), ("content_hash", m.content_hash.as_str().into())])).collect())),
            ("lockfile_hash", i.lockfile_hash.as_str().into()),
            ("locked", self.project.dir.join(crate::imports::LOCK_FILE).exists().into()),
            ("findings", Value::List(i.findings.clone())),
        ])
    }

    fn set_doc(&mut self, doc: Value) -> Result<(), String> {
        self.project.doc = doc;
        self.built = self.project.build();
        self.project.save_doc()
    }

    fn find(&self, req: &Value, inline: &str, id_key: &str, section: &str) -> Result<Value, String> {
        if let Some(v) = req.get(inline) {
            return Ok(v.clone());
        }
        let id = req.get(id_key).and_then(Value::as_str).unwrap_or("");
        list(&self.project.doc, section).iter().find(|s| text(s, "id") == id).cloned().ok_or_else(|| format!("no {inline} {id:?}"))
    }

    /// Holds a recorded run for the inspector and returns its id.
    fn hold(&mut self, record: Value) -> String {
        let id = text(&record, "id").to_string();
        self.records.retain(|(held, _)| *held != id);
        self.records.push((id.clone(), record));
        if self.records.len() > RECORD_LIMIT {
            self.records.remove(0);
        }
        id
    }

    /// The inspector's endpoints (BA-CAR-001 SC-04; `crate::inspect`). They read: none changes the project document,
    /// its files or the undo history. A run recorded or carried on here is held by the studio, for the page, under
    /// its id; a request names a record by that id or gives the record itself.
    ///
    /// - `record` (`run_id` or `run`, `seed`, `checkpoint_every`): runs the living run and holds the record of it;
    /// - `records`: the summaries of the records held; `export` (`record`): one of them whole;
    /// - `summary`, `history` (`filter`), `checkpoints`, `state` (`tick`, `queries`), `trend` (`query`, `from`, `to`),
    ///   `lineage` (`event` or `seq`), `developments` (`tick`): the views, as `scribe inspect` gives them;
    /// - `compare` (`a`, `b`): the first difference of two recorded runs;
    /// - `branch` (`record`, `tick`, `changes`): a separate session from a checkpoint, and the record of it, held too.
    fn inspect(&mut self, what: &str, req: &Value) -> (u16, Value) {
        use crate::inspect;
        let refuse = |r: Value| {
            let (code, mut body) = err(inspect::refusal_text(&r));
            if let Value::Map(m) = &mut body {
                m.insert("refusal".into(), r);
            }
            (code, body)
        };
        let named = |state: &Self, v: Option<&Value>| -> Result<Value, (u16, Value)> {
            match v {
                Some(Value::Str(id)) => state.records.iter().find(|(held, _)| held == id).map(|(_, r)| r.clone()).ok_or_else(|| err(format!("the studio holds no record {id:?}"))),
                Some(r @ Value::Map(_)) => Ok(r.clone()),
                _ => Err(err("name the record: the id of one the studio holds, or the record itself")),
            }
        };
        let summary = |r: &Value| inspect::summary(r).unwrap_or(Value::Null);
        match what {
            "record" => {
                if self.built.errors() > 0 {
                    return err(format!("Fix {} error(s) before running.", self.built.errors()));
                }
                let run = match self.find(req, "run", "run_id", "living_runs") {
                    Ok(r) => r,
                    Err(e) => return err(e),
                };
                let options = Value::Map(["seed", "checkpoint_every"].iter().filter_map(|k| req.get(k).map(|v| (k.into(), v.clone()))).collect());
                match crate::living::record(&self.built, &self.built.composed, &run, &options) {
                    Ok(record) => {
                        let body = Value::map([("summary", summary(&record)), ("report", record.get("report").cloned().unwrap_or(Value::Null))]);
                        let id = self.hold(record);
                        let mut body = body;
                        if let Value::Map(m) = &mut body {
                            m.insert("record".into(), id.as_str().into());
                        }
                        (200, body)
                    }
                    Err(e) => err(e),
                }
            }
            "records" => (200, Value::map([("records", Value::List(self.records.iter().map(|(_, r)| summary(r)).collect()))])),
            "export" => match named(self, req.get("record")) {
                Ok(r) => (200, r),
                Err(e) => e,
            },
            "compare" => {
                let (a, b) = match (named(self, req.get("a")), named(self, req.get("b"))) {
                    (Ok(a), Ok(b)) => (a, b),
                    (Err(e), _) | (_, Err(e)) => return e,
                };
                match inspect::compare(&a, &b) {
                    Ok(found) => (200, found),
                    Err(r) => refuse(r),
                }
            }
            "branch" => {
                let record = match named(self, req.get("record")) {
                    Ok(r) => r,
                    Err(e) => return e,
                };
                let Some(tick) = req.get("tick").and_then(Value::as_int) else { return err("a branch starts from a checkpoint: name its tick") };
                match inspect::branch(&record, tick, req.get("changes").unwrap_or(&Value::Null)) {
                    Ok(branch) => {
                        let body = Value::map([("summary", summary(&branch)), ("branched_from", branch.get("branched_from").cloned().unwrap_or(Value::Null)), ("report", branch.get("report").cloned().unwrap_or(Value::Null))]);
                        let id = self.hold(branch);
                        let mut body = body;
                        if let Value::Map(m) = &mut body {
                            m.insert("record".into(), id.as_str().into());
                        }
                        (200, body)
                    }
                    Err(r) => refuse(r),
                }
            }
            view => {
                let record = match named(self, req.get("record")) {
                    Ok(r) => r,
                    Err(e) => return e,
                };
                match inspect::view(&record, view, req) {
                    Ok(found) => (200, found),
                    Err(r) => refuse(r),
                }
            }
        }
    }

    pub fn handle(&mut self, method: &str, path: &str, body: &str) -> (u16, Value) {
        let req = if body.trim().is_empty() {
            Value::map([])
        } else {
            match json::parse(body) {
                Ok(v) => v,
                Err(e) => return err(format!("request is not valid JSON: {}", e.message)),
            }
        };
        match (method, path) {
            ("GET", "/api/state") => (200, self.state_json()),
            ("POST", "/api/doc") => {
                let Some(doc) = req.get("doc").filter(|d| d.get("format").and_then(Value::as_str) == Some(PROJECT_FORMAT)) else {
                    return err("doc must be a SCRIBE project document");
                };
                if *doc != self.project.doc {
                    self.undo.push(self.project.doc.clone());
                    if self.undo.len() > UNDO_LIMIT {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                    if let Err(e) = self.set_doc(doc.clone()) {
                        return err(e);
                    }
                }
                (200, self.state_json())
            }
            ("POST", "/api/undo") | ("POST", "/api/redo") => {
                let (from, to) = if path == "/api/undo" { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
                if let Some(prev) = from.pop() {
                    to.push(self.project.doc.clone());
                    if let Err(e) = self.set_doc(prev) {
                        return err(e);
                    }
                }
                (200, self.state_json())
            }
            ("POST", "/api/layout") => {
                // Layout is not semantic: it is saved beside the document and never compiled or undone.
                let Some(layout) = req.get("layout").filter(|l| l.as_map().is_some()) else {
                    return err("layout must be an object");
                };
                self.project.layout = layout.clone();
                match self.project.save_layout() {
                    Ok(()) => (200, Value::map([("ok", true.into())])),
                    Err(e) => err(e),
                }
            }
            ("POST", "/api/run") => {
                let Some(world) = &self.built.world else { return err("this project does not use the world module") };
                let Some(package) = &world.package else {
                    return err(format!("Fix {} error(s) before running: the world does not compile.", world.errors()));
                };
                let scenario = match self.find(&req, "scenario", "scenario_id", "scenarios") {
                    Ok(s) => s,
                    Err(e) => return err(e),
                };
                match crate::world::run::run(package, &self.built.composed, &scenario) {
                    Ok(report) => (200, report),
                    Err(e) => err(e),
                }
            }
            ("POST", "/api/trial") => {
                let Some(narrative) = &self.built.narrative else { return err("this project does not use the narrative module") };
                let Some(package) = &narrative.package else {
                    return err(format!("Fix {} error(s) before running: the narrative does not compile.", narrative.errors()));
                };
                let trial = match self.find(&req, "trial", "trial_id", "trials") {
                    Ok(t) => t,
                    Err(e) => return err(e),
                };
                let world_package = self.built.world.as_ref().and_then(|w| w.package.as_ref());
                match crate::narrative::run(package, &self.built.composed, &trial, world_package) {
                    Ok(report) => (200, report),
                    Err(e) => err(e),
                }
            }
            ("POST", "/api/actors_run") => {
                let Some(actors) = &self.built.actors else { return err("this project does not use the actors module") };
                let Some(package) = &actors.package else {
                    return err(format!("Fix {} error(s) before running: the actors do not compile.", actors.errors()));
                };
                let run = match self.find(&req, "run", "run_id", "actor_runs") {
                    Ok(r) => r,
                    Err(e) => return err(e),
                };
                let world_package = self.built.world.as_ref().and_then(|w| w.package.as_ref());
                match crate::actors::run(package, &self.built.composed, &run, world_package) {
                    Ok(report) => (200, report),
                    Err(e) => err(e),
                }
            }
            ("POST", "/api/generate/propose") => {
                // Content from a design, for review: the proposal is data and nothing changes (SC-03).
                let Some(design) = req.get("design") else { return err("the request has no design") };
                (200, crate::generate::propose_in(Some(&self.project.dir), &self.project.doc, design).to_value())
            }
            ("POST", "/api/generate/apply") => {
                // The author's decision about a reviewed proposal: all of it, the changes named, or none. An
                // acceptance is one edit of the document (saved, and undone as one); a refusal changes nothing.
                let proposal = match req.get("proposal").ok_or_else(|| "the request has no proposal".to_string()).and_then(crate::generate::GenerationProposal::from_value) {
                    Ok(p) => p,
                    Err(e) => return err(e),
                };
                let decision = match crate::generate::Decision::from_value(&req) {
                    Ok(d) => d,
                    Err(e) => return err(e),
                };
                let out = match crate::generate::apply_in(Some(&self.project.dir), &self.project.doc, &proposal, &decision) {
                    Ok(out) => out,
                    Err(refusal) => {
                        let (code, mut body) = err(crate::generate::refusal_text(&refusal));
                        if let Value::Map(m) = &mut body {
                            m.insert("refusal".into(), refusal);
                        }
                        return (code, body);
                    }
                };
                if out.doc != self.project.doc {
                    self.undo.push(self.project.doc.clone());
                    if self.undo.len() > UNDO_LIMIT {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                    if let Err(e) = self.set_doc(out.doc) {
                        return err(e);
                    }
                }
                let mut state = self.state_json();
                if let Value::Map(m) = &mut state {
                    let ids = |l: &[String]| Value::List(l.iter().map(|i| i.as_str().into()).collect());
                    m.insert("generation".into(), Value::map([("proposal", proposal.id.as_str().into()), ("applied", ids(&out.applied)), ("left", ids(&out.left))]));
                }
                (200, state)
            }
            ("POST", "/api/living_run") => {
                if self.built.errors() > 0 {
                    return err(format!("Fix {} error(s) before running.", self.built.errors()));
                }
                let run = match self.find(&req, "run", "run_id", "living_runs") {
                    Ok(r) => r,
                    Err(e) => return err(e),
                };
                match crate::living::run(&self.built, &self.built.composed, &run) {
                    Ok(report) => (200, report),
                    Err(e) => err(e),
                }
            }
            ("POST", "/api/calibration") => {
                if self.built.errors() > 0 {
                    return err(format!("Fix {} error(s) before running.", self.built.errors()));
                }
                let spec = match self.find(&req, "calibration", "calibration_id", "calibrations") {
                    Ok(c) => c,
                    Err(e) => return err(e),
                };
                match crate::calibration::run(&self.built, &self.built.composed, &spec, Some(&self.project.dir)) {
                    Ok(report) => (200, report),
                    Err(e) => err(e),
                }
            }
            ("POST", "/api/reach") => {
                let Some(package) = self.built.narrative.as_ref().and_then(|n| n.package.as_ref()) else {
                    return err("the narrative does not compile");
                };
                let (graph, node) = (text(&req, "graph_id"), text(&req, "node_id"));
                match crate::DebugAdapter::analyze_reachability(package, graph, node, REACH_STATES) {
                    Ok(r) => (
                        200,
                        Value::map([
                            ("node", r.target_node.as_str().into()),
                            ("classification", format!("{:?}", r.classification).as_str().into()),
                            // What the classification is over (SCRIBE 19: the model, its assumptions and its bounds).
                            ("model", "structural: the graph's connections only; no condition, role or world answer is evaluated".into()),
                            ("search_limit", (REACH_STATES as i64).into()),
                            ("witness_path", Value::List(r.witness_path.iter().map(|s| s.as_str().into()).collect())),
                            ("states_explored", (r.states_explored as i64).into()),
                        ]),
                    ),
                    Err(e) => err(e.message),
                }
            }
            ("POST", "/api/export") => match crate::export(&self.project.dir, &self.project.doc) {
                Ok(files) => (
                    200,
                    Value::map([("ok", true.into()), ("files", Value::List(files.iter().map(|f| f.display().to_string().as_str().into()).collect()))]),
                ),
                Err(e) => err(e),
            },
            // Pins the project to its imports as they resolve now (AA-027: a changed dependency is shown, and accepting
            // it is this explicit act). The answer lists what changed against the lock that was there.
            ("POST", "/api/lock") => match crate::imports::write_lock(&self.project.dir, &self.project.doc) {
                Ok(result) => {
                    self.built = self.project.build();
                    (200, Value::map([("ok", true.into()), ("changed", result.get("changed").cloned().unwrap_or(Value::List(Vec::new()))), ("imports", self.imports_json())]))
                }
                Err(e) => err(e),
            },
            ("POST", "/api/sigil") => {
                // One catalog edit (SIGIL S08): applied as the command line applies it, refused with a code and
                // nothing changed. An accepted edit is one operation on the document: saved, and undone as one.
                let Some(spec) = req.get("edit") else { return err("the request has no edit: {op, reference, kind, id, scope}") };
                let edit = match crate::catalog::Edit::from_value(spec) {
                    Ok(e) => e,
                    Err(e) => return err(e),
                };
                match crate::catalog::apply(Some(&self.project.dir), &self.project.doc, &edit) {
                    Ok(doc) => {
                        if doc != self.project.doc {
                            self.undo.push(self.project.doc.clone());
                            if self.undo.len() > UNDO_LIMIT {
                                self.undo.remove(0);
                            }
                            self.redo.clear();
                            if let Err(e) = self.set_doc(doc) {
                                return err(e);
                            }
                        }
                        (200, self.state_json())
                    }
                    Err(refusal) => {
                        let (code, mut body) = err(crate::catalog::refusal_text(&refusal));
                        if let Value::Map(m) = &mut body {
                            m.insert("refusal".into(), refusal.to_value());
                        }
                        (code, body)
                    }
                }
            }
            (_, p) if p.starts_with("/api/inspect/") => self.inspect(&p["/api/inspect/".len()..], &req),
            _ => (404, Value::map([("error", "not found".into())])),
        }
    }
}

fn respond(stream: &mut TcpStream, status: u16, ctype: &str, payload: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        _ => "Not Found",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(payload.as_bytes());
    let _ = stream.flush();
}

fn handle_connection(mut stream: TcpStream, state: &Mutex<StudioState>, ui_path: Option<&str>) {
    // Browsers open idle connections; a read timeout keeps one from tying up its thread.
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(clone) = stream.try_clone() else { return };
    let mut reader = BufReader::new(clone);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).is_err() {
        return;
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let (method, path) = (parts[0], parts[1].split('?').next().unwrap_or(""));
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
    if content_len > 16 * 1024 * 1024 {
        return respond(&mut stream, 400, "text/plain", "request too large");
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }
    if method == "GET" && (path == "/" || path == "/index.html") {
        let html = ui_path.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_else(|| STUDIO_HTML.to_string());
        return respond(&mut stream, 200, "text/html; charset=utf-8", &html);
    }
    let (status, value) = match state.lock() {
        Ok(mut s) => s.handle(method, path, &String::from_utf8_lossy(&body)),
        Err(_) => (400, Value::map([("error", "studio state is unavailable after an internal error; restart the studio".into())])),
    };
    respond(&mut stream, status, "application/json; charset=utf-8", &json::encode(&value));
}

/// Serves the studio on `127.0.0.1:<port>`. `ui_path` serves the page from a file instead of the built-in copy.
pub fn serve(port: u16, project: Project, ui_path: Option<String>) -> Result<(), String> {
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).map_err(|e| format!("bind {addr}: {e}"))?;
    println!("SCRIBE studio at http://{addr}  (project: {})", project.dir.display());
    let state = Arc::new(Mutex::new(StudioState::new(project)));
    for stream in listener.incoming().flatten() {
        let (state, ui) = (Arc::clone(&state), ui_path.clone());
        std::thread::spawn(move || handle_connection(stream, &state, ui.as_deref()));
    }
    Ok(())
}
