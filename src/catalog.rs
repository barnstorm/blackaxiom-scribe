//! Semantic marks and associations: the catalog a SCRIBE project authors (SIGIL implementation plan S08).
//!
//! A mark is a plain shared declaration (NEXUS `SymbolKind::Mark`): a qualified name with an empty definition,
//! owned by whoever declares it and pinned by hash like any other symbol. An association attaches any resolved
//! existing symbol to a reference, the identity a source supplies for a thing that exists outside the simulation:
//! a model, a placement, a clip, a region. The catalog gives artists and programmers the same operations over
//! existing things: attach a symbol, detach it, list the symbols on a reference, and find the references carrying
//! a symbol.
//!
//! The project document holds the catalog's source beside the other sections, and the studio and the command line
//! edit it through the same operations:
//!
//! - `marks`: the plain marks the project declares. A mark may also arrive with an imported package's symbol file;
//!   an imported mark may not be redeclared.
//! - `references`: the identities the project registers, each an `(instance_id, namespace, local_id)` triple owned
//!   by a scope. A retired reference keeps its ID reserved and its associations suppressed.
//! - `associations`: one source contribution each: a reference, the scope that owns the contribution, and a symbol
//!   by kind and id.
//! - `private_scopes`: scopes withheld from public views.
//!
//! `scribe export` writes the standalone public catalog (`sigil.json`, SIGIL SG01): what the project declares, with
//! private scopes omitted entirely, and the project's pinned vocabulary embedded as the one import, so an
//! independent reader resolves every endpoint through NEXUS alone. SCRIBE itself never links SIGIL: the catalog's
//! contract is the NEXUS vocabulary, the record reference and the symbol kinds, and nothing here depends on any
//! engine module.

use crate::workspace::{list, text};
use crate::world::{Diagnostic, Severity};
use nexus::{QualifiedId, RecordRef, Result as NexusResult, Symbol, SymbolKind, Value, Vocabulary};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The format of a standalone catalog: a `blackaxiom.sigil` file (SIGIL SG01).
pub const FORMAT: &str = "blackaxiom.sigil";
pub const FORMAT_VERSION: i64 = 1;
/// The export file's suffix: `<world id>.sigil.json` in `dist`.
pub const EXPORT_SUFFIX: &str = "sigil.json";

/// The top-level keys a catalog file may hold, and those it must (SIGIL SG01: all fields required, no unknown
/// fields).
const FILE_KEYS: &[&str] = &[
    "format", "format_version", "package_id", "version", "marks", "references", "associations", "imports", "private_scopes",
];
const FILE_REQUIRED: &[&str] = &["format", "format_version", "package_id", "version", "marks", "references", "associations"];
const REFERENCE_KEYS: &[&str] = &["instance_id", "namespace", "local_id", "scope", "retired"];
const REFERENCE_REQUIRED: &[&str] = &["instance_id", "namespace", "local_id", "scope"];
const ASSOCIATION_KEYS: &[&str] = &["reference", "scope", "symbol"];
const SYMBOL_KEYS: &[&str] = &["kind", "id"];
const REFERENCE_PART_KEYS: &[&str] = &["instance_id", "namespace", "local_id"];

/// One registered identity: the triple a source supplies for a thing that exists outside the simulation, owned by
/// the scope that registered it. Registration grants no right to load or change the thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub instance_id: String,
    pub namespace: String,
    pub local_id: String,
    /// The scope that owns this registration; the project's package id when the author does not say.
    pub scope: String,
    /// A retired reference keeps its ID reserved and its associations suppressed.
    pub retired: bool,
    /// The author's label; never part of the exported catalog.
    pub label: String,
}

impl Reference {
    pub fn triple(&self) -> (&str, &str, &str) {
        (&self.instance_id, &self.namespace, &self.local_id)
    }

    /// The reference as a person reads it: `instance/namespace:local`.
    pub fn name(&self) -> String {
        format!("{}/{}:{}", self.instance_id, self.namespace, self.local_id)
    }

    /// Where the reference is in the document, for diagnostics and the studio.
    pub fn at(&self) -> String {
        format!("references/{}", self.name())
    }

    /// NEXUS judges the triple's shape (`RecordRef::new`).
    pub fn record(&self) -> NexusResult<RecordRef> {
        if self.instance_id.chars().any(|c|c.is_whitespace()||c.is_control()) || self.instance_id.len()+self.namespace.len()+self.local_id.len()>4096 {
            return Err(nexus::NexusError::new(nexus::ErrorCode::InvalidSchema,"invalid reference"));
        }
        RecordRef::new(self.instance_id.as_str(), self.namespace.as_str(), self.local_id.as_str())
    }

    /// The entry as the catalog file holds it: every field, and `retired` only when it is true.
    pub fn to_value(&self) -> Value {
        let mut pairs: Vec<(&'static str, Value)> = vec![
            ("instance_id", self.instance_id.as_str().into()),
            ("namespace", self.namespace.as_str().into()),
            ("local_id", self.local_id.as_str().into()),
            ("scope", self.scope.as_str().into()),
        ];
        if self.retired {
            pairs.push(("retired", true.into()));
        }
        Value::map(pairs)
    }
}

/// One source contribution: a symbol attached to a reference by the scope that owns the contribution. Two tools
/// may mark one object; removing either contribution preserves the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Association {
    pub reference: (String, String, String),
    pub scope: String,
    pub kind: SymbolKind,
    pub symbol: String,
}

impl Association {
    fn triple(&self) -> (&str, &str, &str) {
        (&self.reference.0, &self.reference.1, &self.reference.2)
    }

    fn name(&self) -> String {
        format!("{}/{}:{}", self.reference.0, self.reference.1, self.reference.2)
    }

    /// Where the association is in the document: its reference, then the symbol it attaches.
    fn at(&self) -> String {
        format!("associations/{}/{}:{}", self.name(), self.kind.as_str(), self.symbol)
    }

    /// The entry as the project document and the catalog file hold it.
    pub fn to_value(&self) -> Value {
        Value::map([
            (
                "reference",
                Value::map([
                    ("instance_id", self.reference.0.as_str().into()),
                    ("namespace", self.reference.1.as_str().into()),
                    ("local_id", self.reference.2.as_str().into()),
                ]),
            ),
            ("scope", self.scope.as_str().into()),
            (
                "symbol",
                Value::map([("kind", self.kind.as_str().into()), ("id", self.symbol.as_str().into())]),
            ),
        ])
    }
}

/// The catalog a project authors: the marks it declares, the references it registers and the associations between
/// them, with the diagnostics of its own checks and the view the studio reads.
#[derive(Clone, Debug)]
pub struct Catalog {
    pub package_id: String,
    pub version: String,
    /// The marks the project declares itself: `(id, label)`. Imported marks are not the project's to declare.
    pub marks: Vec<(String, String)>,
    pub references: Vec<Reference>,
    pub associations: Vec<Association>,
    pub private_scopes: BTreeSet<String>,
    /// The catalog's own diagnostics, with their places in the document.
    pub diagnostics: Vec<Diagnostic>,
    /// The endpoints no import and no local declaration resolves: `(kind, id, where it is used)`. Warnings in a
    /// draft, and the export refuses them (AA-026).
    pub unresolved: Vec<(SymbolKind, String, String)>,
    /// The studio's view, built once with the vocabulary (see [`Catalog::check`]).
    pub view: Value,
}

