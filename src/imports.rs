//! Reusable content: the packages a project imports, the lock that pins them, and the project's own manifest
//! (SCRIBE specification 4 and 16; NEXUS specification 15; authoring guidance AA-011, AA-012, AA-020 to AA-028).
//!
//! A project names what it imports in `imports`:
//!
//! ```json
//! "imports": [{"package": "shared:base", "version": "1.0.0", "path": "packages/base"}]
//! ```
//!
//! - `package` is the package's id, `version` the exact version the project requires (NEXUS's registry pins a
//!   dependency to one version; a range is not a thing it knows), and `path` the folder inside the project that
//!   holds the package's export: what `scribe export` wrote for it. The path is relative, with `/` separators, and
//!   does not leave the project (SCRIBE 4).
//! - An export folder holds the package's manifest ([`MANIFEST_FILE`], a `nexus::ContentManifest`: its id, version,
//!   pinned dependencies, the hash of every definition file and a section per engine), the lock of its own
//!   dependencies ([`LOCK_FILE`], their manifests in resolved order) and its files. A dependency of an imported
//!   package comes from the project's own imports or from that package's lock.
//!
//! Nothing here decides what a dependency graph means. NEXUS does: `ContentRegistry::resolve` refuses a missing
//! dependency, another version and a cycle, and gives the order; `ContentRegistry::lockfile_hash` is the lock's hash;
//! `ContentRegistry::validate_definitions` holds a folder to its manifest; `Vocabulary::add_file` merges a symbol
//! file whole or not at all and refuses a second definition under one name. This module reads the folders, hands
//! them over, and turns each refusal into a finding that names both sides. Nothing is ever replaced.
//!
//! One second definition is not NEXUS's to refuse. An entity type's attributes are symbols of their own, each
//! naming its type, so the type's own symbol is the same whatever attributes a definition lists. A project that
//! defines an imported entity type again with another attribute list is held to the imported list by
//! `symbols::project_vocabulary_detailed`, with a finding of the same shape ([`attribute_list_conflict`]).
//!
//! What an import brings is the shared vocabulary of its package: its definitions of what exists (entity types and
//! their attributes, resources, units, relationship kinds, event types, predicates, capabilities and the other
//! kinds). An imported definition keeps its owner, version and hash (AA-020, AA-021), is told from a local one
//! (AA-022) and takes part in the project as a definition: the engines compile it as they compile a local one, so a
//! project can hold an imported resource or instantiate an imported entity type. An imported action is a signature:
//! what carries it out (a world action's effects, an actor action's plan terms) stays in its owner's packages.
//! Rules, graphs and actors are not imported.

use crate::workspace::{list, pretty, text, write_atomic};
use crate::world::{Diagnostic, Severity};
use crate::Build;
use nexus::{json, ContentManifest, ContentRegistry, ErrorCode, NexusError, QualifiedId, Symbol, SymbolKind, Value, Vocabulary};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The manifest of an exported package: a `nexus::ContentManifest` as JSON (NEXUS 15).
pub const MANIFEST_FILE: &str = "blackaxiom.manifest.json";
/// The lock of a package's dependencies: beside `project.json` it pins what the project builds against, and in an
/// export it travels with the package (SCRIBE 4: "Pin dependency versions and hashes in `cng.lock`"). The file holds
/// JSON under [`LOCK_FORMAT`].
pub const LOCK_FILE: &str = "cng.lock";
pub const LOCK_FORMAT: &str = "blackaxiom.lock";
pub const LOCK_FORMAT_VERSION: i64 = 1;
/// The key under which a composed document carries what its imports resolved to (see [`Resolution::compose`]).
pub const RESOLVED_KEY: &str = "imports_resolved";

/// What a project's imports resolved to.
#[derive(Clone, Debug, Default)]
pub struct Resolution {
    /// The dependencies in NEXUS's resolved order, each as its own manifest states it. Empty when the set does not
    /// resolve.
    pub packages: Vec<ContentManifest>,
    /// NEXUS's lock hash over `packages`.
    pub lockfile_hash: String,
    /// The symbol files that loaded, in the order they were merged.
    pub files: Vec<Value>,
    /// The imported symbols, each under its owner, version and hash.
    pub vocabulary: Vocabulary,
    /// Every refusal, as data: `code`, `path`, `message` and the names, versions and hashes of both sides.
    pub findings: Vec<Value>,
    /// The same refusals as diagnostics of the build. A finding about a local definition that conflicts with an
    /// imported one is reported by the vocabulary at the definition and is not repeated here.
    pub diagnostics: Vec<Diagnostic>,
}

