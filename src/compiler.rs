//! Deterministic CNG content compiler, cross-engine schema registry, cycle analysis,
//! canonical portable packages, and verified binary package format (spec 6, 16, 17, 18, S-01..S-19, S-27, S-29).

use crate::project::AuthoringProject;
use nexus::{json, ErrorCode, NexusError, QualifiedId, Result, Value};
use omen::schema::{ContentPack, EdgeKind, GraphDef};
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
                nexus::cap::STATE_QUERY.into(),
                nexus::cap::HISTORY_READ.into(),
                nexus::cap::ACTION_SUBMIT.into(),
                nexus::cap::PRESENTATION_DISCLOSE.into(),
            ]),
            extensions: BTreeSet::new(),
            entity_types: BTreeSet::from(["individual".into(), "place".into(), "institution".into(), "generic".into()]),
            resource_types: BTreeSet::new(),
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
    pub definitions: BTreeMap<nexus::Text, Value>,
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
            ("definitions", Value::Map(self.definitions.clone().into())),
            (
                "dependency_index",
                Value::Map(
                    self.dependency_index
                        .iter()
                        .map(|(k, v)| (k.into(), Value::List(v.iter().map(|s| s.as_str().into()).collect())))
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
                dependency_index.insert(k.to_string(), deps);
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
            ("definitions", Value::Map(self.definitions.clone().into())),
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
        pack.schema_version = crate::narrative::pack_schema_version(self.definitions.values().cloned());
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
        let mut definitions: BTreeMap<nexus::Text, Value> = BTreeMap::new();
        let mut dep_index: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut pack = ContentPack::new(&man.pack_id, &man.pack_version);
        pack.required_capabilities = man.required_capabilities.clone();

        for (id, doc) in &project.documents {
            symbols.insert(id.clone());
            definitions.insert(id.into(), doc.body.clone());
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

pub use omen::load::{parse_cond, parse_graph_def};
