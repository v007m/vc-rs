use std::collections::BTreeMap;
use std::sync::Arc;

use vc_diagnostics::{Diagnostic, Diagnostics, DiagnosticsError, JsonRenderer, Render as _, Stage, Summary};
use vc_model::{Program, SourceFiles};

use crate::check_alerts;
use crate::check_schedules;
use crate::config_tree::ConfigTree;
use crate::edit::FileChange;
use crate::env_findings;
use crate::fix_json;
use crate::project::{Compiled, Overlay};
use crate::selection::Selection;
use crate::{Engine, EngineError};

/// A check's report with the program its compile gave, if any.
pub type Checked = (Option<Arc<Program>>, CheckReport);

/// What `vc check` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct CheckRequest {
    /// Report only on files at or under these paths (relative to the project root, `/`
    /// separators); every file when empty. The whole project is compiled either way, so
    /// references into other files are still checked.
    pub paths: Vec<String>,
    /// Unsaved text by project-relative path, compiled in place of the file on disk (or as a
    /// new file); the compile cache is then read but not saved. Each path must be one the
    /// editor opens ([`Engine::read_file`]).
    pub overlay: BTreeMap<String, String>,
}

/// What a check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CheckReport {
    /// The diagnostics on the selected files, in display order.
    pub diagnostics: Diagnostics,
    /// The files the diagnostics point into.
    pub files: SourceFiles,
    /// How many files were selected.
    pub checked: usize,
    /// Problems that did not affect the result, such as a compile cache that could not be
    /// read or written; one line each.
    pub notices: Vec<String>,
    /// Whether every check stage ran: the follow and lint checks wait until the errors before
    /// them are fixed (D979).
    pub complete: bool,
}

impl CheckReport {
    /// The report as `vc check --json` prints it: the diagnostics' JSON with `"complete"`, whether
    /// every check stage ran.
    ///
    /// # Errors
    ///
    /// [`DiagnosticsError`] when a span names a file the report does not hold.
    pub fn json(&self) -> Result<String, DiagnosticsError> {
        let text = JsonRenderer.render(&self.diagnostics, &self.files)?;
        let mut report: serde_json::Value =
            serde_json::from_str(&text).map_err(|error| DiagnosticsError::Json(error.to_string()))?;
        if let Some(object) = report.as_object_mut() {
            object.insert("complete".to_owned(), self.complete.into());
        }
        serde_json::to_string_pretty(&report).map_err(|error| DiagnosticsError::Json(error.to_string()))
    }

    /// Whether the report has errors and later checks are waiting on them, which `vc check` says
    /// under its count (D979).
    #[must_use]
    pub fn more_checks_follow(&self) -> bool {
        !self.complete && self.has_errors()
    }

    /// The count of each severity.
    #[must_use]
    pub fn summary(&self) -> Summary {
        self.diagnostics.summary()
    }

    /// The `runRefused` line a `--reporter json` run prints in place of its events when these
    /// errors stop it: one line holding this report as `vc check --json` writes it.
    ///
    /// # Errors
    ///
    /// [`DiagnosticsError`] when a span names a file the report does not hold.
    pub fn refused_event(&self) -> Result<String, DiagnosticsError> {
        Ok(vc_adapter_reporters::run_refused(&JsonRenderer.render(&self.diagnostics, &self.files)?))
    }

    /// Whether any diagnostic is an error.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.diagnostics.has_errors()
    }
}

impl Engine {
    /// Reads and compiles the whole project and reports the diagnostics on the selected files.
    ///
    /// Uses the compile cache the previous check left, and leaves one for the next. A cache
    /// that cannot be read or written only adds a notice. A definition file that cannot be read
    /// is reported as a V1012 error at its path. The compiler is given today's date from the
    /// clock, for expired skips (V3104), and the project's other files, for `$file` paths (V2004).
    /// An `alerts` channel no notifier builds, or whose untemplated settings its notifier
    /// refuses, is a V5117 warning, and profiles of which none is active without `--profile` a
    /// V3101 error. A `plugins` item a run would refuse (not approved, not installed, asking for
    /// more than `vibranium.lock` grants, or a `${…}` in its `config`) is a V5120 warning, and a
    /// `reports.formats` name that is an installed plugin other than a reporter V2302. Each
    /// `http.tls` file written as text is read: one that cannot be is V2011, one that does not
    /// load V2012, a client certificate expiring within 30 days V3107 and one not valid today
    /// V3108, and a client key others can read V4012 (D408–D411); a check of `paths` that leave
    /// out the config reads none of them.
    ///
    /// # Errors
    ///
    /// [`EngineError::Sources`] when the project cannot be searched or a `paths` glob does not
    /// parse;
    /// [`EngineError::NoFilesMatch`] when a requested path selects no definition file;
    /// [`EngineError::Edit`] when an `overlay` path is not one the editor opens, or links out
    /// of the project or to a hidden file, and [`EngineError::Sources`] when the file there
    /// cannot be read.
    pub fn check(&self, request: &CheckRequest) -> Result<CheckReport, EngineError> {
        let overlay = request.overlay.iter().map(|(path, text)| self.unsaved(path, text));
        let overlay = overlay.collect::<Result<Vec<_>, _>>()?;
        self.check_compiled((&overlay, Overlay::Edits), request).map(|(_, report)| report)
    }