fn field(m: &mut BTreeMap<nexus::Text, Value>, key: &str, value: impl Into<Value>) {
    m.insert(key.into(), value.into());
}

impl Resolution {
    fn refuse(&mut self, code: &str, path: String, message: String, fields: &[(&str, &str)]) {
        let mut m = BTreeMap::new();
        field(&mut m, "code", code);
        field(&mut m, "severity", "error");
        field(&mut m, "path", path.as_str());
        field(&mut m, "message", message.as_str());
        for (k, v) in fields {
            field(&mut m, k, *v);
        }
        let related: Vec<String> = fields.iter().map(|(k, v)| if *v == "" { k.to_string() } else { format!("{k} {v}") }).collect();
        self.findings.push(Value::Map(m.into()));
        let repair = (code == "LOCK_MISMATCH").then(|| "`scribe lock` (the studio's Accept lock button) accepts the change; nothing else is written".to_string());
        self.diagnostics.push(Diagnostic { related, repair, ..Diagnostic::new(Severity::Error, "imports", code, path, message) });
    }

    /// The lock of these dependencies: their manifests in resolved order under NEXUS's lock hash.
    pub fn lock(&self, package: &str) -> Value {
        Value::map([
            ("format", LOCK_FORMAT.into()),
            ("format_version", LOCK_FORMAT_VERSION.into()),
            ("package", package.into()),
            ("lockfile_hash", self.lockfile_hash.as_str().into()),
            ("packages", Value::List(self.packages.iter().map(ContentManifest::to_value).collect())),
        ])
    }

    /// The document the compilers read: the project's own, with each imported definition of what exists placed in
    /// its section (where the project does not define that name itself) and what the imports resolved to under
    /// [`RESOLVED_KEY`]: the symbol files that loaded, and which section entries are imported. A project without
    /// imports composes to itself.
    pub fn compose(&self, doc: &Value) -> Value {
        if self.files.is_empty() {
            return doc.clone();
        }
        let Value::Map(mut out) = doc.clone() else { return doc.clone() };
        let mut placed: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        let local = |section: &str, id: &str| list(doc, section).iter().any(|e| entry_id(e) == id);
        // The attributes an imported entity type declares, from the attribute symbols that say so (`of`).
        let attributes_of = |entity_type: &str| -> Vec<Value> {
            self.vocabulary
                .of_kind(SymbolKind::Attribute)
                .filter(|a| is_attribute_of(a, entity_type))
                .map(|a| {
                    let mut m = BTreeMap::new();
                    field(&mut m, "key", a.id.as_str());
                    for k in ["type", "unit"] {
                        if let Some(v) = a.definition.get(k) {
                            m.insert(k.into(), v.clone());
                        }
                    }
                    if let Some(label) = &a.label {
                        field(&mut m, "label", label.as_str());
                    }
                    Value::Map(m.into())
                })
                .collect()
        };
        for s in self.vocabulary.symbols() {
            let Some(section) = section_of(s) else { continue };
            if local(section, &s.id) {
                continue;
            }
            let mut m = s.definition.as_map().cloned().unwrap_or_default();
            field(&mut m, "id", s.id.as_str());
            if let Some(label) = &s.label {
                field(&mut m, "label", label.as_str());
            }
            if s.kind == SymbolKind::EntityType {
                m.insert("attributes".into(), Value::List(attributes_of(&s.id)));
            }
            let entries = out.entry(section.into()).or_insert_with(|| Value::List(Vec::new()));
            if let Value::List(l) = entries {
                l.push(Value::Map(m.into()));
            }
            placed.entry(section.to_string()).or_default().push(s.id.as_str().into());
        }
        out.insert(
            RESOLVED_KEY.into(),
            Value::map([("files", Value::List(self.files.clone())), ("entries", Value::Map(placed.into_iter().map(|(k, v)| (k.into(), Value::List(v))).collect()))]),
        );
        Value::Map(out)
    }
}

fn entry_id(entry: &Value) -> &str {
    match entry {
        Value::Str(s) => s.as_str(),
        other => {
            let id = text(other, "id");
            if id.is_empty() { text(other, "key") } else { id }
        }
    }
}

