//! Authoring project model, atomic edit transactions, undo/redo, layout isolation,
//! reference repair, external conflict detection, crash recovery journal, and schema migration
//! (spec 4, 5, 24, S-01..S-08, S-28, S-30).

use nexus::{json, ErrorCode, NexusError, QualifiedId, Result, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectManifest {
    pub project_id: String,
    pub format_version: i64,
    pub pack_id: String,
    pub pack_version: String,
    pub target_cng_version: String,
    pub required_capabilities: BTreeSet<String>,
    pub required_extensions: BTreeSet<String>,
}

impl ProjectManifest {
    pub fn new(project_id: &str, pack_id: &str, pack_version: &str) -> Self {
        ProjectManifest {
            project_id: project_id.into(),
            format_version: 1,
            pack_id: pack_id.into(),
            pack_version: pack_version.into(),
            target_cng_version: "1.0".into(),
            required_capabilities: BTreeSet::from([nexus::cap::STATE_QUERY.into(), nexus::cap::HISTORY_READ.into()]),
            required_extensions: BTreeSet::new(),
        }
    }
}

/// Visual layout stored strictly separately from semantic definitions (AUT-005, S-04).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutDoc {
    pub node_positions: BTreeMap<String, (i64, i64)>,
}

impl LayoutDoc {
    pub fn move_node(&mut self, node_id: &str, x: i64, y: i64) {
        self.node_positions.insert(node_id.into(), (x, y));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceDocument {
    pub id: String,
    pub kind: String,
    pub source_path: String,
    pub schema_version: i64,
    pub revision: u64,
    pub body: Value,
}

impl SourceDocument {
    pub fn content_hash(&self) -> String {
        json::hash(&self.body)
    }
}

/// Atomic multi-document edit command supporting undo/redo (spec 5, S-05, S-06).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditCommand {
    pub command_id: String,
    pub updates: BTreeMap<String, Option<SourceDocument>>, // None = delete
    pub before: BTreeMap<String, Option<SourceDocument>>,
}

/// Rejects path traversal escaping the project root (spec 4, 26).
pub fn validate_relative_path(path: &str) -> Result<()> {
    if path.is_empty() || path.starts_with('/') || path.starts_with('\\') || path.contains(':') {
        return Err(NexusError::new(ErrorCode::InvalidSchema, format!("absolute path forbidden: {path:?}")));
    }
    if path.split(&['/', '\\'][..]).any(|seg| seg == "..") {
        return Err(NexusError::new(ErrorCode::InvalidSchema, format!("path traversal forbidden: {path:?}")));
    }
    Ok(())
}

/// The authoring workspace owning source documents, separate layout, undo/redo, and recovery journal.
#[derive(Clone, Debug)]
pub struct AuthoringProject {
    pub manifest: ProjectManifest,
    pub documents: BTreeMap<String, SourceDocument>,
    pub layout: LayoutDoc,
    undo_stack: Vec<EditCommand>,
    redo_stack: Vec<EditCommand>,
    /// Last saved disk hash per document ID for external-conflict detection (S-07).
    disk_hashes: BTreeMap<String, String>,
    /// Uncommitted crash-recovery journal entries (S-30).
    recovery_journal: Vec<Value>,
}

impl AuthoringProject {
    pub fn new(manifest: ProjectManifest) -> Self {
        AuthoringProject {
            manifest,
            documents: BTreeMap::new(),
            layout: LayoutDoc::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            disk_hashes: BTreeMap::new(),
            recovery_journal: Vec::new(),
        }
    }

    pub fn add_document(&mut self, doc: SourceDocument) -> Result<()> {
        validate_relative_path(&doc.source_path)?;
        QualifiedId::parse(&doc.id)?;
        let hash = doc.content_hash();
        self.disk_hashes.insert(doc.id.clone(), hash);
        self.documents.insert(doc.id.clone(), doc);
        Ok(())
    }

