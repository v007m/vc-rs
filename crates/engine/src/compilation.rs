//! The program an SDK compiles from its builders' overlay files and then runs or exports, through
//! `vc sdk serve` (D334, D335). It is compiled as [`Engine::check`] compiles the editor's unsaved
//! text: there is no second compile path.

use std::collections::BTreeMap;
use std::sync::Arc;

use vc_model::{Program, SourcePath};

use crate::edit::{FileChange, internal};
use crate::format::formatted;
use crate::project::{Overlay, Valid};
use crate::{Callbacks, CheckReport, CheckRequest, Engine, EngineError};

/// A program compiled without errors from overlay files: what a `vc sdk serve` program handle
/// holds. The program is immutable and shared; a run of it plans it as `vc run` plans the files on
/// disk.
#[derive(Clone, Debug)]
pub struct CompiledProgram {
    program: Arc<Program>,
    overlay: BTreeMap<String, String>,
    notices: Vec<String>,
    callbacks: Option<Callbacks>,
}

impl CompiledProgram {
    /// The overlay files it was compiled with, by project-relative path (`/` separators).
    #[must_use]
    pub const fn overlay(&self) -> &BTreeMap<String, String> {
        &self.overlay
    }

    /// This program, its `callback:` hooks sent through `callbacks` when it runs (D1072): `vc sdk
    /// serve`'s session channel. Without one a callback fails V5115.
    #[must_use]
    pub fn calling(self, callbacks: Callbacks) -> Self {
        Self { callbacks: Some(callbacks), ..self }
    }

    /// The channel its callbacks go through, when it has one.
    pub(crate) fn callbacks(&self) -> Option<Callbacks> {
        self.callbacks.clone()
    }

    /// The program.
    pub(crate) fn program(&self) -> &Program {
        &self.program
    }

    /// The program and its compile's notices, which a run of it reports as `vc run` reports its
    /// own compile's.
    pub(crate) fn valid(&self) -> Valid {
        (Arc::clone(&self.program), self.notices.clone())
    }
}

/// The same compile: one program, shared, from the same overlay files.
impl PartialEq for CompiledProgram {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.program, &other.program) && self.overlay == other.overlay
    }
}

impl Eq for CompiledProgram {}

/// What [`Engine::compile`] gives: the diagnostics, and the program when the compile found no
/// error.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Compilation {
    /// The program; `None` when the compile found an error. An error only [`Engine::check`]'s
    /// findings beyond the compiler give (a schedule, alert or plugin problem) does not stop it,
    /// as it does not stop a run of the files on disk.
    pub program: Option<CompiledProgram>,
    /// The diagnostics on the whole project, as [`Engine::check`] reports them.
    pub report: CheckReport,
}

impl Engine {
    /// Compiles the project with `overlay` (unsaved text by project-relative path) in place of
    /// the files on disk, as [`Engine::check`] does, and keeps the program when the compile, as
    /// a run's, found no error; the report still has every diagnostic the check finds. An
    /// overlay path may also be an api, test or load path under `.vibranium/build/<ts|py|go>/`,
    /// which stands in for the YAML `vc build` writes there: its file ID is that of the path it
    /// mirrors, so a project file with the same ID is V2001 (D335).
    ///
    /// # Errors
    ///
    /// As [`Engine::check`]: [`EngineError::Edit`] when an overlay path is not a definition file
    /// inside the project, or links out of it, and [`EngineError::Sources`] when the project
    /// cannot be read.
    pub fn compile(&self, overlay: &BTreeMap<String, String>) -> Result<Compilation, EngineError> {
        let changes = overlay.iter().map(|(path, text)| self.overlay_change(path, text));
        let changes = changes.collect::<Result<Vec<_>, _>>()?;
        let overlay = changes.iter().map(|change| (change.path.clone(), change.after.clone())).collect();
        let (program, report) = self.check_compiled((&changes, Overlay::Sdk), &CheckRequest::default())?;
        let notices = report.notices.clone();
        let program = program.map(|program| CompiledProgram { program, overlay, notices, callbacks: None });
        Ok(Compilation { program, report })
    }

    /// `text` at `path` as a change to compile in place of the file there.
    fn overlay_change(&self, path: &str, text: &str) -> Result<FileChange, EngineError> {
        let path = self.overlay_path(path)?.to_string();
        Ok(FileChange { path, before: None, after: text.to_owned(), moved_from: None })
    }
}

/// `text`, an overlay file at `path` that compiled, in the house style.
pub fn exported(path: &str, text: &str) -> Result<String, EngineError> {
    formatted(SourcePath::new(path).map_err(internal)?, text, false)
}

#[cfg(test)]
#[path = "compilation_tests.rs"]
mod tests;