/// The project section an imported symbol's definition is placed in. An attribute that belongs to entity types is
/// placed with them; an action is a signature and is placed nowhere.
fn section_of(s: &Symbol) -> Option<&'static str> {
    Some(match s.kind {
        SymbolKind::EntityType => "entity_types",
        SymbolKind::Attribute if s.definition.get("of").is_none() => "attributes",
        SymbolKind::Attribute | SymbolKind::Action => return None,
        SymbolKind::Unit => "units",
        SymbolKind::Resource => "resources",
        SymbolKind::Relationship => "relationship_kinds",
        SymbolKind::Predicate => "predicates",
        SymbolKind::ResultType => "result_types",
        SymbolKind::Event => "event_types",
        SymbolKind::Capability => "capabilities",
        SymbolKind::AuthorityScope => "authority_scopes",
        SymbolKind::TimeType => "time_types",
        SymbolKind::ObserverPolicy => "observer_policies",
        SymbolKind::Transition => "transitions",
        // A plain mark is public vocabulary (SIGIL SG01): it is placed in the marks section so the studio and the
        // catalog read it as a definition, and no engine compiles it.
        SymbolKind::Mark => "marks",
    })
}

/// Whether an attribute symbol says it belongs to `entity_type` (its `of`: one name, or a list of names).
pub(crate) fn is_attribute_of(attribute: &Symbol, entity_type: &str) -> bool {
    match attribute.definition.get("of") {
        Some(Value::Str(t)) => t == entity_type,
        Some(Value::List(l)) => l.iter().any(|t| t.as_str() == Some(entity_type)),
        _ => false,
    }
}

/// The symbol files a composed document's imports resolved to, in merge order.
pub(crate) fn resolved_files(doc: &Value) -> &[Value] {
    doc.get(RESOLVED_KEY).map_or(&[], |r| list(r, "files"))
}

/// The section entries of a composed document that are imported definitions, as `section/id` paths.
pub(crate) fn resolved_entries(doc: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Some(Value::Map(sections)) = doc.get(RESOLVED_KEY).and_then(|r| r.get("entries")) {
        for (section, ids) in sections {
            for id in ids.as_list().unwrap_or(&[]).iter().filter_map(Value::as_str) {
                out.insert(format!("{section}/{id}"));
            }
        }
    }
    out
}

/// The finding for a definition NEXUS's vocabulary refused because another package already defines the name
/// differently: both owners, versions and hashes, from the refusal's own details.
pub(crate) fn definition_conflict(e: &NexusError, path: &str) -> (Value, String) {
    let d = |k: &str| e.details.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let message = format!(
        "{}: known from {} version {} (hash {}), offered by {} version {} (hash {}); the known definition stays",
        e.message,
        d("known_owner"),
        d("known_version"),
        d("known_hash"),
        d("offered_owner"),
        d("offered_version"),
        d("offered_hash")
    );
    let mut m = BTreeMap::new();
    field(&mut m, "code", "CONFLICTING_DEFINITION");
    field(&mut m, "severity", "error");
    field(&mut m, "path", path);
    field(&mut m, "message", message.as_str());
    field(&mut m, "nexus_code", e.code.as_str());
    for k in ["kind", "id", "known_owner", "known_version", "known_hash", "offered_owner", "offered_version", "offered_hash"] {
        field(&mut m, k, d(k).as_str());
    }
    (Value::Map(m.into()), message)
}

/// The finding for a local definition of an entity type an imported package owns that lists other attributes than
/// the owner's. NEXUS's vocabulary does not refuse it: an entity type's attributes are symbols of their own, each
/// naming its type, so the type's own symbol (and its hash) is the same whatever attributes a second definition
/// lists. The finding has the shape of [`definition_conflict`]: both owners and versions, and the hash of the known
/// symbol. No symbol is made of the offered definition, so it has no hash; what differs is given as the two lists.
pub(crate) fn attribute_list_conflict(known: &Symbol, known_attributes: &BTreeSet<String>, offered_owner: &str, offered_version: &str, offered_attributes: &BTreeSet<String>, path: &str) -> (Value, String) {
    let said = |names: &BTreeSet<String>| if names.is_empty() { "(none)".to_string() } else { format!("({})", names.iter().map(String::as_str).collect::<Vec<_>>().join(", ")) };
    let message = format!(
        "{} {} already has a different definition (owner {}), with the attributes {} where the definition offered lists {}: known from {} version {} (hash {}), offered by {} version {}; the known definition stays",
        known.kind.as_str(),
        known.id,
        known.owner,
        said(known_attributes),
        said(offered_attributes),
        known.owner,
        known.version,
        known.hash,
        offered_owner,
        offered_version
    );
    let mut m = BTreeMap::new();
    field(&mut m, "code", "CONFLICTING_DEFINITION");
    field(&mut m, "severity", "error");
    field(&mut m, "path", path);
    field(&mut m, "message", message.as_str());
    field(&mut m, "kind", known.kind.as_str());
    field(&mut m, "id", known.id.as_str());
    for (k, v) in [("known_owner", known.owner.as_str()), ("known_version", known.version.as_str()), ("known_hash", known.hash.as_str()), ("offered_owner", offered_owner), ("offered_version", offered_version), ("offered_hash", "")] {
        field(&mut m, k, v);
    }
    for (k, names) in [("known_attributes", known_attributes), ("offered_attributes", offered_attributes)] {
        field(&mut m, k, Value::List(names.iter().map(|n| Value::from(n.as_str())).collect()));
    }
    (Value::Map(m.into()), message)
}

