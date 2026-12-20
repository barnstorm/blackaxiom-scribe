//! World authoring for EDICT: compile the project to a world package and run scenarios on the EDICT runtime.

pub mod compile;
mod requests;
pub mod run;

pub use compile::{compile, Compiled, Diagnostic, Severity};
