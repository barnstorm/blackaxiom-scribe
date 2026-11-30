//! SCRIBE: Conditional Narrative Graph Authoring Studio.
//!
//! Headless authoring core, schema service, deterministic compiler (canonical JSON + verified binary IR),
//! reachability analysis, scenario runner, batch simulator, counterfactual workbench, and `cng` CLI.
//! Depends only on `blackaxiom-nexus` and `blackaxiom-omen` (AUT-001, AUT-009).

pub mod analysis;
pub mod compiler;
pub mod project;
pub mod studio;
pub mod templates;

pub use analysis::{
    BatchReport, DebugAdapter, ScenarioAssertion, ScenarioInput, ScenarioOutcome, ScenarioReport,
    ScenarioSpec,
};
pub use compiler::{CompileResult, Compiler, CompilerDiagnostic, PortablePackage, SchemaRegistry};
pub use project::{AuthoringProject, EditCommand, LayoutDoc, ProjectManifest, SourceDocument};