    /// [`Engine::check`] on the blocking pool, for a caller on the runtime: the check reads and
    /// decodes the `http.tls` material, and a PKCS#12 bundle's key derivation is slow (#138).
    ///
    /// # Errors
    ///
    /// As [`Engine::check`]; [`EngineError::Internal`] when the check panics.
    pub async fn check_blocking(self: Arc<Self>, request: CheckRequest) -> Result<CheckReport, EngineError> {
        let checking = tokio::task::spawn_blocking(move || self.check(&request));
        checking.await.map_err(|error| EngineError::Internal { reason: error.to_string() })?
    }

    /// [`Engine::check`]'s report on `request.paths`, with `overlay` in place of the files on
    /// disk, and the program the compile gave when the compile, as a run's does, found no error:
    /// an error only the check's findings add leaves it in place.
    pub(crate) fn check_compiled(
        &self,
        (overlay, whose): (&[FileChange], Overlay),
        request: &CheckRequest,
    ) -> Result<Checked, EngineError> {
        let compiled = self.compiled_from(overlay, whose)?;
        let failed = compiled.diagnostics.has_errors();
        let mut compiled = self.with_check_findings(compiled, &request.paths);
        fix_json::demote_untakable(&mut compiled.diagnostics, &compiled.files);
        let program = compiled.program.clone();
        let mut report = Self::selected(compiled, request)?;
        let (findings, dot_env) = self.environment_findings(program.as_deref());
        report.diagnostics.extend(env_findings::diagnostics(&findings, dot_env.as_deref(), &mut report.files));
        report.diagnostics.sort();
        Ok((program.filter(|_| !failed), report))
    }

    /// `compiled` with what a check of `paths` finds beyond the compiler: alerts, profiles,
    /// plugins and `http.tls` files, as [`Engine::check`] lists them. The `http.tls` files are
    /// read only when `paths` select the config, the one file their findings are on.
    pub(crate) fn with_check_findings(&self, mut compiled: Compiled, paths: &[String]) -> Compiled {
        let mut found = self.config_findings(compiled.program.as_deref(), (&compiled.files, paths));
        if let Some(program) = compiled.program.clone() {
            compiled.stages.insert(Stage::Engine);
            found.extend(self.mock_findings(&program, &mut compiled));
        }
        compiled.diagnostics.extend(found);
        compiled.diagnostics.stamp(Stage::Engine);
        compiled
    }

    /// What the config's alerts, schedules, profiles, plugins and, when `paths` select the
    /// config, `http.tls` files give, the config parsed once for them all.
    fn config_findings(&self, program: Option<&Program>, (files, paths): (&SourceFiles, &[String])) -> Vec<Diagnostic> {
        let config = ConfigTree::new(files);
        let mut found = check_alerts::unknown_channels(&config, &self.channels());
        let Some(program) = program else { return found };
        found.extend(self.channel_settings(program, &config));
        found.extend(check_schedules::diagnostics(&config, program));
        found.extend(self.no_active_profile(program, &config));
        found.extend(self.plugin_problems(program, &config));
        if config_selected(paths, files) {
            found.extend(self.tls_problems(program, &config));
        }
        found
    }

    /// The diagnostics of `compiled` on the files `request` selects.
    pub(crate) fn selected(compiled: Compiled, request: &CheckRequest) -> Result<CheckReport, EngineError> {
        let complete = [Stage::Follow, Stage::Lint].iter().all(|stage| compiled.stages.contains(stage));
        let (diagnostics, files, notices) = compiled.shown();
        let selection = Selection::new(&request.paths, &files)?;
        let mut diagnostics = selection.keep(diagnostics, &files);
        diagnostics.sort();
        Ok(CheckReport { checked: selection.count(&files), diagnostics, files, notices, complete })
    }

    /// `text` in the editor at `path`, as a change to compile in place of the file.
    pub(crate) fn unsaved(&self, path: &str, text: &str) -> Result<FileChange, EngineError> {
        let path = self.editor_path(path)?.to_string();
        Ok(FileChange { path, before: None, after: text.to_owned(), moved_from: None })
    }
}

/// Whether `paths` select the project's config.
fn config_selected(paths: &[String], files: &SourceFiles) -> bool {
    let Some((_, config)) = check_alerts::config(files) else { return false };
    Selection::new(paths, files).is_ok_and(|selection| selection.selects(config))
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