/// A relative path inside the project, with `/` separators (SCRIBE 4: "Use relative paths with normalized
/// separators. Reject paths that escape the project root.").
fn inside_project(path: &str) -> bool {
    !path.is_empty() && !path.starts_with('/') && !path.contains('\\') && !path.contains(':') && path.split('/').all(|part| !part.is_empty() && part != ".." && part != ".")
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    json::parse(&text).map_err(|e| format!("{}: {}", path.display(), e.message))
}

/// The hash a manifest states for its whole content: the hash of its definition hashes by path.
pub fn content_hash(definitions: &BTreeMap<String, String>) -> String {
    json::hash(&Value::Map(definitions.iter().map(|(k, v)| (k.into(), v.as_str().into())).collect()))
}

/// One package folder the project imports, read.
struct Source {
    package: String,
    manifest: ContentManifest,
    /// The manifests its lock carries: its own dependencies.
    locked: Vec<ContentManifest>,
    /// Its symbol file, when the folder is what its manifest pins.
    symbols: Option<Value>,
}

/// Resolves the project's imports from its folder. `dir` is the folder that holds `project.json`; without it an
/// import cannot be read, and each one is reported.
pub fn resolve(dir: Option<&Path>, doc: &Value) -> Resolution {
    resolve_against(dir, doc, true)
}