impl Default for Catalog {
    fn default() -> Self {
        Catalog {
            package_id: String::new(),
            version: String::new(),
            marks: Vec::new(),
            references: Vec::new(),
            associations: Vec::new(),
            private_scopes: BTreeSet::new(),
            diagnostics: Vec::new(),
            unresolved: Vec::new(),
            view: Value::Null,
        }
    }
}

/// Whether the project authors a catalog at all: any mark, reference, association or private scope. A project
/// without any of them exports no `sigil.json` and needs no new section (S08: existing projects require no new
/// sections).
pub fn present(doc: &Value) -> bool {
    ["marks","references","associations","private_scopes"].iter().any(|k|doc.get(k).is_some_and(|v|v.as_list().is_none_or(|rows|!rows.is_empty())))
}

/// The scope an entry names, or the project's package id when it does not name one.
fn scope_of(entry: &Value, default: &str) -> String {
    let scope = text(entry, "scope");
    if scope.is_empty() { default.to_string() } else { scope.to_string() }
}

/// Reads the catalog from the document (the composed one, so imported marks are told from the project's own).
pub fn of(doc: &Value) -> Catalog {
    let (package_id, version) = crate::symbols::project_owner_version(doc);
    let imported = crate::imports::resolved_entries(doc);
    let mut marks = Vec::new();
    for m in list(doc, "marks") {
        let (id, label) = match m {
            Value::Str(s) => (s.as_str().to_string(), String::new()),
            Value::Map(_) => (text(m, "id").to_string(), text(m, "label").to_string()),
            _ => continue,
        };
        if id.is_empty() || imported.contains(&format!("marks/{id}")) {
            continue;
        }
        marks.push((id, label));
    }
    let references = list(doc, "references")
        .iter()
        .filter(|r| r.as_map().is_some())
        .map(|r| Reference {
            instance_id: text(r, "instance_id").to_string(),
            namespace: text(r, "namespace").to_string(),
            local_id: text(r, "local_id").to_string(),
            scope: scope_of(r, &package_id),
            retired: r.get("retired").and_then(Value::as_bool).unwrap_or(false),
            label: text(r, "label").to_string(),
        })
        .collect();
    let associations = list(doc, "associations")
        .iter()
        .filter_map(|a| {
            let reference = a.get("reference").filter(|r| r.as_map().is_some())?;
            let symbol = a.get("symbol").filter(|s| s.as_map().is_some())?;
            let kind = symbol.get("kind").and_then(Value::as_str).and_then(SymbolKind::parse)?;
            let id = symbol.get("id").and_then(Value::as_str)?;
            if id.is_empty() {
                return None;
            }
            Some(Association {
                reference: (text(reference, "instance_id").to_string(), text(reference, "namespace").to_string(), text(reference, "local_id").to_string()),
                scope: scope_of(a, &package_id),
                kind,
                symbol: id.to_string(),
            })
        })
        .collect();
    let private_scopes = list(doc, "private_scopes").iter().filter_map(Value::as_str).map(str::to_string).collect();
    Catalog { package_id, version, marks, references, associations, private_scopes, ..Default::default() }
}

