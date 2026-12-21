//! SCRIBE: one authoring studio for BlackAxiom content, with a view per engine.
//!
//! - `world`: EDICT worlds (types, resources, rules, initial state, scenarios), compiled to a world package.
//! - `narrative`, `compiler`, `analysis`: OMEN conditional narrative graphs, compiled to a portable package.
//! - `actors`: ANIMUS actors (needs, goals, actions, archetypes and actors), compiled to an agent package.
//! - `symbols`: the definitions both views share, and where each is used.
//! - `forms`: the catalogue the studio page renders the world view's forms from (EDICT's own schemas as data).
//! - `imports`: the packages a project imports, the lock that pins them and the project's own manifest.
//! - `authority`: the execution authority a progression holds over what it asks of the world for an actor (NEXUS 14),
//!   judged by NEXUS's own `declare_operations`, and the requests nothing will carry out.
//! - `workspace`, `studio`: the project document and the local web studio over it.
//!
//! A project turns on the modules it uses. Each engine runtime is the semantic authority for its content,
//! and exported packages load with that runtime alone: no editor code is needed to run them.

pub mod actors;
pub mod analysis;
pub mod authority;
pub mod compiler;
pub mod bundle;
pub mod calibration;
pub mod catalog;
pub mod forms;
pub mod generate;
pub mod imports;
pub mod inspect;
pub mod living;
pub mod narrative;
pub mod project;
pub mod schema;
pub mod source;
pub mod studio;
pub mod symbols;
pub mod templates;
pub mod workspace;
pub mod world;

pub use analysis::{
    BatchReport, DebugAdapter, ScenarioAssertion, ScenarioInput, ScenarioOutcome, ScenarioReport,
    ScenarioSpec,
};
pub use compiler::{CompileResult, Compiler, CompilerDiagnostic, PortablePackage, SchemaRegistry};
pub use project::{AuthoringProject, EditCommand, LayoutDoc, ProjectManifest, SourceDocument};
/// The narrative of a studio project as the authoring core's documents: one per progression, as the compiler reads them.
pub fn project_of(doc: &nexus::Value) -> Result<AuthoringProject, String> {
    let mut manifest = ProjectManifest::new("", "", "");
    if let Some(p) = doc.get("project") {
        manifest.pack_id = p.get("id").and_then(nexus::Value::as_str).unwrap_or("").to_string();
        manifest.pack_version = p.get("version").and_then(nexus::Value::as_str).unwrap_or("").to_string();
    }
    let mut project = AuthoringProject::new(manifest);
    for g in workspace::list(doc, "graphs") {
        let id = workspace::text(g, "id").to_string();
        let body = narrative::graph_body(g);
        project
            .add_document(SourceDocument { id, kind: "graph".into(), source_path: workspace::PROJECT_FILE.into(), schema_version: narrative::content_schema_version(&body), revision: 1, body })
            .map_err(|e| e.message)?;
    }
    Ok(project)
}
pub use workspace::Project;

use nexus::Value;
use std::path::{Path, PathBuf};
use workspace::{list, pretty, text, uses, write_atomic};

/// Every module of a project compiled. A module the project does not use is not compiled.
#[derive(Clone, Debug)]
pub struct Build {
    pub world: Option<world::Compiled>,
    pub narrative: Option<narrative::NarrativeCompiled>,
    pub actors: Option<actors::ActorsCompiled>,
    /// Problems in what joins the modules: the project's calibrations.
    pub joins: Vec<world::Diagnostic>,
    /// Problems in the shared vocabulary and unresolved symbol references across enabled engines.
    pub vocabulary: Vec<world::Diagnostic>,
    /// Unresolved shared-symbol references (allowed in drafts as warnings, AA-026; refused on export/bundle, AA-004).
    pub unresolved: Vec<nexus::Reference>,
    /// The project's NEXUS symbol file (`blackaxiom.symbols` v2), built for any project: what it owns and, pinned,
    /// what it imports.
    pub symbols: Value,
    /// What the project's imports resolved to (NEXUS 15): the dependencies in resolved order, their lock hash, the
    /// imported vocabulary, and every refusal as a finding. Empty for a project that imports nothing.
    pub imports: imports::Resolution,
    /// The document the modules were compiled from: the project's own with its imported definitions in place
    /// (`imports::Resolution::compose`). The project's own document when it imports nothing.
    pub composed: Value,
    /// The execution authority the vocabulary assigns, as NEXUS judges it, and the progressions' requests that name an
    /// actor read against it (NEXUS 14; `authority`).
    pub authority: authority::Check,
    /// Fields and sections of the project document that nothing reads (`schema`): warnings, at the field.
    pub unknown: Vec<world::Diagnostic>,
    /// The project's semantic marks and associations (SIGIL S08), when it declares any: what `export`
    /// writes as `sigil.json`, with the diagnostics of the catalog's own checks.
    pub catalog: Option<catalog::Catalog>,
}