fn resolve_against(dir: Option<&Path>, doc: &Value, hold_to_lock: bool) -> Resolution {
    let mut r = Resolution::default();
    let entries = list(doc, "imports");
    if entries.is_empty() {
        r.lockfile_hash = ContentRegistry::new().lockfile_hash().unwrap_or_default();
        if let (true, Some(dir)) = (hold_to_lock, dir) {
            check_lock(&mut r, dir);
        }
        return r;
    }
    let (project, project_version) = crate::symbols::project_owner_version(doc);

    // Read each import's folder.
    let mut sources: Vec<Source> = Vec::new();
    let mut required: BTreeMap<String, String> = BTreeMap::new();
    let mut named = BTreeSet::new();
    for (i, e) in entries.iter().enumerate() {
        let (package, version, rel) = (text(e, "package"), text(e, "version"), text(e, "path"));
        let path = if package.is_empty() { format!("imports/#{i}") } else { format!("imports/{package}") };
        if QualifiedId::parse(package).is_err() || version.is_empty() {
            r.refuse("INVALID_IMPORT", path, "an import names a package (namespace:name), the exact version it requires and the folder that holds it".into(), &[("package", package)]);
            continue;
        }
        if !named.insert(package.to_string()) {
            r.refuse("INVALID_IMPORT", path, format!("{package} is imported more than once"), &[("package", package)]);
            continue;
        }
        if !inside_project(rel) {
            r.refuse("INVALID_IMPORT", path, format!("the path {rel:?} of {package} must be a relative path inside the project, with / separators"), &[("package", package)]);
            continue;
        }
        let Some(dir) = dir else {
            r.refuse("NO_PROJECT_FOLDER", path, format!("{package} cannot be read: the document was built without the project's folder"), &[("package", package)]);
            continue;
        };
        let folder: PathBuf = rel.split('/').fold(dir.to_path_buf(), |p, part| p.join(part));
        let manifest = match read_json(&folder.join(MANIFEST_FILE)).and_then(|v| ContentManifest::from_value(&v).map_err(|e| format!("{}: {}", folder.join(MANIFEST_FILE).display(), e.message))) {
            Ok(m) => m,
            Err(why) => {
                r.refuse("MISSING_PACKAGE", path, format!("{package} {version} is not in {rel}: {why}"), &[("package", package), ("required_version", version)]);
                continue;
            }
        };
        if manifest.pack_id != package {
            r.refuse("INVALID_IMPORT", path, format!("{rel} holds {} {}, not {package}", manifest.pack_id, manifest.version), &[("package", package), ("found_package", &manifest.pack_id)]);
            continue;
        }
        required.insert(package.to_string(), version.to_string());
        // The folder is held to its manifest by NEXUS: every definition file present and of the pinned hash.
        let definitions: BTreeMap<nexus::Text, Value> = manifest.definitions.keys().filter(|p| inside_project(p)).filter_map(|p| Some((p.into(), read_json(&p.split('/').fold(folder.to_path_buf(), |f, part| f.join(part))).ok()?))).collect();
        let mut alone = ContentRegistry::new();
        let held = alone.add(manifest.clone()).and_then(|_| alone.validate_definitions(package, &definitions)).map_err(|e| e.message).and_then(|_| {
            if content_hash(&manifest.definitions) == manifest.content_hash {
                Ok(())
            } else {
                Err(format!("the content hash {} is not the hash of the definitions the manifest lists", manifest.content_hash))
            }
        });
        let symbols_path = manifest.engine_sections.get("nexus").map(|n| text(n, "symbols").to_string()).unwrap_or_default();
        let symbols = match held {
            Err(why) => {
                r.refuse("CONTENT_MISMATCH", path.clone(), format!("{rel} is not what the manifest of {package} {} pins: {why}", manifest.version), &[("package", package), ("version", &manifest.version)]);
                None
            }
            Ok(()) => match definitions.get(symbols_path.as_str()) {
                Some(file) => Some(file.clone()),
                None => {
                    r.refuse("INVALID_IMPORT", path.clone(), format!("the manifest of {package} names no symbol file among its definitions"), &[("package", package)]);
                    None
                }
            },
        };
        // The lock the package travels with carries its own dependencies.
        let mut locked = Vec::new();
        if folder.join(LOCK_FILE).exists() {
            match read_json(&folder.join(LOCK_FILE)).and_then(|v| list(&v, "packages").iter().map(|p| ContentManifest::from_value(p).map_err(|e| e.message)).collect::<Result<Vec<_>, _>>()) {
                Ok(l) => locked = l,
                Err(why) => r.refuse("INVALID_IMPORT", path.clone(), format!("the lock of {package} cannot be read: {why}"), &[("package", package)]),
            }
        }
        sources.push(Source { package: package.to_string(), manifest, locked, symbols });
    }

    // Every manifest on offer goes to NEXUS's registry once: the imported packages themselves, then what their
    // locks carry. A package offered again as another version or another content is named with both offers; the
    // first stays and the registry decides what that means for whoever needs the other.
    let mut registry = ContentRegistry::new();
    let mut known: BTreeMap<String, (ContentManifest, String)> = BTreeMap::new();
    let offers: Vec<(&ContentManifest, &str)> = sources.iter().map(|s| (&s.manifest, s.package.as_str())).chain(sources.iter().flat_map(|s| s.locked.iter().map(move |m| (m, s.package.as_str())))).collect();
    for (m, from) in offers {
        match known.get(&m.pack_id) {
            Some((k, _)) if k == m => {}
            Some((k, known_from)) => {
                let message = format!(
                    "{} is offered twice: version {} (content {}) from {known_from}, and version {} (content {}) from {from}; neither replaces the other",
                    m.pack_id, k.version, k.content_hash, m.version, m.content_hash
                );
                let fields = [("package", m.pack_id.as_str()), ("known_version", k.version.as_str()), ("known_hash", k.content_hash.as_str()), ("known_from", known_from.as_str()), ("offered_version", m.version.as_str()), ("offered_hash", m.content_hash.as_str()), ("offered_from", from)];
                r.refuse("CONFLICTING_PACKAGE", format!("imports/{from}"), message, &fields);
            }
            None => match registry.add(m.clone()) {
                Ok(()) => {
                    known.insert(m.pack_id.clone(), (m.clone(), from.to_string()));
                }
                Err(e) => r.refuse("INVALID_IMPORT", format!("imports/{from}"), e.message, &[("package", m.pack_id.as_str())]),
            },
        }
    }

    // NEXUS resolves the set with the project in it, so the versions the project requires are held too. The project
    // stands in under a content hash of its own name: its content is not built yet, and nothing depends on it.
    let mut order: Vec<String> = Vec::new();
    let mut resolved = false;
    match ContentManifest::new(&project, &project_version, "unbuilt") {
        Err(e) => r.refuse("INVALID_IMPORT", "project/id".into(), format!("a project that imports needs a package id (namespace:name): {}", e.message), &[]),
        Ok(mut own) => {
            own.dependencies = required.clone();
            let mut whole = registry.clone();
            match whole.add(own).and_then(|_| whole.resolve().map(|o| o.iter().map(|m| m.pack_id.clone()).collect::<Vec<_>>())) {
                Ok(o) => {
                    order = o.into_iter().filter(|id| *id != project).collect();
                    resolved = true;
                }
                Err(e) => {
                    let manifests: BTreeMap<&str, &ContentManifest> = known.iter().map(|(id, (m, _))| (id.as_str(), m)).collect();
                    refuse_resolution(&mut r, &e, &project, &required, &manifests);
                }
            }
        }
    }
    if resolved {
        r.packages = order.iter().filter_map(|id| known.get(id).map(|(m, _)| m.clone())).collect();
    }
    let mut deps = ContentRegistry::new();
    for m in &r.packages {
        let _ = deps.add(m.clone());
    }
    r.lockfile_hash = deps.lockfile_hash().unwrap_or_default();

    // The symbol files, merged by NEXUS in the resolved order (the order of `imports` when the set did not resolve).
    // A file loads whole or not at all; one that defines a known name differently is refused with both sides named.
    let mut ordered: Vec<&Source> = sources.iter().collect();
    if resolved {
        ordered.sort_by_key(|s| order.iter().position(|id| *id == s.package).unwrap_or(usize::MAX));
    }
    for s in ordered {
        let Some(file) = &s.symbols else { continue };
        match r.vocabulary.add_file(file) {
            Ok(()) => r.files.push(file.clone()),
            Err(e) if e.details.get("known_owner").is_some() => {
                let (finding, message) = definition_conflict(&e, &format!("imports/{}", s.package));
                r.findings.push(finding);
                r.diagnostics.push(Diagnostic { related: vec![format!("imports/{}", s.package), format!("{} {}", s.package, s.manifest.version)], ..Diagnostic::new(Severity::Error, "imports", "CONFLICTING_DEFINITION", format!("imports/{}", s.package), message) });
            }
            Err(e) => r.refuse("INVALID_IMPORT", format!("imports/{}", s.package), format!("the symbol file of {} does not load: {}", s.package, e.message), &[("package", s.package.as_str())]),
        }
    }

    // The lock beside the document holds the build to what was pinned (AA-027): a dependency that is no longer the
    // locked one is named with both, and accepting it is an explicit act ([`write_lock`]).
    if let (true, true, Some(dir)) = (hold_to_lock, resolved, dir) {
        check_lock(&mut r, dir);
    }
    r
}