impl Catalog {
    /// Checks the catalog against the document it came from and the vocabulary it resolves through: the shape of
    /// every entry, the scope names, duplicate references and duplicate same-scope edges, associations on
    /// registered triples, endpoints resolved by kind and id, and marks no import also declares. Each finding is a
    /// diagnostic at its place in the document; the document itself is kept as written (AA-026: a draft may hold
    /// unresolved references, and the export refuses them).
    pub fn check(&mut self, doc: &Value, vocab: &Vocabulary) {
        fn say(severity: Severity, code: &str, path: impl Into<String>, message: impl Into<String>) -> Diagnostic {
            Diagnostic::new(severity, "catalog", code, path, message)
        }
        let project = self.package_id.clone();
        let mut d = Vec::new();

        for section in ["marks","references","associations","private_scopes"]{
            if doc.get(section).is_some_and(|v|v.as_list().is_none()){
                d.push(say(Severity::Error,"INVALID_SCHEMA",section,"expected an array"));
            }
        }
        if self.private_scopes.len()!=list(doc,"private_scopes").len(){
            d.push(say(Severity::Error,"INVALID_SCOPE","private_scopes","expected distinct qualified scope names"));
        }
        // The shape of what the author wrote.
        for (i, m) in list(doc, "marks").iter().enumerate() {
            match m {
                Value::Str(_) => {}
                Value::Map(inner) if !text(m, "id").is_empty() => {
                    for key in inner.keys() {
                        if !matches!(key.as_str(), "id" | "label" | "note") && !key.as_str().starts_with("x_") {
                            d.push(say(Severity::Warning, "UNKNOWN_FIELD", format!("marks/{i}/{}", key.as_str()), format!("the key {:?} of this mark is read by nothing", key.as_str())));
                        }
                    }
                }
                Value::Map(_) => d.push(say(Severity::Error, "INVALID_MARK", format!("marks/{i}"), "a mark is a qualified name, or an object with an id")),
                _ => d.push(say(Severity::Error, "UNSUPPORTED_CONSTRUCT", format!("marks/{i}"), "a mark is a qualified name, or an object with an id and a label")),
            }
        }
        for (i, r) in list(doc, "references").iter().enumerate() {
            let Value::Map(inner) = r else {
                d.push(say(Severity::Error, "UNSUPPORTED_CONSTRUCT", format!("references/{i}"), "a reference is an object with instance_id, namespace and local_id"));
                continue;
            };
            for key in inner.keys() {
                if !REFERENCE_KEYS.contains(&key.as_str()) && key.as_str() != "label" && key.as_str() != "note" && !key.as_str().starts_with("x_") {
                    d.push(say(Severity::Warning, "UNKNOWN_FIELD", format!("references/{i}/{}", key.as_str()), format!("the key {:?} of this reference is read by nothing", key.as_str())));
                }
            }
            for key in REFERENCE_PART_KEYS {
                if text(r, key).is_empty() {
                    d.push(say(Severity::Error, "INVALID_REFERENCE", format!("references/{i}/{key}"), format!("the reference's {key} is required")));
                }
            }
            if let Some(v) = r.get("retired") {
                if v.as_bool().is_none() {
                    d.push(say(Severity::Error, "UNSUPPORTED_CONSTRUCT", format!("references/{i}/retired"), "retired is true or absent"));
                }
            }
        }
        for (i, a) in list(doc, "associations").iter().enumerate() {
            let Value::Map(_) = a else {
                d.push(say(Severity::Error, "UNSUPPORTED_CONSTRUCT", format!("associations/{i}"), "an association is an object with reference, scope and symbol"));
                continue;
            };
            if let Some(reference) = a.get("reference") {
                if let Value::Map(inner) = reference {
                    for key in inner.keys() {
                        if !REFERENCE_PART_KEYS.contains(&key.as_str()) && !key.as_str().starts_with("x_") {
                            d.push(say(Severity::Warning, "UNKNOWN_FIELD", format!("associations/{i}/reference/{}", key.as_str()), format!("the key {:?} of this reference is read by nothing", key.as_str())));
                        }
                    }
                    for key in REFERENCE_PART_KEYS {
                        if text(reference, key).is_empty() {
                            d.push(say(Severity::Error, "INVALID_REFERENCE", format!("associations/{i}/reference/{key}"), format!("the reference's {key} is required")));
                        }
                    }
                } else {
                    d.push(say(Severity::Error, "INVALID_REFERENCE", format!("associations/{i}/reference"), "an association names its reference: {instance_id, namespace, local_id}"));
                }
            } else {
                d.push(say(Severity::Error, "INVALID_REFERENCE", format!("associations/{i}/reference"), "an association names its reference: {instance_id, namespace, local_id}"));
            }
            if let Some(symbol) = a.get("symbol") {
                if let Value::Map(inner) = symbol {
                    for key in inner.keys() {
                        if !SYMBOL_KEYS.contains(&key.as_str()) && !key.as_str().starts_with("x_") {
                            d.push(say(Severity::Warning, "UNKNOWN_FIELD", format!("associations/{i}/symbol/{}", key.as_str()), format!("the key {:?} of this symbol is read by nothing", key.as_str())));
                        }
                    }
                    if SymbolKind::parse(text(symbol, "kind")).is_none() {
                        d.push(say(Severity::Error, "UNKNOWN_KIND", format!("associations/{i}/symbol/kind"), format!("unknown symbol kind {:?}", text(symbol, "kind"))));
                    }
                    if text(symbol, "id").is_empty() {
                        d.push(say(Severity::Error, "INVALID_REFERENCE", format!("associations/{i}/symbol/id"), "the symbol's id is required"));
                    }
                } else {
                    d.push(say(Severity::Error, "INVALID_REFERENCE", format!("associations/{i}/symbol"), "an association names its symbol: {kind, id}"));
                }
            } else {
                d.push(say(Severity::Error, "INVALID_REFERENCE", format!("associations/{i}/symbol"), "an association names its symbol: {kind, id}"));
            }
        }
        for (i, s) in list(doc, "private_scopes").iter().enumerate() {
            if s.as_str().is_none() {
                d.push(say(Severity::Error, "UNSUPPORTED_CONSTRUCT", format!("private_scopes/{i}"), "a private scope is a qualified name"));
            }
        }

        // Marks: distinct, and none an import also declares.
        let mut seen_marks: BTreeSet<String> = BTreeSet::new();
        for (id, _) in &self.marks {
            if !seen_marks.insert(id.clone()) {
                d.push(say(Severity::Error, "DUPLICATE_ID", format!("marks/{id}"), format!("the mark {id} is declared more than once")));
            }
            if let Some(existing) = vocab.get(SymbolKind::Mark, id) {
                if existing.owner != project {
                    d.push(say(
                        Severity::Error,
                        "CONFLICTING_DEFINITION",
                        format!("marks/{id}"),
                        format!("the mark {id} is declared by {} in an imported package; an imported mark may not be redeclared", existing.owner),
                    ));
                }
            }
        }
        for scope in &self.private_scopes {
            if QualifiedId::parse(scope).is_err() {
                d.push(say(Severity::Error, "INVALID_SCOPE", format!("private_scopes/{scope}"), "a scope is named like namespace:name"));
            }
        }

        // References: NEXUS judges the triple, the scope is a qualified name, and a registered ID is reserved.
        let mut domains=BTreeMap::new();
        let mut registered: BTreeSet<(String, String, String)> = BTreeSet::new();
        for r in &self.references {
            if domains.insert((&r.instance_id,&r.namespace),&r.scope).is_some_and(|scope| scope!=&r.scope){
                d.push(say(Severity::Error,"CONFLICTING_DEFINITION",r.at(),"one registration owner is allowed per instance and namespace"));
            }
            if let Err(e) = r.record() {
                d.push(say(Severity::Error, "INVALID_REFERENCE", r.at(), e.message));
            }
            if QualifiedId::parse(&r.scope).is_err() {
                d.push(say(Severity::Error, "INVALID_SCOPE", format!("{}/scope", r.at()), "a scope is named like namespace:name"));
            }
            if !registered.insert((r.instance_id.clone(), r.namespace.clone(), r.local_id.clone())) {
                d.push(say(Severity::Error, "DUPLICATE_ID", r.at(), format!("{} is registered more than once: a registered ID is reserved", r.name())));
            }
        }

        // Associations: on a registered reference, with an endpoint the vocabulary resolves, once per scope.
        let mut edges: BTreeSet<(String, String, String, String, String, String)> = BTreeSet::new();
        let mut unresolved = Vec::new();
        for a in &self.associations {
            let at = a.at();
            if !registered.contains(&(a.reference.0.clone(), a.reference.1.clone(), a.reference.2.clone())) {
                d.push(say(Severity::Error, "UNKNOWN_REFERENCE", at.clone(), format!("{} is not registered; an association references a registered triple", a.name())));
            } else if !vocab.contains(a.kind, &a.symbol) {
                let repair = if a.kind == SymbolKind::Mark {
                    format!("declare the mark {} in the marks section (scribe sigil mark {})", a.symbol, a.symbol)
                } else {
                    format!("define the {} {} in the view that owns it, or import a package that defines it", a.kind.as_str(), a.symbol)
                };
                d.push(Diagnostic {
                    related: vec![format!("{}/{}", a.kind.as_str(), a.symbol)],
                    repair: Some(repair),
                    ..say(Severity::Warning, "UNRESOLVED_REFERENCE", at.clone(), format!("the {} {} is not defined by the project or its imports", a.kind.as_str(), a.symbol))
                });
                unresolved.push((a.kind, a.symbol.clone(), at.clone()));
            }
            if QualifiedId::parse(&a.scope).is_err() {
                d.push(say(Severity::Error, "INVALID_SCOPE", format!("{}/scope", a.at()), "a scope is named like namespace:name"));
            }
            if !edges.insert((a.scope.clone(), a.reference.0.clone(), a.reference.1.clone(), a.reference.2.clone(), a.kind.as_str().to_string(), a.symbol.clone())) {
                d.push(say(Severity::Error, "DUPLICATE_CONFLICT", at, format!("the {} {} is attached to {} twice in scope {}", a.kind.as_str(), a.symbol, a.name(), a.scope)));
            }
        }
        self.unresolved = unresolved;
        self.diagnostics = d;
        self.view = self.studio_value(vocab);
    }

    /// The distinct symbols on a registered, unretired reference, in the canonical order: serialized kind, then
    /// id. An unknown, retired or hidden reference answers with nothing: the public answer is the same (SIGIL
    /// SG02).
    pub fn labels(&self, reference: (&str, &str, &str)) -> Vec<(SymbolKind, String)> {
        if !self.references.iter().any(|r| r.triple() == reference && !r.retired) {
            return Vec::new();
        }
        let mut out: Vec<(SymbolKind, String)> = self.associations.iter().filter(|a| a.triple() == reference).map(|a| (a.kind, a.symbol.clone())).collect();
        out.sort_by(|a, b| (a.0.as_str(), a.1.as_str()).cmp(&(b.0.as_str(), b.1.as_str())));
        out.dedup();
        out
    }