impl Build {
    pub fn diagnostics(&self) -> Vec<world::Diagnostic> {
        let mut out: Vec<world::Diagnostic> = self.world.iter().flat_map(|w| w.diagnostics.clone()).collect();
        out.extend(self.narrative.iter().flat_map(|n| n.diagnostics.clone()));
        out.extend(self.actors.iter().flat_map(|a| a.diagnostics.clone()));
        out.extend(self.joins.iter().cloned());
        out.extend(self.vocabulary.iter().cloned());
        out.extend(self.imports.diagnostics.iter().cloned());
        out.extend(self.authority.diagnostics.iter().cloned());
        out.extend(self.unknown.iter().cloned());
        out.extend(self.catalog.iter().flat_map(|c| c.diagnostics.iter().cloned()));
        out
    }

    pub fn errors(&self) -> usize {
        self.diagnostics().iter().filter(|d| d.severity == world::Severity::Error).count()
    }

    /// Every diagnostic of every module, to be given its place in the document.
    fn diagnostics_mut(&mut self) -> Vec<&mut world::Diagnostic> {
        let mut all: Vec<&mut world::Diagnostic> = Vec::new();
        if let Some(w) = self.world.as_mut() {
            all.extend(w.diagnostics.iter_mut());
        }
        if let Some(n) = self.narrative.as_mut() {
            all.extend(n.diagnostics.iter_mut());
        }
        if let Some(a) = self.actors.as_mut() {
            all.extend(a.diagnostics.iter_mut());
        }
        all.extend(self.joins.iter_mut());
        all.extend(self.vocabulary.iter_mut());
        all.extend(self.unknown.iter_mut());
        all.extend(self.catalog.iter_mut().flat_map(|c| c.diagnostics.iter_mut()));
        all.extend(self.imports.diagnostics.iter_mut());
        all.extend(self.authority.diagnostics.iter_mut());
        all
    }
}

/// Gives every diagnostic its place in `project.json` and the profile it was judged against (`Diagnostic::locate`).
fn locate(build: &mut Build, dir: Option<&Path>, local: &Value) {
    let index = source::Index::of_project(dir, local);
    for d in build.diagnostics_mut() {
        d.locate(&index, local);
    }
}

/// Compiles a document that stands alone. A project that imports packages is built from its folder
/// ([`build_in`]): without the folder its imports cannot be read, and each one is reported.
pub fn build(doc: &Value) -> Build {
    build_in(None, doc)
}

/// Compiles the project in `dir` (the folder that holds `project.json`): its imports are resolved from there
/// (`imports::resolve`), and every module is compiled from the document with the imported definitions in place.
pub fn build_in(dir: Option<&Path>, local: &Value) -> Build {
    let mut imports = imports::resolve(dir, local);
    let composed = imports.compose(local);
    let doc = &composed;
    // A local definition of a name an imported package defines differently: reported at the definition by the
    // vocabulary below, and kept here as a finding that names both sides.
    imports.findings.extend(symbols::project_vocabulary_detailed(doc).2);
    let world = uses(doc, "world").then(|| world::compile(doc));
    let narrative = uses(doc, "narrative").then(|| narrative::compile(doc));
    let actors = uses(doc, "actors").then(|| actors::compile(doc));
    let joins = calibration::check(doc);

    let (full_vocab, mut vocabulary) = symbols::full_vocabulary(doc);
    let mut unresolved = Vec::new();
    let mut record_unresolved = |source: &'static str, refs: Vec<nexus::Reference>| {
        for r in refs {
            vocabulary.push(world::Diagnostic {
                related: vec![format!("{}/{}", r.kind.as_str(), r.id)],
                repair: Some(format!("define {} `{}` in the view that owns it, or import a package that defines it", r.kind.as_str(), r.id)),
                ..world::Diagnostic::new(world::Severity::Warning, source, "UNRESOLVED_REFERENCE", r.at.clone(), format!("unresolved {} `{}`", r.kind.as_str(), r.id))
            });
            unresolved.push(r);
        }
    };

    // NEXUS places a name a definition uses at `<kind>/<id>`; the studio shows it at the definition's own path.
    record_unresolved("vocabulary", full_vocab.unresolved_in_definitions().into_iter().map(|r| nexus::Reference::new(r.kind, &r.id, &symbols::definition_path(doc, &r.at))).collect());
    if let Some(pkg) = world.as_ref().and_then(|w| w.package.as_ref()) {
        if let Err(e) = pkg.check_vocabulary(&full_vocab) {
            record_unresolved("world", symbols::unresolved_from_error(&e));
        }
    }
    if let Some(pkg) = actors.as_ref().and_then(|a| a.package.as_ref()) {
        if let Err(e) = pkg.check_vocabulary(&full_vocab) {
            record_unresolved("actors", symbols::unresolved_from_error(&e));
        }
    }
    if let Some(pkg) = narrative.as_ref().and_then(|n| n.package.as_ref()) {
        if let Ok(pack) = pkg.lower_to_omen() {
            if let Err(e) = pack.check_vocabulary(&full_vocab) {
                record_unresolved("narrative", symbols::unresolved_from_error(&e));
            }
        }
    }

    // What the vocabulary assigns, judged by NEXUS as the host's session will, and each request of the progressions
    // that names an actor read against it: one that nothing will carry out is reported at its beat.
    let registered = world.as_ref().map_or(&[][..], |w| &w.schemas[..]);
    let authority = authority::check(doc, &full_vocab, registered);
    // What the document says that nothing reads (SCRIBE 5: nothing is silently dropped; a field no form and no engine
    // reads is reported at the field).
    let unknown = schema::unknown_fields(local);

    // The catalog (SIGIL S08): present when the project declares any mark, reference, association or private
    // scope. Its unresolved endpoints are warnings in a draft and refuse the export, like the engines' own
    // unresolved references (AA-026); every other catalog finding is an error.
    let catalog = catalog::present(doc).then(|| {
        let mut c = catalog::of(doc);
        c.check(doc, &full_vocab);
        unresolved.extend(c.unresolved.iter().map(|(kind, id, at)| nexus::Reference::new(*kind, id.as_str(), at.as_str())));
        c
    });

    let mut build = Build { world, narrative, actors, joins, vocabulary, unresolved, symbols: symbols::symbol_file(doc), imports, composed, authority, unknown, catalog };
    locate(&mut build, dir, local);
    build
}

