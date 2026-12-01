//! Deterministic CNG content compiler, cross-engine schema registry, cycle analysis,
//! canonical portable packages, and verified binary package format (spec 6, 16, 17, 18, S-01..S-19, S-27, S-29).

use crate::project::AuthoringProject;
use nexus::{json, ErrorCode, NexusError, QualifiedId, Result, Value};
use omen::logic::{CondExpr, TriBool};
use omen::schema::{
    ConstraintDef, ContentPack, ControlPolicy, EdgeDef, EdgeKind, EscalationStep, GraphDef,
    NarrativeEffect, NodeDef, NodeKind, ObligationDef, OutcomeDef, OutcomeGroupDef, RepeatPolicy,
    RoleDef, RoleMode,
};
use omen::state::ObligationStatus;
use omen::OmenDomain;
use std::collections::{BTreeMap, BTreeSet};

pub const BINARY_MAGIC: &[u8; 4] = b"CNGB";
pub const BINARY_VERSION: u16 = 1;

/// Shared cross-engine schema & capability registry (spec 6, lesson #1 from settlement game).
#[derive(Clone, Debug, Default)]
pub struct SchemaRegistry {
    pub capabilities: BTreeSet<String>,
    pub extensions: BTreeSet<String>,
    pub entity_types: BTreeSet<String>,
    pub resource_types: BTreeSet<String>,
    pub event_types: BTreeSet<String>,
    pub action_schemas: BTreeSet<String>,
}