    /// The registered, unretired references carrying a symbol, in the canonical order: their three UTF-8 fields.
    pub fn find(&self, kind: SymbolKind, symbol: &str) -> Vec<Reference> {
        let mut out: Vec<Reference> = self
            .references
            .iter()
            .filter(|r| !r.retired && self.associations.iter().any(|a| a.kind == kind && a.symbol == symbol && a.triple() == r.triple()))
            .cloned()
            .collect();
        out.sort_by(|a, b| (a.instance_id.as_str(), a.namespace.as_str(), a.local_id.as_str()).cmp(&(b.instance_id.as_str(), b.namespace.as_str(), b.local_id.as_str())));
        out
    }

    /// Whether an association is in the public view: its own scope is public, and its reference is registered,
    /// unretired and public.
    pub fn association_visible(&self, a: &Association) -> bool {
        !self.private_scopes.contains(&a.scope)
            && self.references.iter().any(|r| r.triple() == a.triple() && !r.retired && !self.private_scopes.contains(&r.scope))
    }

    /// The standalone public catalog (SIGIL SG01/SG02): what the project declares, with private scopes omitted
    /// entirely — no reference, association, count or scope name of theirs — retired references kept with their
    /// associations suppressed, and the project's pinned vocabulary embedded as the one import, so an independent
    /// reader resolves every endpoint through NEXUS alone. The project's own marks are declared in `marks` and
    /// left out of the embedded file: an imported mark may not be redeclared.
    pub fn export_value(&self, symbols: &Value) -> Value {
        let mut marks:Vec<_>=self.marks.iter().map(|(id,_)|Value::from(id.as_str())).collect();
        marks.sort();
        let rows:BTreeMap<_,_>=self.references.iter().filter(|r|!r.retired && !self.private_scopes.contains(&r.scope)).map(|r|(r.triple(),r)).collect();
        let references=rows.values().map(|r|r.to_value()).collect();
        let mut links:Vec<_>=self.associations.iter().filter(|a|rows.contains_key(&a.triple())&&!self.private_scopes.contains(&a.scope)).collect();
        links.sort_by(|a,b|(a.triple(),a.kind.as_str(),&a.symbol,&a.scope).cmp(&(b.triple(),b.kind.as_str(),&b.symbol,&b.scope)));
        let associations=links.into_iter().map(Association::to_value).collect();
        Value::map([
            ("format", FORMAT.into()),
            ("format_version", FORMAT_VERSION.into()),
            ("package_id", self.package_id.as_str().into()),
            ("version", self.version.as_str().into()),
            ("marks", Value::List(marks)),
            ("references", Value::List(references)),
            ("associations", Value::List(associations)),
            ("imports", Value::List(vec![symbols.clone()])),
        ])
    }

    /// The catalog as the studio page reads it: the marks with their owners, the references with the symbols on
    /// them, the associations, the private scopes, and the symbols an attach can choose, with who owns each
    /// (AA-022: an imported definition is told from a local one).
    fn studio_value(&self, vocab: &Vocabulary) -> Value {
        let project = &self.package_id;
        let mut by_ref = BTreeMap::<_,BTreeSet<_>>::new();
        let mut uses=BTreeMap::new();
        for a in &self.associations {
            by_ref.entry(a.triple()).or_default().insert((a.kind.as_str(),a.symbol.as_str(),a.kind));
            if a.kind==SymbolKind::Mark{*uses.entry(a.symbol.as_str()).or_insert(0i64)+=1;}
        }
        let marks: Vec<Value> = vocab
            .of_kind(SymbolKind::Mark)
            .map(|s| {
                Value::map([
                    ("id", s.id.as_str().into()),
                    ("label", s.label.clone().unwrap_or_default().into()),
                    ("owner", s.owner.as_str().into()),
                    ("imported", (s.owner != *project).into()),
                    (
                        "uses",
                        uses.get(s.id.as_str()).copied().unwrap_or(0).into(),
                    ),
                ])
            })
            .collect();
        let references: Vec<Value> = self
            .references
            .iter()
            .map(|r| {
                let symbols: Vec<Value> = by_ref.get(&r.triple()).filter(|_|!r.retired).into_iter().flatten()
                    .map(|(_,id,kind)| {
                        let id=*id;
                        let s = vocab.get(*kind, id);
                        Value::map([
                            ("kind", kind.as_str().into()),
                            ("id", id.into()),
                            ("owner", s.map_or(String::new(), |s| s.owner.clone()).into()),
                        ])
                    })
                    .collect();
                Value::map([
                    ("instance_id", r.instance_id.as_str().into()),
                    ("namespace", r.namespace.as_str().into()),
                    ("local_id", r.local_id.as_str().into()),
                    ("scope", r.scope.as_str().into()),
                    ("label", r.label.as_str().into()),
                    ("retired", r.retired.into()),
                    ("private", self.private_scopes.contains(&r.scope).into()),
                    ("symbols", Value::List(symbols)),
                ])
            })
            .collect();
        let associations: Vec<Value> = self
            .associations
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let s = vocab.get(a.kind, &a.symbol);
                let mut pairs: Vec<(&'static str, Value)> = vec![
                    ("index", (i as i64).into()),
                    (
                        "reference",
                        Value::map([
                            ("instance_id", a.reference.0.as_str().into()),
                            ("namespace", a.reference.1.as_str().into()),
                            ("local_id", a.reference.2.as_str().into()),
                        ]),
                    ),
                    ("scope", a.scope.as_str().into()),
                    ("kind", a.kind.as_str().into()),
                    ("id", a.symbol.as_str().into()),
                    ("resolved", s.is_some().into()),
                    ("owner", s.map_or(String::new(), |s| s.owner.clone()).into()),
                ];
                if let Some(label) = s.and_then(|s| s.label.clone()) {
                    pairs.push(("label", label.as_str().into()));
                }
                Value::map(pairs)
            })
            .collect();
        // The symbols an attach can choose: the project's own and what it imports, without the engines' built-ins.
        let symbols: Vec<Value> = vocab
            .symbols()
            .filter(|s| s.owner == *project || !s.owner.ends_with(":core"))
            .map(|s| {
                Value::map([
                    ("kind", s.kind.as_str().into()),
                    ("id", s.id.as_str().into()),
                    ("label", s.label.clone().unwrap_or_default().into()),
                    ("owner", s.owner.as_str().into()),
                    ("imported", (s.owner != *project).into()),
                ])
            })
            .collect();
        Value::map([
            ("package_id", self.package_id.as_str().into()),
            ("version", self.version.as_str().into()),
            ("marks", Value::List(marks)),
            ("references", Value::List(references)),
            ("associations", Value::List(associations)),
            ("private_scopes", Value::List(self.private_scopes.iter().map(|s| s.as_str().into()).collect())),
            ("symbols", Value::List(symbols)),
            (
                "counts",
                Value::map([
                    ("marks", (self.marks.len() as i64).into()),
                    ("references", (self.references.len() as i64).into()),
                    ("associations", (self.associations.len() as i64).into()),
                ]),
            ),
        ])
    }
}