fn check_lock(r: &mut Resolution, dir: &Path) {
    if !dir.join(LOCK_FILE).exists() {
        return;
    }
    match read_json(&dir.join(LOCK_FILE)) {
        Err(why) => r.refuse("LOCK_MISMATCH", LOCK_FILE.into(), format!("the lock cannot be read: {why}"), &[]),
        Ok(lock) => {
            for c in lock_changes(&lock, &r.packages) {
                let d = |k: &str| text(&c, k).to_string();
                let message = format!(
                    "{} is locked at version {} (content {}) and the import now holds version {} (content {}); `scribe lock` accepts the change",
                    d("package"),
                    if d("locked_version").is_empty() { "none".into() } else { d("locked_version") },
                    if d("locked_hash").is_empty() { "none".into() } else { d("locked_hash") },
                    if d("found_version").is_empty() { "none".into() } else { d("found_version") },
                    if d("found_hash").is_empty() { "none".into() } else { d("found_hash") }
                );
                let (package, lv, lh, fv, fh) = (d("package"), d("locked_version"), d("locked_hash"), d("found_version"), d("found_hash"));
                r.refuse("LOCK_MISMATCH", format!("imports/{package}"), message, &[("package", &package), ("locked_version", &lv), ("locked_hash", &lh), ("found_version", &fv), ("found_hash", &fh)]);
            }
        }
    }
}

