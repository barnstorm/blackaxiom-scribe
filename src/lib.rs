//! SCRIBE: one authoring studio for BlackAxiom content, with a view per engine.
//!
//! - `world`: EDICT worlds (types, resources, rules, initial state, scenarios), compiled to a world package.
//! - `narrative`, `compiler`, `analysis`: OMEN conditional narrative graphs, compiled to a portable package.
//! - `actors`: ANIMUS actors (needs, goals, actions, archetypes and actors), compiled to an agent package.
//! - `symbols`: the definitions both views share, and where each is used.
//! - `workspace`, `studio`: the project document and the local web studio over it.
//!
//! A project turns on the modules it uses. Each engine runtime is the semantic authority for its content,
//! and exported packages load with that runtime alone: no editor code is needed to run them.

pub mod actors;
pub mod analysis;
pub mod compiler;
pub mod bundle;
pub mod calibration;
pub mod living;
pub mod narrative;
pub mod project;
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
pub use workspace::Project;

use nexus::Value;
use std::path::{Path, PathBuf};
use workspace::{pretty, text, uses, write_atomic};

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
    /// The project's NEXUS symbol file (`blackaxiom.symbols` v2), built for any project.
    pub symbols: Value,
}

impl Build {
    pub fn diagnostics(&self) -> Vec<world::Diagnostic> {
        let mut out: Vec<world::Diagnostic> = self.world.iter().flat_map(|w| w.diagnostics.clone()).collect();
        out.extend(self.narrative.iter().flat_map(|n| n.diagnostics.clone()));
        out.extend(self.actors.iter().flat_map(|a| a.diagnostics.clone()));
        out.extend(self.joins.iter().cloned());
        out.extend(self.vocabulary.iter().cloned());
        out
    }

    pub fn errors(&self) -> usize {
        self.diagnostics().iter().filter(|d| d.severity == world::Severity::Error).count()
    }
}

pub fn build(doc: &Value) -> Build {
    let world = uses(doc, "world").then(|| world::compile(doc));
    let narrative = uses(doc, "narrative").then(|| narrative::compile(doc));
    let actors = uses(doc, "actors").then(|| actors::compile(doc));
    let joins = calibration::check(doc);

    let (full_vocab, mut vocabulary) = symbols::full_vocabulary(doc);
    let mut unresolved = Vec::new();
    let mut record_unresolved = |source: &'static str, refs: Vec<nexus::Reference>| {
        for r in refs {
            vocabulary.push(world::Diagnostic {
                severity: world::Severity::Warning,
                source,
                path: r.at.clone(),
                message: format!("unresolved {} `{}`", r.kind.as_str(), r.id),
            });
            unresolved.push(r);
        }
    };

    record_unresolved("vocabulary", full_vocab.unresolved_in_definitions());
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

    Build {
        world,
        narrative,
        actors,
        joins,
        vocabulary,
        unresolved,
        symbols: symbols::symbol_file(doc),
    }
}

/// The name of a project's export files: its world id, or `project`.
pub(crate) fn export_name(doc: &Value) -> String {
    let name = text(doc.get("project").unwrap_or(&Value::Null), "world_id").to_string();
    if name.is_empty() { "project".to_string() } else { name }
}

/// Writes the package of each used module to `<dir>/dist`, with the project's one NEXUS symbol file. The
/// narrative is written as the readable content pack (`.cngpack.json`, the baseline) and as `.cngb` (the extra).
/// Fails if the project has errors or unresolved required references (AA-004).
pub fn export(dir: &Path, doc: &Value) -> Result<Vec<PathBuf>, String> {
    write_export(&build(doc), doc, &dir.join("dist"))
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
    std::fs::create_dir_all(dist).map_err(|e| format!("{}: {e}", dist.display()))?;
    let name = export_name(doc);
    let mut files = Vec::new();
    if let Some(w) = &b.world {
        let package = w.package.as_ref().ok_or("the world did not compile")?;
        let pack = dist.join(format!("{name}.edictpack.json"));
        write_atomic(&pack, &pretty(&package.to_value()))?;
        files.push(pack);
    }
    let symbols_path = dist.join(format!("{name}.symbols.json"));
    write_atomic(&symbols_path, &pretty(&b.symbols))?;
    files.push(symbols_path);
    if let Some((readable, _)) = bundle::readable_narrative(&b) {
        // The readable content pack is the baseline (SCRIBE §17): OMEN loads it alone, and so can a host.
        let pack = dist.join(format!("{name}.cngpack.json"));
        write_atomic(&pack, &pretty(&readable))?;
        files.push(pack);
        // The binary package stays as the extra.
        let package = b.narrative.as_ref().and_then(|n| n.package.as_ref()).ok_or("the narrative did not compile")?;
        let bin = dist.join(format!("{name}.cngb"));
        std::fs::write(&bin, package.encode_binary()).map_err(|e| format!("{}: {e}", bin.display()))?;
        files.push(bin);
    }
    if let Some(a) = &b.actors {
        let package = a.package.as_ref().ok_or("the actors did not compile")?;
        let pack = dist.join(format!("{name}.animuspack.json"));
        write_atomic(&pack, &pretty(&package.to_value()))?;
        let bindings = dist.join(format!("{name}.actorbindings.json"));
        write_atomic(&bindings, &pretty(&actors::bindings(doc)))?;
        files.extend([pack, bindings]);
    }
    Ok(files)
}