/// A catalog file read whole or not at all: the catalog, the embedded symbol files and the vocabulary its
/// endpoints resolved through.
pub struct Read {
    pub catalog: Catalog,
    /// The embedded symbol files, loaded and held to their own hash.
    pub imports: Vec<Value>,
    /// The vocabulary the endpoints resolved through: the catalog's own marks and the embedded symbol files.
    pub vocabulary: Vocabulary,
}

/// Reads and validates a standalone catalog through NEXUS (SIGIL SG02): every field present and known, no
/// duplicate reference and no duplicate same-scope edge, every association on a registered triple, every mark a
/// plain declaration no import also declares, and every endpoint resolved by kind and id. The whole file or
/// nothing: every problem is returned and none of it is acted on.
pub fn read_file(file: &Value) -> Result<Read, Vec<String>> {
    let mut problems: Vec<String> = Vec::new();
    if file.as_map().is_none() {
        return Err(vec!["the file is not an object".into()]);
    }
    if text(file, "format") != FORMAT {
        return Err(vec![format!("not a catalog file: the format is {:?}", text(file, "format"))]);
    }
    if file.get("format_version").and_then(Value::as_int) != Some(FORMAT_VERSION) {
        let found = file.get("format_version").map_or_else(|| text(file, "format_version").to_string(), |v| nexus::json::encode(v));
        return Err(vec![format!("catalog format version {found} is not the version this reads ({FORMAT_VERSION})")]);
    }
    if let Value::Map(keys) = file {
        for key in keys.keys() {
            if !FILE_KEYS.contains(&key.as_str()) {
                problems.push(format!("{key}: unknown field"));
            }
        }
    }
    for key in FILE_REQUIRED {
        if file.get(*key).is_none() {
            problems.push(format!("{key}: the field is required"));
        }
    }
    for section in ["marks","references","associations","private_scopes","imports"]{
        if file.get(section).is_some_and(|v|v.as_list().is_none()){
            problems.push(format!("{section}: expected array"));
        }
    }
    let package_id = text(file, "package_id").to_string();
    let version = text(file, "version").to_string();
    if QualifiedId::parse(&package_id).is_err() {
        problems.push("package_id: a package is named namespace:name".into());
    }
    if version.is_empty() {
        problems.push("version: the field is required".into());
    }

    let mut catalog = Catalog { package_id: package_id.clone(), version: version.clone(), ..Default::default() };
    let mut seen_marks: BTreeSet<String> = BTreeSet::new();
    for (i, m) in file.get("marks").and_then(Value::as_list).unwrap_or_default().iter().enumerate() {
        let Value::Str(id) = m else {
            problems.push(format!("marks/{i}: a mark is a qualified name as a string"));
            continue;
        };
        if QualifiedId::parse(id.as_str()).is_err() {
            problems.push(format!("marks/{i}: a mark is named like namespace:name"));
            continue;
        }
        if !seen_marks.insert(id.as_str().to_string()) {
            problems.push(format!("marks/{i}: {} is declared more than once", id.as_str()));
            continue;
        }
        catalog.marks.push((id.as_str().to_string(), String::new()));
    }

    let mut registered: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut domains=BTreeMap::new();
    for (i, r) in file.get("references").and_then(Value::as_list).unwrap_or_default().iter().enumerate() {
        let Value::Map(keys) = r else {
            problems.push(format!("references/{i}: a reference is an object"));
            continue;
        };
        for key in keys.keys() {
            if !REFERENCE_KEYS.contains(&key.as_str()) {
                problems.push(format!("references/{i}/{key}: unknown field"));
            }
        }
        for key in REFERENCE_REQUIRED {
            if text(r, key).is_empty() {
                problems.push(format!("references/{i}/{key}: the field is required"));
            }
        }
        if text(r,"scope").is_empty(){problems.push(format!("references/{i}: missing scope"));}
        let reference = Reference {
            instance_id: text(r, "instance_id").to_string(),
            namespace: text(r, "namespace").to_string(),
            local_id: text(r, "local_id").to_string(),
            scope: scope_of(r, &package_id),
            retired: r.get("retired").and_then(Value::as_bool).unwrap_or(false),
            label: String::new(),
        };
        if let Err(e) = reference.record() {
            problems.push(format!("references/{i}: {}", e.message));
        }
        if QualifiedId::parse(&reference.scope).is_err() {
            problems.push(format!("references/{i}/scope: a scope is named like namespace:name"));
        }
        if !registered.insert((reference.instance_id.clone(), reference.namespace.clone(), reference.local_id.clone())) {
            problems.push(format!("references/{i}: {} is registered more than once", reference.name()));
            continue;
        }
        if r.get("retired").is_some_and(|v|v.as_bool().is_none()){problems.push(format!("references/{i}: invalid retired flag"));}
        if domains.insert((reference.instance_id.clone(),reference.namespace.clone()),reference.scope.clone()).is_some_and(|owner|owner!=reference.scope){
            problems.push(format!("references/{i}: conflicting registration owner"));
        }
        catalog.references.push(reference);
    }

    let mut edges: BTreeSet<(String, String, String, String, String, String)> = BTreeSet::new();
    for (i, a) in file.get("associations").and_then(Value::as_list).unwrap_or_default().iter().enumerate() {
        let Value::Map(keys) = a else {
            problems.push(format!("associations/{i}: an association is an object"));
            continue;
        };
        for key in keys.keys() {
            if !ASSOCIATION_KEYS.contains(&key.as_str()) {
                problems.push(format!("associations/{i}/{key}: unknown field"));
            }
        }
        let reference = a.get("reference").filter(|r| r.as_map().is_some());
        let symbol = a.get("symbol").filter(|s| s.as_map().is_some());
        let (Some(reference), Some(symbol)) = (reference, symbol) else {
            problems.push(format!("associations/{i}: an association names its reference and its symbol"));
            continue;
        };
        for key in REFERENCE_PART_KEYS {
            if text(reference, key).is_empty() {
                problems.push(format!("associations/{i}/reference/{key}: the field is required"));
            }
        }
        for key in symbol.as_map().map(|m| m.keys().map(|k| k.as_str().to_string()).collect::<Vec<String>>()).unwrap_or_default() {
            if !SYMBOL_KEYS.contains(&key.as_str()) {
                problems.push(format!("associations/{i}/symbol/{key}: unknown field"));
            }
        }
        let kind = match SymbolKind::parse(text(symbol, "kind")) {
            Some(k) => k,
            None => {
                problems.push(format!("associations/{i}/symbol/kind: unknown symbol kind {:?}", text(symbol, "kind")));
                continue;
            }
        };
        let id = text(symbol, "id").to_string();
        if id.is_empty() {
            problems.push(format!("associations/{i}/symbol/id: the field is required"));
            continue;
        }
        let triple = (text(reference, "instance_id").to_string(), text(reference, "namespace").to_string(), text(reference, "local_id").to_string());
        if !registered.contains(&triple) {
            problems.push(format!("associations/{i}/reference: {}/{}/{} is not registered", triple.0, triple.1, triple.2));
        }
        if text(a,"scope").is_empty(){problems.push(format!("associations/{i}: missing scope"));}
        let scope = scope_of(a, &package_id);
        if QualifiedId::parse(&scope).is_err() {
            problems.push(format!("associations/{i}/scope: a scope is named like namespace:name"));
        }
        if !edges.insert((scope.clone(), triple.0.clone(), triple.1.clone(), triple.2.clone(), kind.as_str().to_string(), id.clone())) {
            problems.push(format!("associations/{i}: the {} {} is attached to {}/{}/{} twice in scope {scope}", kind.as_str(), id, triple.0, triple.1, triple.2));
        }
        catalog.associations.push(Association { reference: triple, scope, kind, symbol: id });
    }

    for s in file.get("private_scopes").and_then(Value::as_list).unwrap_or_default() {
        let Value::Str(scope) = s else {
            problems.push("private_scopes: a private scope is a qualified name as a string".into());
            continue;
        };
        if QualifiedId::parse(scope.as_str()).is_err() {
            problems.push(format!("private_scopes/{}: a scope is named like namespace:name", scope.as_str()));
            continue;
        }
        catalog.private_scopes.insert(scope.as_str().to_string());
    }

    // The vocabulary: the catalog's own marks, then the embedded symbol files, each held to its own hash. A mark
    // an import also declares is a redeclaration, refused.
    let mut vocabulary = Vocabulary::new();
    for (id, _) in &catalog.marks {
        match Symbol::new(SymbolKind::Mark, id, &package_id, &version, Value::Map(BTreeMap::new().into())) {
            Ok(symbol) => {
                let _ = vocabulary.define(symbol);
            }
            Err(e) => problems.push(format!("marks/{id}: {}", e.message)),
        }
    }
    let mut imports = Vec::new();
    let mut packages=BTreeSet::from([package_id.clone()]);
    let mut imported_marks: BTreeSet<(String, String)> = BTreeSet::new();
    for (i, f) in file.get("imports").and_then(Value::as_list).unwrap_or_default().iter().enumerate() {
        let pack=text(f,"package_id");
        if QualifiedId::parse(pack).is_err() || text(f,"version").is_empty() || !packages.insert(pack.to_string()){
            problems.push(format!("imports/{i}: duplicate or invalid package"));
        }
        match vocabulary.add_file(f) {
            Ok(()) => {
                // Pinned by hash: the file's own hash field is the hash of the symbols it lists.
                let mut alone = Vocabulary::new();
                if alone.add_file(f).is_ok() && alone.hash() != text(f, "hash") {
                    problems.push(format!("imports/{i}: the symbol file's hash is not the hash of the symbols it lists"));
                }
                for s in f.get("symbols").and_then(Value::as_list).unwrap_or(&[]) {
                    if text(s, "kind") == SymbolKind::Mark.as_str() {
                        imported_marks.insert((text(s, "owner").to_string(), text(s, "id").to_string()));
                    }
                }
                imports.push(f.clone());
            }
            Err(e) => problems.push(format!("imports/{i}: the embedded symbol file does not load: {}", e.message)),
        }
    }
    for (id, _) in &catalog.marks {
        if let Some((owner, _)) = imported_marks.iter().find(|(_, imported)| imported == id) {
            problems.push(format!("marks/{id}: an imported mark may not be redeclared (it comes from {owner})"));
        }
    }
    for a in &catalog.associations {
        if !vocabulary.contains(a.kind, &a.symbol) {
            problems.push(format!("associations/{}: the {} {} is not declared by this catalog or its imports", a.name(), a.kind.as_str(), a.symbol));
        }
    }

    if !vocabulary.unresolved_in_definitions().is_empty(){problems.push("unresolved definition in imports".into());}
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(Read { catalog, imports, vocabulary })
}