    /// Canonical semantic hash over all documents — completely independent of `self.layout` (S-04).
    pub fn semantic_hash(&self) -> String {
        let m: BTreeMap<nexus::Text, Value> = self.documents.iter().map(|(k, d)| (k.into(), d.body.clone())).collect();
        json::hash(&Value::Map(m.into()))
    }

    /// Applies a multi-document edit atomically: validates every document before mutating,
    /// rolling back completely on any failure (spec 5, S-05).
    pub fn apply_edit(&mut self, command_id: &str, updates: BTreeMap<String, Option<SourceDocument>>) -> Result<()> {
        // Pre-validate all proposed updates
        for (id, maybe_doc) in &updates {
            QualifiedId::parse(id)?;
            if let Some(doc) = maybe_doc {
                validate_relative_path(&doc.source_path)?;
                if &doc.id != id {
                    return Err(NexusError::new(ErrorCode::InvalidSchema, format!("document id mismatch {id} vs {}", doc.id)));
                }
            }
        }
        let mut before = BTreeMap::new();
        for (id, maybe_doc) in &updates {
            before.insert(id.clone(), self.documents.get(id).cloned());
            match maybe_doc {
                Some(doc) => {
                    self.documents.insert(id.clone(), doc.clone());
                }
                None => {
                    self.documents.remove(id);
                }
            }
        }
        let cmd = EditCommand { command_id: command_id.into(), updates, before };
        self.recovery_journal.push(Value::map([("command_id", command_id.into()), ("semantic_hash", self.semantic_hash().as_str().into())]));
        self.undo_stack.push(cmd);
        self.redo_stack.clear();
        Ok(())
    }

    /// Undoes the last atomic edit command, restoring exact prior document hashes (S-06).
    pub fn undo(&mut self) -> Result<bool> {
        let Some(cmd) = self.undo_stack.pop() else { return Ok(false) };
        for (id, prev) in &cmd.before {
            match prev {
                Some(doc) => {
                    self.documents.insert(id.clone(), doc.clone());
                }
                None => {
                    self.documents.remove(id);
                }
            }
        }
        self.redo_stack.push(cmd);
        Ok(true)
    }

    /// Redoes the last undone command (S-06).
    pub fn redo(&mut self) -> Result<bool> {
        let Some(cmd) = self.redo_stack.pop() else { return Ok(false) };
        for (id, next) in &cmd.updates {
            match next {
                Some(doc) => {
                    self.documents.insert(id.clone(), doc.clone());
                }
                None => {
                    self.documents.remove(id);
                }
            }
        }
        self.undo_stack.push(cmd);
        Ok(true)
    }

    /// Detects external file modifications before saving (spec 5, S-07).
    pub fn check_external_conflict(&self, doc_id: &str, current_disk_hash: &str) -> Result<()> {
        if let Some(expected) = self.disk_hashes.get(doc_id) {
            if expected != current_disk_hash {
                return Err(NexusError::new(
                    ErrorCode::RevisionConflict,
                    format!("external conflict on {doc_id}: expected disk hash {expected}, found {current_disk_hash}"),
                ));
            }
        }
        Ok(())
    }

    /// Renames a definition ID across all documents atomically without creating duplicate IDs (spec 5, S-08).
    pub fn rename_definition(&mut self, old_id: &str, new_id: &str) -> Result<()> {
        QualifiedId::parse(new_id)?;
        if self.documents.contains_key(new_id) {
            return Err(NexusError::new(ErrorCode::DuplicateConflict, format!("target id {new_id} already exists")));
        }
        let mut updates: BTreeMap<String, Option<SourceDocument>> = BTreeMap::new();
        for (id, doc) in &self.documents {
            let replaced_body = replace_str_recursive(&doc.body, old_id, new_id);
            if id == old_id {
                updates.insert(old_id.into(), None);
                let mut renamed = doc.clone();
                renamed.id = new_id.into();
                renamed.body = replaced_body;
                renamed.revision += 1;
                updates.insert(new_id.into(), Some(renamed));
            } else if replaced_body != doc.body {
                let mut updated = doc.clone();
                updated.body = replaced_body;
                updated.revision += 1;
                updates.insert(id.clone(), Some(updated));
            }
        }
        self.apply_edit(&format!("rename:{old_id}->{new_id}"), updates)
    }