/// The name of a project's export files: its world id, or `project`.
pub(crate) fn export_name(doc: &Value) -> String {
    let name = text(doc.get("project").unwrap_or(&Value::Null), "world_id").to_string();
    if name.is_empty() { "project".to_string() } else { name }
}

/// Writes the locked package set of the project in `dir` to `<dir>/dist`: the package of each used module, the
/// project's one NEXUS symbol file (what it owns and, pinned, what it imports), its manifest and the lock of its
/// dependencies (NEXUS 15). The narrative is written as the readable content pack (`.cngpack.json`, the baseline)
/// and as `.cngb` (the extra). Fails, with nothing written, if the project has errors or unresolved required
/// references (AA-004), a problem in its imports among them. A project that imports is pinned to what it built
/// against: the first export writes the lock beside the document, and later builds are held to it (AA-027).
pub fn export(dir: &Path, doc: &Value) -> Result<Vec<PathBuf>, String> {
    let b = build_in(Some(dir), doc);
    let files = write_export(&b, doc, &dir.join("dist"))?;
    let lock = dir.join(imports::LOCK_FILE);
    if !list(doc, "imports").is_empty() && !lock.exists() {
        write_atomic(&lock, &pretty(&b.imports.lock(&symbols::project_owner_version(doc).0)))?;
    }
    Ok(files)
}

/// Writes what `export` writes, into `dist`, from a build already made (a living run exports into a temporary
/// folder and opens a host session on it).
pub fn write_export(b: &Build, doc: &Value, dist: &Path) -> Result<Vec<PathBuf>, String> {
    if b.errors() > 0 {
        return Err(format!("{} error(s) must be fixed before export", b.errors()));
    }
    if !b.unresolved.is_empty() {
        let first = &b.unresolved[0];
        return Err(format!(
            "{} unresolved reference(s) must be declared before export (first: {} `{}` at {})",
            b.unresolved.len(),
            first.kind.as_str(),
            first.id,
            first.at
        ));
    }
    // Everything is made before anything is written: the definition files, then the manifest that pins them.
    let documents = imports::export_documents(b, doc)?;
    let manifest = imports::manifest(b, doc)?;
    std::fs::create_dir_all(dist).map_err(|e| format!("{}: {e}", dist.display()))?;
    let name = export_name(doc);
    let mut files = Vec::new();
    for (file, value) in &documents {
        let path = dist.join(file);
        write_atomic(&path, &pretty(value))?;
        files.push(path);
        // The readable content pack is the baseline (SCRIBE §17): OMEN loads it alone, and so can a host. The binary
        // package stays as the extra, written beside it.
        if file.ends_with(".cngpack.json") {
            let package = b.narrative.as_ref().and_then(|n| n.package.as_ref()).ok_or("the narrative did not compile")?;
            let bin = dist.join(format!("{name}.cngb"));
            std::fs::write(&bin, package.encode_binary()).map_err(|e| format!("{}: {e}", bin.display()))?;
            files.push(bin);
        }
    }
    // The manifest and the lock of the dependencies make the folder a locked package set (NEXUS 15): NEXUS alone
    // resolves it and holds every definition file to its hash, and another project imports it as it stands.
    let manifest_path = dist.join(imports::MANIFEST_FILE);
    write_atomic(&manifest_path, &pretty(&manifest.to_value()))?;
    let lock_path = dist.join(imports::LOCK_FILE);
    write_atomic(&lock_path, &pretty(&b.imports.lock(&manifest.pack_id)))?;
    files.extend([manifest_path, lock_path]);
    Ok(files)
}