/// The symbol file the exported catalog embeds: everything the project's vocabulary holds except the marks the
/// project itself declares (those are the catalog's own `marks` field; an imported mark may not be redeclared). A
/// consumer resolves every other endpoint by kind and id against it, through NEXUS alone.
pub fn pinned_symbols(doc: &Value) -> Value {
    let (vocab, _) = crate::symbols::project_vocabulary(doc);
    let (owner, version) = crate::symbols::project_owner_version(doc);
    let mut pinned = Vocabulary::new();
    for s in vocab.symbols() {
        if s.kind == SymbolKind::Mark && s.owner == owner {
            continue;
        }
        let _ = pinned.define(s.clone());
    }
    // A typed endpoint may depend on a built-in definition. Follow only public
    // references outside the project vocabulary, including their transitive uses.
    let (full, _) = crate::symbols::full_vocabulary(doc);
    let catalog=of(doc);
    let public:BTreeSet<_>=catalog.references.iter().filter(|r| !r.retired && !catalog.private_scopes.contains(&r.scope)).map(Reference::triple).collect();
    let mut needed: Vec<_>=catalog.associations.iter().filter(|a|public.contains(&a.triple())&&!catalog.private_scopes.contains(&a.scope)).map(|a|(a.kind,a.symbol.clone())).collect();
    needed.extend(pinned.unresolved_in_definitions().into_iter().map(|r|(r.kind,r.id)));
    while let Some((kind,id))=needed.pop() {
        if pinned.contains(kind,&id){continue}
        if let Some(s)=full.get(kind,&id) {
            if s.kind==SymbolKind::Mark && s.owner==owner {continue}
            if pinned.define(s.clone()).is_ok(){
                needed.extend(s.references().into_iter().map(|r|(r.kind,r.id)));
            }
        }
    }
    pinned.to_file(&format!("{owner}.symbols"), &version)
}

// -------------------------------------------------------------------------------------------------------- edits

/// One catalog edit the author asks for, as the command line and the studio make it. The document changes only
/// when the edit is valid against the project as it stands; a refusal names its code and changes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Declare a plain mark.
    Mark { id: String, label: String },
    /// Remove a mark the project declared, with the associations that use it.
    Unmark { id: String },
    /// Register a reference: the identity a source supplies.
    Register { instance_id: String, namespace: String, local_id: String, scope: Option<String>, label: String },
    /// Retire a registered reference: its ID stays reserved, its associations are suppressed.
    Retire { instance_id: String, namespace: String, local_id: String },
    /// Bring a retired reference back.
    Reinstate { instance_id: String, namespace: String, local_id: String },
    /// Attach a symbol to a registered reference as one contribution of a scope. Repeating an already satisfied
    /// attach changes nothing.
    Attach { instance_id: String, namespace: String, local_id: String, kind: String, symbol: String, scope: Option<String> },
    /// Remove one contribution. Removing it preserves the contributions of other scopes.
    Detach { instance_id: String, namespace: String, local_id: String, kind: String, symbol: String, scope: Option<String> },
    /// Withhold a scope from public views, or stop withholding it.
    Scope { scope: String, private: bool },
}