/// Names what NEXUS's resolution refused. The refusal is the registry's; this finds the package and the dependency
/// it speaks of, so the finding can name them as data.
fn refuse_resolution(r: &mut Resolution, e: &NexusError, project: &str, required: &BTreeMap<String, String>, manifests: &BTreeMap<&str, &ContentManifest>) {
    let mut needs: Vec<(&str, &BTreeMap<String, String>)> = manifests.iter().map(|(id, m)| (*id, &m.dependencies)).collect();
    needs.push((project, required));
    needs.sort_by(|a, b| a.0.cmp(b.0));
    // An imported package's own trouble is reported at its import; the project's own at the import it requires.
    let at = |package: &str, dependency: &str| if package == project { format!("imports/{dependency}") } else { format!("imports/{package}") };
    for (package, deps) in &needs {
        for (dependency, version) in deps.iter() {
            match (e.code, manifests.get(dependency.as_str())) {
                (ErrorCode::UnknownReference, None) => {
                    let message = format!("{package} requires {dependency} {version}, and no import supplies it ({})", e.message);
                    return r.refuse("MISSING_DEPENDENCY", at(package, dependency), message, &[("package", package), ("requires", dependency), ("required_version", version)]);
                }
                (ErrorCode::IncompatibleVersion, Some(found)) if found.version != *version => {
                    let message = format!("{package} requires {dependency} {version}, and the import holds {} ({})", found.version, e.message);
                    return r.refuse("INCOMPATIBLE_VERSION", at(package, dependency), message, &[("package", package), ("requires", dependency), ("required_version", version), ("found_version", &found.version)]);
                }
                _ => {}
            }
        }
    }
    r.refuse("UNRESOLVED_IMPORTS", "imports".into(), format!("the imports do not resolve: {}", e.message), &[("nexus_code", e.code.as_str())]);
}

/// What differs between a lock and the dependencies as they resolve now: `{package, locked_version, locked_hash,
/// found_version, found_hash}` for each package that changed, came or went.
fn lock_changes(lock: &Value, packages: &[ContentManifest]) -> Vec<Value> {
    let locked: BTreeMap<&str, (&str, &str)> = list(lock, "packages").iter().map(|p| (text(p, "pack_id"), (text(p, "version"), text(p, "content_hash")))).collect();
    let found: BTreeMap<&str, (&str, &str)> = packages.iter().map(|m| (m.pack_id.as_str(), (m.version.as_str(), m.content_hash.as_str()))).collect();
    let ids: BTreeSet<&str> = locked.keys().chain(found.keys()).copied().collect();
    ids.into_iter()
        .filter(|id| locked.get(id) != found.get(id))
        .map(|id| {
            let (lv, lh) = locked.get(id).copied().unwrap_or(("", ""));
            let (fv, fh) = found.get(id).copied().unwrap_or(("", ""));
            Value::map([("package", id.into()), ("locked_version", lv.into()), ("locked_hash", lh.into()), ("found_version", fv.into()), ("found_hash", fh.into())])
        })
        .collect()
}

/// Pins the project to its imports as they resolve now: writes [`LOCK_FILE`] beside the document and returns
/// `{lock, changed}`, where `changed` lists what differs from the lock that was there. Refused, with nothing
/// written, when the imports do not resolve. A project that imports nothing and has no lock gets none.
pub fn write_lock(dir: &Path, doc: &Value) -> Result<Value, String> {
    let r = resolve_against(Some(dir), doc, false);
    if let Some(first) = r.diagnostics.first() {
        return Err(format!("{} problem(s) in the imports must be fixed before a lock is written (first: {}: {})", r.diagnostics.len(), first.path, first.message));
    }
    let (project, _) = crate::symbols::project_owner_version(doc);
    let lock = r.lock(&project);
    let path = dir.join(LOCK_FILE);
    let changed = if path.exists() { read_json(&path).map(|old| lock_changes(&old, &r.packages)).unwrap_or_default() } else { Vec::new() };
    if path.exists() || !r.packages.is_empty() {
        write_atomic(&path, &pretty(&lock))?;
    }
    Ok(Value::map([("lock", lock), ("changed", Value::List(changed))]))
}

/// The files an export holds besides the binary narrative package, by name, as the data they are written from: the
/// package of each engine the project uses, the symbol file and the actors' bindings. `scribe export` writes them
/// and the manifest pins them, so one list serves both.
pub fn export_documents(b: &Build, doc: &Value) -> Result<Vec<(String, Value)>, String> {
    let name = crate::export_name(doc);
    let mut out = Vec::new();
    if let Some(w) = &b.world {
        out.push((format!("{name}.edictpack.json"), w.package.as_ref().ok_or("the world did not compile")?.to_value()));
    }
    out.push((format!("{name}.symbols.json"), b.symbols.clone()));
    if let Some((readable, _)) = crate::bundle::readable_narrative(b) {
        out.push((format!("{name}.cngpack.json"), readable));
    }
    if let Some(a) = &b.actors {
        out.push((format!("{name}.animuspack.json"), a.package.as_ref().ok_or("the actors did not compile")?.to_value()));
        out.push((format!("{name}.actorbindings.json"), crate::actors::bindings(doc)));
    }
    if let Some(c) = &b.catalog {
        // The standalone public catalog (SIGIL S08): what the project declares, with the vocabulary its endpoints
        // resolve against pinned inside it, so a reader needs NEXUS alone.
        out.push((format!("{name}.sigil.json"), c.export_value(&crate::catalog::pinned_symbols(&b.composed))));
    }
    Ok(out)
}