impl SchemaRegistry {
    pub fn reference_default() -> Self {
        SchemaRegistry {
            capabilities: BTreeSet::from([
                "state.query".into(),
                "history.read".into(),
                "action.submit".into(),
                "presentation.disclose".into(),
            ]),
            extensions: BTreeSet::new(),
            entity_types: BTreeSet::from(["individual".into(), "place".into(), "institution".into(), "generic".into()]),
            resource_types: BTreeSet::from(["sim:food".into(), "sim:timber".into(), "sim:ore".into(), "sim:currency".into()]),
            event_types: BTreeSet::new(),
            action_schemas: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompilerDiagnostic {
    pub severity: String, // "error" | "warning"
    pub code: String,
    pub definition_id: String,
    pub source_path: String,
    pub message: String,
}

/// Portable compiled CNG package independent of editor layout and host engine (spec 17, AUT-005).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortablePackage {
    pub format_version: u16,
    pub pack_id: String,
    pub pack_version: String,
    pub required_capabilities: BTreeSet<String>,
    pub required_extensions: BTreeSet<String>,
    pub symbols: Vec<String>,
    pub definitions: BTreeMap<String, Value>,
    pub dependency_index: BTreeMap<String, Vec<String>>,
    pub package_hash: String,
}

impl PortablePackage {
    pub fn to_value(&self) -> Value {
        Value::map([
            ("format_version", (self.format_version as i64).into()),
            ("pack_id", self.pack_id.as_str().into()),
            ("pack_version", self.pack_version.as_str().into()),
            ("required_capabilities", Value::List(self.required_capabilities.iter().map(|s| s.as_str().into()).collect())),
            ("required_extensions", Value::List(self.required_extensions.iter().map(|s| s.as_str().into()).collect())),
            ("symbols", Value::List(self.symbols.iter().map(|s| s.as_str().into()).collect())),
            ("definitions", Value::Map(self.definitions.clone())),
            (
                "dependency_index",
                Value::Map(
                    self.dependency_index
                        .iter()
                        .map(|(k, v)| (k.clone(), Value::List(v.iter().map(|s| s.as_str().into()).collect())))
                        .collect(),
                ),
            ),
            ("package_hash", self.package_hash.as_str().into()),
        ])
    }

    pub fn from_value(v: &Value) -> Result<Self> {
        let format_version = v.get("format_version").and_then(Value::as_int).unwrap_or(0) as u16;
        if format_version != BINARY_VERSION {
            return Err(NexusError::new(ErrorCode::IncompatibleVersion, format!("unsupported package format {format_version}")));
        }
        let pack_id = nexus::message::req_str(v, "pack_id")?;
        let pack_version = nexus::message::req_str(v, "pack_version")?;
        let package_hash = nexus::message::req_str(v, "package_hash")?;
        let list = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(Value::as_list)
                .map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default()
        };
        let definitions = v
            .get("definitions")
            .and_then(Value::as_map)
            .cloned()
            .ok_or_else(|| NexusError::new(ErrorCode::InvalidSchema, "missing definitions map"))?;
        let mut dependency_index = BTreeMap::new();
        if let Some(dm) = v.get("dependency_index").and_then(Value::as_map) {
            for (k, val) in dm {
                let deps = val
                    .as_list()
                    .map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                dependency_index.insert(k.clone(), deps);
            }
        }
        let pkg = PortablePackage {
            format_version,
            pack_id,
            pack_version,
            required_capabilities: list("required_capabilities").into_iter().collect(),
            required_extensions: list("required_extensions").into_iter().collect(),
            symbols: list("symbols"),
            definitions,
            dependency_index,
            package_hash: package_hash.clone(),
        };
        if pkg.compute_hash() != package_hash {
            return Err(NexusError::new(ErrorCode::InvalidSchema, "package integrity hash mismatch"));
        }
        Ok(pkg)
    }

    pub fn compute_hash(&self) -> String {
        let body = Value::map([
            ("pack_id", self.pack_id.as_str().into()),
            ("pack_version", self.pack_version.as_str().into()),
            ("required_capabilities", Value::List(self.required_capabilities.iter().map(|s| s.as_str().into()).collect())),
            ("required_extensions", Value::List(self.required_extensions.iter().map(|s| s.as_str().into()).collect())),
            ("symbols", Value::List(self.symbols.iter().map(|s| s.as_str().into()).collect())),
            ("definitions", Value::Map(self.definitions.clone())),
        ]);
        json::hash(&body)
    }

    /// Encodes a portable binary package: `[4B magic "CNGB"][2B version LE][4B payload_len LE][payload UTF-8][64B hex sha256]` (spec 17, S-18).
    pub fn encode_binary(&self) -> Vec<u8> {
        let payload = json::encode(&self.to_value());
        let bytes = payload.as_bytes();
        let digest = json::sha256_hex(bytes);
        let mut out = Vec::with_capacity(4 + 2 + 4 + bytes.len() + 64);
        out.extend_from_slice(BINARY_MAGIC);
        out.extend_from_slice(&BINARY_VERSION.to_le_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
        out.extend_from_slice(digest.as_bytes());
        out
    }

    /// Decodes and verifies a binary package, rejecting malformed headers, bad lengths, or corrupted integrity hashes (S-19).
    pub fn decode_binary(data: &[u8]) -> Result<Self> {
        if data.len() < 4 + 2 + 4 + 64 {
            return Err(NexusError::new(ErrorCode::InvalidSchema, "binary package truncated"));
        }
        if &data[0..4] != BINARY_MAGIC {
            return Err(NexusError::new(ErrorCode::InvalidSchema, "invalid binary package magic"));
        }
        let ver = u16::from_le_bytes([data[4], data[5]]);
        if ver != BINARY_VERSION {
            return Err(NexusError::new(ErrorCode::IncompatibleVersion, format!("unsupported binary package version {ver}")));
        }
        let payload_len = u32::from_le_bytes([data[6], data[7], data[8], data[9]]) as usize;
        if data.len() != 10 + payload_len + 64 {
            return Err(NexusError::new(ErrorCode::InvalidSchema, "binary package section length mismatch"));
        }
        let payload = &data[10..10 + payload_len];
        let stored_hash = std::str::from_utf8(&data[10 + payload_len..])
            .map_err(|_| NexusError::new(ErrorCode::InvalidSchema, "invalid binary hash encoding"))?;
        if json::sha256_hex(payload) != stored_hash {
            return Err(NexusError::new(ErrorCode::InvalidSchema, "binary package checksum mismatch"));
        }
        let v = json::parse_bytes(payload)?;
        Self::from_value(&v)
    }

    /// Lowers this portable package into an executable `omen::ContentPack` (S-17, S-18).
    pub fn lower_to_omen(&self) -> Result<ContentPack> {
        let mut pack = ContentPack::new(&self.pack_id, &self.pack_version);
        pack.required_capabilities = self.required_capabilities.clone();
        for (id, def) in &self.definitions {
            if def.get("doc_kind").and_then(Value::as_str) == Some("graph") || def.get("nodes").is_some() {
                pack.add_graph(parse_graph_def(id, def)?);
            }
        }
        Ok(pack)
    }
}

#[derive(Clone, Debug)]
pub struct CompileResult {
    pub package: Option<PortablePackage>,
    pub diagnostics: Vec<CompilerDiagnostic>,
}

/// Deterministic CNG content compiler & validator (spec 16, 18).
pub struct Compiler;

impl Compiler {
    pub fn compile(project: &AuthoringProject, registry: &SchemaRegistry) -> CompileResult {
        let mut diagnostics = Vec::new();
        let man = &project.manifest;

        if QualifiedId::parse(&man.pack_id).is_err() {
            diagnostics.push(CompilerDiagnostic {
                severity: "error".into(),
                code: "INVALID_SCHEMA".into(),
                definition_id: man.pack_id.clone(),
                source_path: "project.cng.json".into(),
                message: "pack_id must be a qualified identifier".into(),
            });
        }
        // S-29: Reject unsupported required extensions & capabilities
        for ext in &man.required_extensions {
            if !registry.extensions.contains(ext) {
                diagnostics.push(CompilerDiagnostic {
                    severity: "error".into(),
                    code: "MISSING_EXTENSION".into(),
                    definition_id: ext.clone(),
                    source_path: "project.cng.json".into(),
                    message: format!("required extension {ext} is not available in target profile"),
                });
            }
        }
        for cap in &man.required_capabilities {
            if !registry.capabilities.contains(cap) {
                diagnostics.push(CompilerDiagnostic {
                    severity: "error".into(),
                    code: "MISSING_CAPABILITY".into(),
                    definition_id: cap.clone(),
                    source_path: "project.cng.json".into(),
                    message: format!("required capability {cap} is not supported by provider profile"),
                });
            }
        }

        let mut symbols: BTreeSet<String> = BTreeSet::new();
        let mut definitions: BTreeMap<String, Value> = BTreeMap::new();
        let mut dep_index: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut pack = ContentPack::new(&man.pack_id, &man.pack_version);
        pack.required_capabilities = man.required_capabilities.clone();

        for (id, doc) in &project.documents {
            symbols.insert(id.clone());
            definitions.insert(id.clone(), doc.body.clone());
            if doc.kind == "graph" {
                match parse_graph_def(id, &doc.body) {
                    Ok(g) => {
                        // S-15: Prerequisite cycle check (impossible required cycles without entry)
                        if let Some(cycle_nodes) = detect_impossible_prereq_cycle(&g) {
                            diagnostics.push(CompilerDiagnostic {
                                severity: "error".into(),
                                code: "PREREQUISITE_CYCLE".into(),
                                definition_id: id.clone(),
                                source_path: doc.source_path.clone(),
                                message: format!("impossible prerequisite cycle among {}", cycle_nodes.join(", ")),
                            });
                        }
                        for (nid, _) in &g.nodes {
                            symbols.insert(nid.clone());
                            let deps: Vec<String> = g
                                .edges
                                .iter()
                                .filter(|e| &e.target_node == nid)
                                .map(|e| e.source_node.clone())
                                .collect();
                            dep_index.insert(nid.clone(), deps);
                        }
                        pack.add_graph(g);
                    }
                    Err(e) => {
                        diagnostics.push(CompilerDiagnostic {
                            severity: "error".into(),
                            code: e.code.as_str().into(),
                            definition_id: id.clone(),
                            source_path: doc.source_path.clone(),
                            message: e.message,
                        });
                    }
                }
            }
        }

        // Step 5: Invoke OMEN runtime validator as semantic authority (AUT-002)
        let rep = OmenDomain::validate_content(&pack);
        for d in rep.diagnostics {
            diagnostics.push(CompilerDiagnostic {
                severity: d.severity,
                code: d.code,
                definition_id: d.definition_id,
                source_path: "runtime_validation".into(),
                message: d.message,
            });
        }

        if diagnostics.iter().any(|d| d.severity == "error") {
            return CompileResult { package: None, diagnostics };
        }

        let mut pkg = PortablePackage {
            format_version: BINARY_VERSION,
            pack_id: man.pack_id.clone(),
            pack_version: man.pack_version.clone(),
            required_capabilities: man.required_capabilities.clone(),
            required_extensions: man.required_extensions.clone(),
            symbols: symbols.into_iter().collect(),
            definitions,
            dependency_index: dep_index,
            package_hash: String::new(),
        };
        pkg.package_hash = pkg.compute_hash();
        CompileResult { package: Some(pkg), diagnostics }
    }
}

/// Detects `Requires` prerequisite cycles that have no possible entry node (spec 18, S-15).
/// Bounded repeatable cycles without mutual `Requires` deadlock remain permitted.
fn detect_impossible_prereq_cycle(g: &GraphDef) -> Option<Vec<String>> {
    let mut done: BTreeSet<String> = BTreeSet::new();
    loop {
        let mut progressed = false;
        for nid in g.nodes.keys() {
            if done.contains(nid) {
                continue;
            }
            let reqs_ok = g
                .edges
                .iter()
                .filter(|e| &e.target_node == nid && e.kind == EdgeKind::Requires)
                .all(|e| done.contains(&e.source_node));
            if reqs_ok {
                done.insert(nid.clone());
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    if done.len() < g.nodes.len() {
        let stuck: Vec<String> = g.nodes.keys().filter(|k| !done.contains(*k)).cloned().collect();
        Some(stuck)
    } else {
        None
    }
}

/// Parses a declarative JSON graph document into an `omen::GraphDef` (S-02, S-09, S-11).
pub fn parse_graph_def(graph_id: &str, v: &Value) -> Result<GraphDef> {
    let ver = v.get("version").and_then(Value::as_int).unwrap_or(1) as u32;
    let mut g = GraphDef::new(graph_id, ver);
    if let Some(arcs) = v.get("arcs").and_then(Value::as_list) {
        g.arcs = arcs.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
    }
    if let Some(comp) = v.get("completion_condition") {
        g.completion_condition = parse_cond(comp)?;
    }
    if let Some(roles) = v.get("roles").and_then(Value::as_list) {
        for r in roles {
            let rid = nexus::message::req_str(r, "id")?;
            let etype = r.get("entity_type").and_then(Value::as_str).unwrap_or("individual");
            let mut rd = RoleDef::dynamic(&rid, etype);
            if let Some(mode) = r.get("mode").and_then(Value::as_str) {
                rd.mode = match mode {
                    "fixed" => RoleMode::Fixed(nexus::message::req_str(r, "entity")?),
                    "context" => RoleMode::Context(nexus::message::req_str(r, "context_key")?),
                    "collective" => RoleMode::Collective,
                    _ => RoleMode::Dynamic,
                };
            }
            if let Some(fact) = r.get("required_fact").and_then(Value::as_str) {
                rd.required_fact = Some(fact.into());
            }
            g.add_role(rd);
        }
    }
    if let Some(nodes) = v.get("nodes").and_then(Value::as_list) {
        for n in nodes {
            let nid = nexus::message::req_str(n, "id")?;
            let arc = n.get("arc_id").and_then(Value::as_str).unwrap_or("main");
            let kind = match n.get("kind").and_then(Value::as_str).unwrap_or("narrative") {
                "observe" => NodeKind::Observe,
                "world_action" => NodeKind::WorldAction,
                "host_task" => NodeKind::HostTask,
                "disclose" => NodeKind::Disclose,
                "narrative" => NodeKind::Narrative,
                other => return Err(NexusError::new(ErrorCode::InvalidSchema, format!("unknown node kind {other:?}"))),
            };
            let mut nd = NodeDef::new(&nid, arc, kind);
            if let Some(pol) = n.get("policy").and_then(Value::as_str) {
                nd.policy = match pol {
                    "observational" => ControlPolicy::Observational,
                    "emergent" => ControlPolicy::Emergent,
                    "directed" => ControlPolicy::Directed,
                    "scripted" => ControlPolicy::Scripted,
                    _ => ControlPolicy::Hybrid,
                };
            }
            if let Some(p) = n.get("priority").and_then(Value::as_int) {
                nd.priority = p;
            }
            if let Some(c) = n.get("cost").and_then(Value::as_int) {
                nd.cost = c;
            }
            if let Some(rs) = n.get("roles").and_then(Value::as_list) {
                nd.roles = rs.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
            }
            if let Some(ex) = n.get("exclusion_keys").and_then(Value::as_list) {
                nd.exclusion_keys = ex.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
            }
            if let Some(rep) = n.get("repeat") {
                nd.repeat = RepeatPolicy {
                    max_count: rep.get("max_count").and_then(Value::as_int).unwrap_or(1).max(1) as u32,
                    cooldown_ticks: rep.get("cooldown_ticks").and_then(Value::as_int).unwrap_or(0),
                    count_on_select: rep.get("count_on_select").and_then(Value::as_bool).unwrap_or(true),
                };
            }
            if let Some(el) = n.get("eligibility") {
                nd.eligibility = parse_cond(el)?;
            }
            if let Some(efs) = n.get("start_effects").and_then(Value::as_list) {
                for ef in efs {
                    nd.start_effects.push(parse_effect(ef)?);
                }
            }
            if let Some(outs) = n.get("outcomes").and_then(Value::as_list) {
                for o in outs {
                    let oid = nexus::message::req_str(o, "id")?;
                    let when = match o.get("when") {
                        Some(w) => parse_cond(w)?,
                        None => CondExpr::Lit(TriBool::True),
                    };
                    let order = o.get("order").and_then(Value::as_int);
                    let mut effects = Vec::new();
                    if let Some(efs) = o.get("effects").and_then(Value::as_list) {
                        for ef in efs {
                            effects.push(parse_effect(ef)?);
                        }
                    }
                    nd.outcomes.push(OutcomeDef { id: oid, when, order, effects });
                }
            }
            if let Some(vis) = n.get("visibility_policy").and_then(Value::as_str) {
                nd.visibility_policy = vis.into();
            }
            g.add_node(nd);
        }
    }
    if let Some(edges) = v.get("edges").and_then(Value::as_list) {
        for e in edges {
            let eid = nexus::message::req_str(e, "id")?;
            let src = nexus::message::req_str(e, "source")?;
            let dst = nexus::message::req_str(e, "target")?;
            let kind = match nexus::message::req_str(e, "kind")?.as_str() {
                "requires" => EdgeKind::Requires,
                "enables" => EdgeKind::Enables,
                "excludes" => EdgeKind::Excludes,
                "invalidates" => EdgeKind::Invalidates,
                "suspends" => EdgeKind::Suspends,
                "resumes" => EdgeKind::Resumes,
                "escalates" => EdgeKind::Escalates,
                "resolves" => EdgeKind::Resolves,
                "recontextualizes" => EdgeKind::Recontextualizes,
                other => return Err(NexusError::new(ErrorCode::InvalidSchema, format!("unknown edge kind {other:?}"))),
            };
            g.add_edge(EdgeDef {
                id: eid,
                source_node: src,
                target_node: dst,
                source_outcome: e.get("source_outcome").and_then(Value::as_str).map(str::to_string),
                kind,
                token: e.get("token").and_then(Value::as_str).map(str::to_string),
                urgency_delta: e.get("urgency_delta").and_then(Value::as_int).unwrap_or(0),
            });
        }
    }
    if let Some(cons) = v.get("constraints").and_then(Value::as_list) {
        for c in cons {
            g.add_constraint(ConstraintDef {
                id: nexus::message::req_str(c, "id")?,
                target_node: c.get("target_node").and_then(Value::as_str).map(str::to_string),
                condition: match c.get("condition") {
                    Some(x) => parse_cond(x)?,
                    None => CondExpr::Lit(TriBool::True),
                },
                hard: c.get("hard").and_then(Value::as_bool).unwrap_or(true),
                soft_penalty: c.get("soft_penalty").and_then(Value::as_int).unwrap_or(0),
                reason_code: c.get("reason_code").and_then(Value::as_str).unwrap_or("CONSTRAINT_BLOCKED").into(),
            });
        }
    }
    if let Some(obs) = v.get("obligations").and_then(Value::as_list) {
        for o in obs {
            let mut esc = Vec::new();
            if let Some(es) = o.get("escalation").and_then(Value::as_list) {
                for step in es {
                    esc.push(EscalationStep {
                        id: nexus::message::req_str(step, "id")?,
                        after_ticks: nexus::message::req_int(step, "after_ticks")?,
                        urgency_delta: step.get("urgency_delta").and_then(Value::as_int).unwrap_or(0),
                        target_node: step.get("target_node").and_then(Value::as_str).map(str::to_string),
                        activate_gate: step.get("activate_gate").and_then(Value::as_str).map(str::to_string),
                    });
                }
            }
            g.add_obligation(ObligationDef {
                id: nexus::message::req_str(o, "id")?,
                open_on: nexus::message::req_str(o, "open_on")?,
                permitted_dispositions: o
                    .get("permitted_dispositions")
                    .and_then(Value::as_list)
                    .map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_default(),
                deadline_ticks: o.get("deadline_ticks").and_then(Value::as_int).unwrap_or(20),
                escalation: esc,
                closure_required: o.get("closure_required").and_then(Value::as_bool).unwrap_or(true),
            });
        }
    }
    if let Some(ogs) = v.get("outcome_groups").and_then(Value::as_list) {
        for og in ogs {
            let members = og
                .get("members")
                .and_then(Value::as_list)
                .map(|l| {
                    l.iter()
                        .filter_map(|m| Some((m.get("node")?.as_str()?.to_string(), m.get("outcome")?.as_str()?.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            g.outcome_groups.push(OutcomeGroupDef {
                id: nexus::message::req_str(og, "id")?,
                min_count: og.get("min_count").and_then(Value::as_int).unwrap_or(1) as usize,
                max_count: og.get("max_count").and_then(Value::as_int).unwrap_or(1) as usize,
                member_outcomes: members,
            });
        }
    }
    Ok(g)
}

pub fn parse_cond(v: &Value) -> Result<CondExpr> {
    let op = nexus::message::req_str(v, "op")?;
    match op.as_str() {
        "lit" => match v.get("value").and_then(Value::as_str) {
            Some("true") => Ok(CondExpr::Lit(TriBool::True)),
            Some("false") => Ok(CondExpr::Lit(TriBool::False)),
            Some("unknown") => Ok(CondExpr::Lit(TriBool::Unknown)),
            _ => Err(NexusError::new(ErrorCode::InvalidSchema, "lit.value must be true|false|unknown")),
        },
        "all" => {
            let args = v.get("args").and_then(Value::as_list).ok_or_else(|| NexusError::new(ErrorCode::InvalidSchema, "all.args must be list"))?;
            Ok(CondExpr::All(args.iter().map(parse_cond).collect::<Result<_>>()?))
        }
        "any" => {
            let args = v.get("args").and_then(Value::as_list).ok_or_else(|| NexusError::new(ErrorCode::InvalidSchema, "any.args must be list"))?;
            Ok(CondExpr::Any(args.iter().map(parse_cond).collect::<Result<_>>()?))
        }
        "not" => Ok(CondExpr::Not(Box::new(parse_cond(nexus::message::req(v, "arg")?)?))),
        "available" => Ok(CondExpr::EntityAvailable { role: nexus::message::req_str(v, "role")? }),
        "knows" => Ok(CondExpr::ObserverKnows { observer_role: nexus::message::req_str(v, "observer")?, fact_id: nexus::message::req_str(v, "fact")? }),
        "relationship_at_least" => Ok(CondExpr::RelationshipAtLeast {
            source_role: nexus::message::req_str(v, "source")?,
            target_role: nexus::message::req_str(v, "target")?,
            dimension: nexus::message::req_str(v, "dimension")?,
            min_value: nexus::message::req_int(v, "value")?,
        }),
        "fact_equals" => Ok(CondExpr::WorldFactEquals { key: nexus::message::req_str(v, "key")?, value: nexus::message::req(v, "value")?.clone() }),
        "event_occurred" => Ok(CondExpr::EventOccurred { event_type: nexus::message::req_str(v, "event_type")? }),
        "event_within" => Ok(CondExpr::EventWithin { event_type: nexus::message::req_str(v, "event_type")?, ticks: nexus::message::req_int(v, "ticks")? }),
        "attr_equals" => Ok(CondExpr::EntityAttrEquals { role: nexus::message::req_str(v, "role")?, key: nexus::message::req_str(v, "key")?, value: nexus::message::req(v, "value")?.clone() }),
        "outcome_is" => Ok(CondExpr::NodeOutcomeIs { node_id: nexus::message::req_str(v, "node")?, outcome_id: nexus::message::req_str(v, "outcome")? }),
        "obligation_is" => Ok(CondExpr::ObligationIs { obligation_def_id: nexus::message::req_str(v, "obligation")?, status: obligation_status(v)? }),
        "latest_obligation_is" => Ok(CondExpr::LatestObligationIs { obligation_def_id: nexus::message::req_str(v, "obligation")?, status: obligation_status(v)? }),
        "gate_active" => Ok(CondExpr::GateActive { gate_id: nexus::message::req_str(v, "gate_id")? }),
        "has_assertion" => Ok(CondExpr::HasAssertion { proposition: nexus::message::req_str(v, "proposition")? }),
        "disclosed" => Ok(CondExpr::AudienceDisclosed { audience_id: nexus::message::req_str(v, "audience")?, content_ref: nexus::message::req_str(v, "content")? }),
        "tick_at_least" => Ok(CondExpr::TickAtLeast(nexus::message::req_int(v, "tick")?)),
        "all_obligations_disposed" => Ok(CondExpr::AllObligationsDisposed),
        "request_result_is" => Ok(CondExpr::RequestResultIs { expected: nexus::message::req_str(v, "value")? }),
        other => Err(NexusError::new(ErrorCode::InvalidSchema, format!("unknown condition op {other:?}"))),
    }
}

fn obligation_status(v: &Value) -> Result<ObligationStatus> {
    Ok(match v.get("status").and_then(Value::as_str).unwrap_or("open") {
        "open" => ObligationStatus::Open,
        "suspended" => ObligationStatus::Suspended,
        "fulfilled" => ObligationStatus::Fulfilled,
        "broken" => ObligationStatus::Broken,
        "waived" => ObligationStatus::Waived,
        "invalidated" => ObligationStatus::Invalidated,
        other => return Err(NexusError::new(ErrorCode::InvalidSchema, format!("unknown obligation status {other:?}"))),
    })
}

fn parse_effect(v: &Value) -> Result<NarrativeEffect> {
    let ty = nexus::message::req_str(v, "type")?;
    match ty.as_str() {
        "establish_assertion" => Ok(NarrativeEffect::EstablishAssertion {
            proposition: nexus::message::req_str(v, "proposition")?,
            perspective: v.get("perspective").and_then(Value::as_str).unwrap_or("narrator").into(),
        }),
        "open_obligation" => Ok(NarrativeEffect::OpenObligation { obligation_def_id: nexus::message::req_str(v, "obligation")? }),
        "dispose_obligation" => Ok(NarrativeEffect::DisposeObligation {
            obligation_def_id: nexus::message::req_str(v, "obligation")?,
            disposition: nexus::message::req_str(v, "disposition")?,
            terminal_status: match v.get("status").and_then(Value::as_str).unwrap_or("fulfilled") {
                "broken" => ObligationStatus::Broken,
                "waived" => ObligationStatus::Waived,
                "invalidated" => ObligationStatus::Invalidated,
                _ => ObligationStatus::Fulfilled,
            },
        }),
        "request_world_action" => Ok(NarrativeEffect::RequestWorldAction {
            action_type: nexus::message::req_str(v, "action")?,
            actor_role: v.get("actor").and_then(Value::as_str).map(str::to_string),
            parameters: v.get("parameters").cloned().unwrap_or(Value::Map(BTreeMap::new())),
        }),
        "request_disclosure" => Ok(NarrativeEffect::RequestDisclosure {
            audience_id: nexus::message::req_str(v, "audience")?,
            content_ref: nexus::message::req_str(v, "content")?,
            parameters: v.get("parameters").cloned().unwrap_or(Value::Map(BTreeMap::new())),
        }),
        "set_gate" => Ok(NarrativeEffect::SetGate { gate_id: nexus::message::req_str(v, "gate")? }),
        "clear_gate" => Ok(NarrativeEffect::ClearGate { gate_id: nexus::message::req_str(v, "gate")? }),
        "supersede_assertion" => Ok(NarrativeEffect::SupersedeAssertion {
            old_proposition: nexus::message::req_str(v, "old")?,
            new_proposition: nexus::message::req_str(v, "new")?,
            perspective: v.get("perspective").and_then(Value::as_str).unwrap_or("narrator").into(),
        }),
        "request_host_task" => Ok(NarrativeEffect::RequestHostTask {
            task_type: nexus::message::req_str(v, "task")?,
            parameters: v.get("parameters").cloned().unwrap_or(Value::Map(BTreeMap::new())),
        }),
        "adjust_urgency" => Ok(NarrativeEffect::AdjustUrgency { node_id: nexus::message::req_str(v, "node")?, delta: nexus::message::req_int(v, "delta")? }),
        other => Err(NexusError::new(ErrorCode::InvalidSchema, format!("unknown narrative effect type {other:?}"))),
    }
}