impl Edit {
    /// The edit as the studio's request carries it: `{op, ...}`.
    pub fn from_value(v: &Value) -> Result<Edit, String> {
        let reference = |v: &Value| -> Result<(String, String, String), String> {
            let r = v.get("reference").filter(|r| r.as_map().is_some()).ok_or("the edit names its reference: {instance_id, namespace, local_id}")?;
            let part = |k: &str| {
                r.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).ok_or(format!("the reference's {k} is required"))
            };
            Ok((part("instance_id")?, part("namespace")?, part("local_id")?))
        };
        let scope = |v: &Value| v.get("scope").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let text_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let symbol_of = |v: &Value| -> Result<(String, String), String> {
            match v.get("symbol") {
                Some(Value::Map(_)) => Ok((text_of(v.get("symbol").unwrap(), "kind"), text_of(v.get("symbol").unwrap(), "id"))),
                Some(Value::Str(s)) => Ok((text_of(v, "kind"), s.as_str().to_string())),
                _ => Ok((text_of(v, "kind"), text_of(v, "id"))),
            }
        };
        match text(v, "op") {
            "mark" => Ok(Edit::Mark { id: text_of(v, "id"), label: text_of(v, "label") }),
            "unmark" => Ok(Edit::Unmark { id: text_of(v, "id") }),
            "register" => {
                let (instance_id, namespace, local_id) = reference(v)?;
                Ok(Edit::Register { instance_id, namespace, local_id, scope: scope(v), label: text_of(v, "label") })
            }
            "retire" => {
                let (instance_id, namespace, local_id) = reference(v)?;
                Ok(Edit::Retire { instance_id, namespace, local_id })
            }
            "reinstate" => {
                let (instance_id, namespace, local_id) = reference(v)?;
                Ok(Edit::Reinstate { instance_id, namespace, local_id })
            }
            "attach" => {
                let (instance_id, namespace, local_id) = reference(v)?;
                let (kind, symbol) = symbol_of(v)?;
                if kind.is_empty() {
                    return Err("the edit names the symbol's kind (for example mark)".into());
                }
                if symbol.is_empty() {
                    return Err("the edit names the symbol".into());
                }
                Ok(Edit::Attach { instance_id, namespace, local_id, kind, symbol, scope: scope(v) })
            }
            "detach" => {
                let (instance_id, namespace, local_id) = reference(v)?;
                let (kind, symbol) = symbol_of(v)?;
                if kind.is_empty() {
                    return Err("the edit names the symbol's kind (for example mark)".into());
                }
                if symbol.is_empty() {
                    return Err("the edit names the symbol".into());
                }
                Ok(Edit::Detach { instance_id, namespace, local_id, kind, symbol, scope: scope(v) })
            }
            "scope" => Ok(Edit::Scope { scope: text_of(v, "scope"), private: v.get("private").and_then(Value::as_bool).unwrap_or(true) }),
            other => Err(format!("unknown catalog edit {other:?}: mark, unmark, register, retire, reinstate, attach, detach or scope")),
        }
    }
}

/// A refused edit: a stable code and a message. Nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: String,
    pub message: String,
}

impl Refusal {
    fn new(code: &str, message: impl Into<String>) -> Refusal {
        Refusal { code: code.into(), message: message.into() }
    }

    /// The refusal as data.
    pub fn to_value(&self) -> Value {
        Value::map([("code", self.code.as_str().into()), ("message", self.message.as_str().into())])
    }
}

/// A refusal as the command line prints it: `CODE: message`.
pub fn refusal_text(r: &Refusal) -> String {
    format!("{}: {}", r.code, r.message)
}

fn section_entries(doc: &Value, section: &str) -> Vec<Value> {
    list(doc, section).to_vec()
}

fn set_entries(doc: &mut Value, section: &str, entries: Vec<Value>) {
    if let Value::Map(m) = doc {
        m.insert(section.into(), Value::List(entries));
    }
}

/// The scope an association entry names, or the project's package id when it does not name one.
fn entry_scope(a: &Value, project: &str) -> String {
    scope_of(a, project)
}

/// The reference entry a document holds for a triple, if it is registered.
fn find_reference<'a>(doc: &'a Value, instance_id: &str, namespace: &str, local_id: &str) -> Option<&'a Value> {
    list(doc, "references")
        .iter()
        .find(|r| text(r, "instance_id") == instance_id && text(r, "namespace") == namespace && text(r, "local_id") == local_id)
}

/// Whether an association entry is the one named: the triple, the kind, the id and the scope all match (an entry
/// without a scope is the project's own).
fn is_edge(a: &Value, instance_id: &str, namespace: &str, local_id: &str, kind: SymbolKind, symbol: &str, scope: &str, project: &str) -> bool {
    let r = a.get("reference").unwrap_or(&Value::Null);
    let s = a.get("symbol").unwrap_or(&Value::Null);
    text(r, "instance_id") == instance_id
        && text(r, "namespace") == namespace
        && text(r, "local_id") == local_id
        && text(s, "kind") == kind.as_str()
        && text(s, "id") == symbol
        && entry_scope(a, project) == scope
}