/// The project's own manifest (NEXUS 15: "pack ID, version, schema versions, pinned dependencies, definition paths,
/// content hashes, required capabilities, extension IDs, and per-engine sections"): every exported definition file
/// by path with its hash, the imports as pinned dependencies, and a section per engine that says which file is its
/// package and what that package's own hash is.
pub fn manifest(b: &Build, doc: &Value) -> Result<ContentManifest, String> {
    let name = crate::export_name(doc);
    let (project, version) = crate::symbols::project_owner_version(doc);
    let documents = export_documents(b, doc)?;
    let definitions: BTreeMap<String, String> = documents.iter().map(|(path, v)| (path.clone(), json::hash(v))).collect();
    let mut m = ContentManifest::new(&project, &version, &content_hash(&definitions)).map_err(|e| format!("project/id: {}", e.message))?;
    m.definitions = definitions;
    for (_, v) in &documents {
        if let (Some(format), Some(n)) = (v.get("format").and_then(Value::as_str), v.get("format_version").and_then(Value::as_int)) {
            m.schema_versions.insert(format.to_string(), n);
        }
    }
    for e in list(doc, "imports") {
        if !text(e, "package").is_empty() {
            m.dependencies.insert(text(e, "package").to_string(), text(e, "version").to_string());
        }
    }
    m.add_engine_section("nexus", Value::map([("symbols", format!("{name}.symbols.json").as_str().into()), ("vocabulary_hash", b.symbols.get("hash").cloned().unwrap_or(Value::Null))]));
    if let Some(p) = b.world.as_ref().and_then(|w| w.package.as_ref()) {
        m.add_engine_section("edict", Value::map([("package", format!("{name}.edictpack.json").as_str().into()), ("package_hash", p.package_hash().into())]));
    }
    if let Some(p) = b.actors.as_ref().and_then(|a| a.package.as_ref()) {
        m.add_engine_section(
            "animus",
            Value::map([("package", format!("{name}.animuspack.json").as_str().into()), ("package_hash", p.package_hash().into()), ("bindings", format!("{name}.actorbindings.json").as_str().into())]),
        );
    }
    if let Some(p) = b.narrative.as_ref().and_then(|n| n.package.as_ref()) {
        let schema_version = crate::bundle::readable_narrative(b).and_then(|(pack, _)| pack.get("schema_version").and_then(Value::as_int)).unwrap_or(1);
        m.schema_versions.insert(crate::bundle::CONTENT_PACK_FORMAT.into(), schema_version);
        m.required_capabilities = p.required_capabilities.clone();
        m.extensions = p.required_extensions.iter().cloned().collect();
        // The binary package's own hash (the same bytes `write_export` writes, deterministically), so a reader can hold
        // the file it loads to what the manifest says, as it holds every definition file (NEXUS 15).
        let binary = p.encode_binary();
        m.add_engine_section(
            "omen",
            Value::map([
                ("package", format!("{name}.cngpack.json").as_str().into()),
                ("package_hash", p.package_hash.as_str().into()),
                ("schema_version", schema_version.into()),
                ("binary", format!("{name}.cngb").as_str().into()),
                ("binary_hash", json::sha256_hex(&binary).into()),
            ]),
        );
    }
    if let Some(c) = &b.catalog {
        let file = format!("{name}.sigil.json");
        let value = documents.iter().find(|(f, _)| *f == file).map(|(_, v)| v.clone()).unwrap_or(Value::Null);
        m.add_engine_section(
            "sigil",
            Value::map([
                ("catalog", file.as_str().into()),
                ("catalog_hash", json::hash(&value).into()),
                ("marks", (c.marks.len() as i64).into()),
                ("references", (c.references.iter().filter(|r| !r.retired && !c.private_scopes.contains(&r.scope)).count() as i64).into()),
                ("associations", (value.get("associations").and_then(Value::as_list).unwrap_or_default().len() as i64).into()),
            ]),
        );
    }
    Ok(m)
}