    /// Exports crash-recovery journal snapshot of uncommitted edits (S-30).
    pub fn export_recovery_journal(&self) -> String {
        let docs: BTreeMap<nexus::Text, Value> = self
            .documents
            .iter()
            .map(|(k, d)| {
                (
                    k.into(),
                    Value::map([
                        ("id", d.id.as_str().into()),
                        ("kind", d.kind.as_str().into()),
                        ("source_path", d.source_path.as_str().into()),
                        ("schema_version", d.schema_version.into()),
                        ("revision", (d.revision as i64).into()),
                        ("body", d.body.clone()),
                    ]),
                )
            })
            .collect();
        let body = Value::map([("documents", Value::Map(docs.into())), ("entries", Value::List(self.recovery_journal.clone()))]);
        let checksum = json::hash(&body);
        json::encode(&Value::map([("body", body), ("checksum", checksum.as_str().into())]))
    }

    /// Restores uncommitted edits from a crash-recovery journal without corrupting originals on failure (S-30).
    pub fn recover_from_journal(&mut self, journal_json: &str) -> Result<()> {
        let v = json::parse(journal_json)?;
        let body = nexus::message::req(&v, "body")?;
        let checksum = nexus::message::req_str(&v, "checksum")?;
        if json::hash(body) != checksum {
            return Err(NexusError::new(ErrorCode::InvalidSchema, "recovery journal checksum mismatch"));
        }
        let docs_map = nexus::message::req(body, "documents")?
            .as_map()
            .ok_or_else(|| NexusError::new(ErrorCode::InvalidSchema, "documents must be map"))?;
        let mut recovered = BTreeMap::new();
        for (k, dv) in docs_map {
            let doc = SourceDocument {
                id: nexus::message::req_str(dv, "id")?,
                kind: nexus::message::req_str(dv, "kind")?,
                source_path: nexus::message::req_str(dv, "source_path")?,
                schema_version: nexus::message::req_int(dv, "schema_version")?,
                revision: nexus::message::req_int(dv, "revision")? as u64,
                body: nexus::message::req(dv, "body")?.clone(),
            };
            recovered.insert(k.to_string(), doc);
        }
        self.documents = recovered;
        Ok(())
    }

    /// Semantic diff between two projects, ignoring layout-only changes (spec 24).
    pub fn semantic_diff(&self, other: &AuthoringProject) -> Vec<String> {
        let mut diffs = Vec::new();
        for (id, doc) in &self.documents {
            match other.documents.get(id) {
                None => diffs.push(format!("removed {id}")),
                Some(od) if od.content_hash() != doc.content_hash() => diffs.push(format!("modified {id}")),
                _ => {}
            }
        }
        for id in other.documents.keys() {
            if !self.documents.contains_key(id) {
                diffs.push(format!("added {id}"));
            }
        }
        diffs
    }

    /// Migrates project on a copy to `target_version`; rejects incompatible versions without altering `self` (S-28).
    pub fn migrate_copy(&self, target_version: i64) -> Result<AuthoringProject> {
        if target_version < self.manifest.format_version || target_version > 2 {
            return Err(NexusError::new(
                ErrorCode::IncompatibleVersion,
                format!("no migration path from format {} to {target_version}", self.manifest.format_version),
            ));
        }
        let mut copy = self.clone();
        copy.manifest.format_version = target_version;
        for doc in copy.documents.values_mut() {
            doc.schema_version = target_version;
        }
        Ok(copy)
    }
}

fn replace_str_recursive(v: &Value, old: &str, new: &str) -> Value {
    match v {
        Value::Str(s) if s == old => Value::Str(new.into()),
        Value::List(l) => Value::List(l.iter().map(|x| replace_str_recursive(x, old, new)).collect()),
        Value::Map(m) => Value::Map(m.iter().map(|(k, x)| (k.clone(), replace_str_recursive(x, old, new))).collect()),
        other => other.clone(),
    }
}