/// Applies `edit` to a copy of the document, refused whole when it is not valid against the project as it stands.
/// `dir` is the project's folder, for its imports: an edit that names a symbol resolves it against what the
/// project and its imports define. Nothing is written here; the caller saves the document it gets back, and an
/// edit that changes nothing returns the document as it came.
pub fn apply(dir: Option<&Path>, doc: &Value, edit: &Edit) -> Result<Value, Refusal> {
    let composed = crate::imports::resolve(dir, doc).compose(doc);
    let (vocab, _) = crate::symbols::full_vocabulary(&composed);
    let (project, _) = crate::symbols::project_owner_version(doc);
    let mut out = doc.clone();
    match edit {
        Edit::Mark { id, label } => {
            QualifiedId::parse(id).map_err(|e| Refusal::new("INVALID_MARK", e.message))?;
            if let Some(existing) = vocab.get(SymbolKind::Mark, id) {
                return Err(Refusal::new(
                    if existing.owner == project { "DUPLICATE_ID" } else { "IMPORTED_DEFINITION" },
                    if existing.owner == project {
                        format!("the mark {id} is already declared")
                    } else {
                        format!("the mark {id} is declared by {} and an imported mark may not be redeclared", existing.owner)
                    },
                ));
            }
            let mut marks = section_entries(doc, "marks");
            let mut pairs: Vec<(&'static str, Value)> = vec![("id", id.as_str().into())];
            if !label.is_empty() {
                pairs.push(("label", label.as_str().into()));
            }
            marks.push(Value::map(pairs));
            set_entries(&mut out, "marks", marks);
        }
        Edit::Unmark { id } => {
            let declared = list(doc, "marks").iter().any(|m| text(m, "id") == id.as_str() || m.as_str() == Some(id.as_str()));
            if !declared {
                return match vocab.get(SymbolKind::Mark, id) {
                    None => Err(Refusal::new("UNKNOWN_REFERENCE", format!("the mark {id} is not declared"))),
                    Some(existing) => Err(Refusal::new("IMPORTED_DEFINITION", format!("the mark {id} is declared by {}; removing it is its owner's to do", existing.owner))),
                };
            }
            let mut marks = section_entries(doc, "marks");
            marks.retain(|m| text(m, "id") != id.as_str() && m.as_str() != Some(id.as_str()));
            set_entries(&mut out, "marks", marks);
            if list(doc,"associations").iter().any(|a|a.get("symbol").is_some_and(|s|text(s,"kind")=="mark" && text(s,"id")==id)){
                return Err(Refusal::new("MARK_IN_USE",format!("Detach all contributions to {id} before removing the mark")));
            }
        }
        Edit::Register { instance_id, namespace, local_id, scope, label } => {
            let reference = Reference {
                instance_id: instance_id.clone(),
                namespace: namespace.clone(),
                local_id: local_id.clone(),
                scope: scope.clone().unwrap_or_else(|| project.clone()),
                retired: false,
                label: label.clone(),
            };
            if let Err(e) = reference.record() {
                return Err(Refusal::new("INVALID_REFERENCE", e.message));
            }
            if find_reference(doc, instance_id, namespace, local_id).is_some() {
                return Err(Refusal::new("DUPLICATE_ID", format!("{} is already registered: a registered ID is reserved", reference.name())));
            }
            QualifiedId::parse(&reference.scope).map_err(|e| Refusal::new("INVALID_SCOPE", e.message))?;
            if list(doc,"references").iter().any(|r|text(r,"instance_id")==instance_id && text(r,"namespace")==namespace && scope_of(r,&project)!=reference.scope){
                return Err(Refusal::new("CONFLICTING_DEFINITION","registration domain has another owner"));
            }
            let mut references = section_entries(doc, "references");
            let mut pairs: Vec<(&'static str, Value)> = vec![
                ("instance_id", instance_id.as_str().into()),
                ("namespace", namespace.as_str().into()),
                ("local_id", local_id.as_str().into()),
                ("scope", reference.scope.as_str().into()),
            ];
            if !label.is_empty() {
                pairs.push(("label", label.as_str().into()));
            }
            references.push(Value::map(pairs));
            set_entries(&mut out, "references", references);
        }
        Edit::Retire { instance_id, namespace, local_id } => {
            let mut references = section_entries(doc, "references");
            let Some(r) = references.iter_mut().find(|r| text(r, "instance_id") == instance_id.as_str() && text(r, "namespace") == namespace.as_str() && text(r, "local_id") == local_id.as_str()) else {
                return Err(Refusal::new("UNKNOWN_REFERENCE", format!("{instance_id}/{namespace}:{local_id} is not registered")));
            };
            if r.get("retired").and_then(Value::as_bool) != Some(true) {
                if let Value::Map(m) = r {
                    m.insert("retired".into(), true.into());
                }
                set_entries(&mut out, "references", references);
            }
        }
        Edit::Reinstate { instance_id, namespace, local_id } => {
            let mut references = section_entries(doc, "references");
            let Some(r) = references.iter_mut().find(|r| text(r, "instance_id") == instance_id.as_str() && text(r, "namespace") == namespace.as_str() && text(r, "local_id") == local_id.as_str()) else {
                return Err(Refusal::new("UNKNOWN_REFERENCE", format!("{instance_id}/{namespace}:{local_id} is not registered")));
            };
            if r.get("retired").and_then(Value::as_bool) == Some(true) {
                if let Value::Map(m) = r {
                    m.remove("retired");
                }
                set_entries(&mut out, "references", references);
            }
        }
        Edit::Attach { instance_id, namespace, local_id, kind, symbol, scope } => {
            let kind = SymbolKind::parse(kind).ok_or_else(|| Refusal::new("INVALID_KIND", format!("unknown symbol kind {kind:?}")))?;
            let scope = scope.clone().unwrap_or_else(|| project.clone());
            QualifiedId::parse(&scope).map_err(|e| Refusal::new("INVALID_SCOPE", e.message))?;
            let Some(r) = find_reference(doc, instance_id, namespace, local_id) else {
                return Err(Refusal::new("UNKNOWN_REFERENCE", format!("{instance_id}/{namespace}:{local_id} is not registered: attach a registered reference")));
            };
            if r.get("retired").and_then(Value::as_bool) == Some(true) {
                return Err(Refusal::new("RETIRED_REFERENCE", format!("{instance_id}/{namespace}:{local_id} is retired: reinstate it before attaching to it")));
            }
            if vocab.get(kind, symbol).is_none() {
                let hint = if kind == SymbolKind::Mark { format!("; declare it first: scribe sigil mark {symbol}") } else { String::new() };
                return Err(Refusal::new("UNRESOLVED_REFERENCE", format!("the {} {symbol} is not defined by the project or its imports{hint}", kind.as_str())));
            }
            let associations = section_entries(doc, "associations");
            if associations.iter().any(|a| is_edge(a, instance_id, namespace, local_id, kind, symbol, &scope, &project)) {
                // An already satisfied edit is not a new membership event: nothing changes.
                return Ok(out);
            }
            let association = Association {
                reference: (instance_id.clone(), namespace.clone(), local_id.clone()),
                scope,
                kind,
                symbol: symbol.clone(),
            };
            let mut associations = associations;
            associations.push(association.to_value());
            set_entries(&mut out, "associations", associations);
        }
        Edit::Detach { instance_id, namespace, local_id, kind, symbol, scope } => {
            let kind = SymbolKind::parse(kind).ok_or_else(|| Refusal::new("INVALID_KIND", format!("unknown symbol kind {kind:?}")))?;
            let scope = scope.clone().unwrap_or_else(|| project.clone());
            if find_reference(doc, instance_id, namespace, local_id).is_none() {
                return Err(Refusal::new("UNKNOWN_REFERENCE", format!("{instance_id}/{namespace}:{local_id} is not registered")));
            }
            let associations = section_entries(doc, "associations");
            let same_symbol = |a: &Value| {
                let r = a.get("reference").unwrap_or(&Value::Null);
                let s = a.get("symbol").unwrap_or(&Value::Null);
                text(r, "instance_id") == instance_id.as_str()
                    && text(r, "namespace") == namespace.as_str()
                    && text(r, "local_id") == local_id.as_str()
                    && text(s, "kind") == kind.as_str()
                    && text(s, "id") == symbol.as_str()
            };
            let scopes: Vec<String> = associations.iter().filter(|a| same_symbol(a)).map(|a| entry_scope(a, &project)).collect();
            if scopes.is_empty() {
                // Nothing to remove: a removal of what is not there changes nothing.
                return Ok(out);
            }
            if !scopes.contains(&scope) {
                return Err(Refusal::new("UNKNOWN_REFERENCE", format!("that symbol is attached in {} and not in {scope}; name the scope that holds it", scopes.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>().join(", "))));
            }
            let mut associations = associations;
            associations.retain(|a| !is_edge(a, instance_id, namespace, local_id, kind, symbol, &scope, &project));
            set_entries(&mut out, "associations", associations);
        }
        Edit::Scope { scope, private } => {
            QualifiedId::parse(scope).map_err(|e| Refusal::new("INVALID_SCOPE", e.message))?;
            let mut entries = section_entries(doc, "private_scopes");
            if *private {
                if !entries.iter().any(|s| s.as_str() == Some(scope.as_str())) {
                    entries.push(Value::from(scope.as_str()));
                    set_entries(&mut out, "private_scopes", entries);
                }
            } else {
                let before = entries.len();
                entries.retain(|s| s.as_str() != Some(scope.as_str()));
                if entries.len() != before {
                    set_entries(&mut out, "private_scopes", entries);
                }
            }
        }
    }
    Ok(out)
}
