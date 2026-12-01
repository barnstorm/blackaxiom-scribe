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
}

impl Build {
    pub fn diagnostics(&self) -> Vec<world::Diagnostic> {
        let mut out: Vec<world::Diagnostic> = self.world.iter().flat_map(|w| w.diagnostics.clone()).collect();
        out.extend(self.narrative.iter().flat_map(|n| n.diagnostics.clone()));
        out.extend(self.actors.iter().flat_map(|a| a.diagnostics.clone()));
        out.extend(self.joins.iter().cloned());
        out
    }

    pub fn errors(&self) -> usize {
        self.diagnostics().iter().filter(|d| d.severity == world::Severity::Error).count()
    }
}

pub fn build(doc: &Value) -> Build {
    Build {
        world: uses(doc, "world").then(|| world::compile(doc)),
        narrative: uses(doc, "narrative").then(|| narrative::compile(doc)),
        actors: uses(doc, "actors").then(|| actors::compile(doc)),
        joins: calibration::check(doc),
    }
}

/// Writes the package of each used module to `<dir>/dist`, with the symbol table. Fails if the project has errors.
pub fn export(dir: &Path, doc: &Value) -> Result<Vec<PathBuf>, String> {
    let b = build(doc);
    if b.errors() > 0 {
        return Err(format!("{} error(s) must be fixed before export", b.errors()));
    }
    let dist = dir.join("dist");
    std::fs::create_dir_all(&dist).map_err(|e| format!("{}: {e}", dist.display()))?;
    let name = text(doc.get("project").unwrap_or(&Value::Null), "world_id").to_string();
    let mut files = Vec::new();
    if let Some(w) = &b.world {
        let package = w.package.as_ref().ok_or("the world did not compile")?;
        let pack = dist.join(format!("{name}.edictpack.json"));
        write_atomic(&pack, &pretty(&package.to_value()))?;
        let symbols = dist.join(format!("{name}.symbols.json"));
        write_atomic(&symbols, &pretty(&w.symbols))?;
        files.extend([pack, symbols]);
    }
    if let Some(n) = &b.narrative {
        let package = n.package.as_ref().ok_or("the narrative did not compile")?;
        let pack = dist.join(format!("{name}.cngb"));
        std::fs::write(&pack, package.encode_binary()).map_err(|e| format!("{}: {e}", pack.display()))?;
        files.push(pack);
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
