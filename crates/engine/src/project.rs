//! Reads and compiles the project once per command: what `check`, `plan`, `list` and `run`
//! share.

use std::collections::BTreeSet;
use std::sync::Arc;

use vc_compiler::{CompileCache, CompileInput, SourceGlobs};
use vc_diagnostics::{Diagnostics, Stage, Stages};
use vc_interfaces::{Discovery, SourceError, SourceFilter};
use vc_model::{DEFAULT_SECRETS_SCHEMA, FileKind, Program, SourceFile, SourceFiles, SourcePath, SourceSpan};

use crate::edit::{self, FileChange};
use crate::{CheckReport, Engine, EngineError};
use crate::{adhoc, build_map};

/// The project as compiled: the program when nothing stops one, every diagnostic (discovery
/// problems included), the files they point into and where the config writes a client key or
/// passphrase as text.
pub struct Compiled {
    pub program: Option<Arc<Program>>,
    pub diagnostics: Diagnostics,
    pub files: SourceFiles,
    pub notices: Vec<String>,
    pub secrets: Vec<SourceSpan>,
    /// The steps that ran, as [`vc_compiler::Compiled::stages`].
    pub stages: Stages,
    /// The files discovery found that are not definitions, such as the recordings under
    /// `mocks/` that `vc check` reads (D1000); empty when the compile was of some files only.
    pub assets: Vec<SourcePath>,
}

impl Compiled {
    /// The diagnostics, files and notices to show, with the config's client keys and passphrases
    /// masked in every diagnostic, those added after the compile too (D353). Every report of
    /// the diagnostics is made from these.
    pub fn shown(self) -> (Diagnostics, SourceFiles, Vec<String>) {
        (vc_compiler::masked(self.diagnostics, &self.secrets), self.files, self.notices)
    }
}

/// A program without errors, and the compile's notices.
pub type Valid = (Arc<Program>, Vec<String>);

/// Whose changes a compile takes in place of the files on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    /// An edit's or the editor's: a `callback:` function in them is V2325, as on disk.
    Edits,
    /// An SDK's builders' files ([`Engine::compile`]), which may hold `callback:` functions
    /// (D1071).
    Sdk,
}

impl Engine {
    /// Reads the whole project and compiles it, through the compile cache, then again with the
    /// data and hook files the compile wanted ([`Engine::compile_wanted`]).
    ///
    /// The compiler is given today's date from the clock, for expired skips (V3104), and the
    /// project's other files, for `$file` paths (V2004), and `.env.schema`, for the secret names
    /// (V2106, V2107). A definition file, wanted file or schema that cannot be read is a V1012
    /// error at its path; a cache that cannot be read or written only adds a notice.
    pub(crate) fn compiled(&self) -> Result<Compiled, EngineError> {
        self.compiled_with(&[])
    }

    /// As [`Engine::compiled`], with `changes` in place of the files they change; the cache is
    /// then read but not saved, since the files on disk did not change. A change to
    /// `.env.schema` is the schema the compile reads.
    pub(crate) fn compiled_with(&self, changes: &[FileChange]) -> Result<Compiled, EngineError> {
        self.compiled_from(changes, Overlay::Edits)
    }

    /// As [`Engine::compiled_with`], with changes that are `overlay`'s.
    pub(crate) fn compiled_from(&self, changes: &[FileChange], overlay: Overlay) -> Result<Compiled, EngineError> {
        let mut found = self.discover()?;
        let (schema, definitions) = schema_change(changes)?;
        let secret_schema = schema.or_else(|| vc_interfaces::secret_schema(&*self.sources, &mut found));
        let mut notices = Vec::new();
        let previous = self.previous_cache(&mut notices);
        edit::overlay(&mut found.files, &definitions)?;
        let added = self.plugins_added(&found.files, &mut notices);
        let input = CompileInput {
            files: found.files,
            previous: previous.clone(),
            today: Some(self.clock.today()),
            assets: Some(found.assets.iter().cloned().collect()),
            secret_schema,
            callback_files: callback_files(&definitions, overlay),
            plugin_types: added.types,
            plugin_scorers: added.scorers,
            plugin_formats: added.formats,
        };
        let (compiled, unread) = self.compile_wanted(input)?;
        if changes.is_empty() {
            self.save_cache(&compiled.cache, &previous, &mut notices);
        }
        let (diagnostics, mut files) = (compiled.diagnostics, compiled.files);
        let mut diagnostics = adhoc::unlinted(diagnostics, (&files, changes));
        vc_interfaces::add_problems(&found.problems, &mut diagnostics, &mut files);
        vc_interfaces::add_problems(&unread, &mut diagnostics, &mut files);
        vc_interfaces::add_yml_warnings(&found.assets, &mut diagnostics, &mut files);
        notices.extend(build_map::point_back(&*self.sources, (&files, changes), &mut diagnostics));
        diagnostics.stamp(Stage::Unit);
        let (program, secrets, stages) = (compiled.program, compiled.secrets, compiled.stages);
        Ok(Compiled { program, diagnostics, files, notices, secrets, stages, assets: found.assets })
    }

    /// The config, `.env.schema` and the api files `file_ids` name, compiled without the rest
    /// of the project: what `vc sync` renders `source.headers` from, so an error in another file
    /// never stops a sync (D313). The cache is neither read nor saved; discovery problems are
    /// left to the command that opens the files.
    pub(crate) fn compiled_apis(&self, file_ids: &[String]) -> Result<Compiled, EngineError> {
        let mut found = self.discover()?;
        let secret_schema = vc_interfaces::secret_schema(&*self.sources, &mut found);
        found.files.retain(|file| match file.kind() {
            Some(FileKind::Config) => true,
            Some(FileKind::Api) => file_ids.iter().any(|id| *id == FileKind::Api.file_id(file.path.as_str())),
            _ => false,
        });
        let added = self.plugins_added(&found.files, &mut Vec::new());
        let input = CompileInput {
            files: found.files,
            previous: CompileCache::new(),
            today: Some(self.clock.today()),
            assets: Some(found.assets.into_iter().collect()),
            secret_schema,
            callback_files: BTreeSet::new(),
            plugin_types: added.types,
            plugin_scorers: added.scorers,
            plugin_formats: added.formats,
        };
        let (compiled, unread) = self.compile_wanted(input)?;
        let (mut diagnostics, mut files) = (compiled.diagnostics, compiled.files);
        vc_interfaces::add_problems(&unread, &mut diagnostics, &mut files);
        diagnostics.stamp(Stage::Unit);
        let (program, secrets, stages) = (compiled.program, compiled.secrets, compiled.stages);
        Ok(Compiled { program, diagnostics, files, notices: Vec::new(), secrets, stages, assets: Vec::new() })
    }

    /// The compiled program, for the commands that need one, and the compile's notices.
    ///
    /// # Errors
    ///
    /// [`EngineError::Invalid`] with every diagnostic when any is an error, and the errors of
    /// [`Engine::compiled`].
    pub(crate) fn program(&self) -> Result<Valid, EngineError> {
        self.program_with(&[])
    }

    /// As [`Engine::program`], compiled with `changes` in place of the files they change.
    pub(crate) fn program_with(&self, changes: &[FileChange]) -> Result<Valid, EngineError> {
        let compiled = self.compiled_with(changes)?;
        match compiled.program.clone() {
            Some(program) if !compiled.diagnostics.has_errors() => Ok((program, compiled.notices)),
            _ => {
                let (diagnostics, files, notices) = compiled.shown();
                Err(invalid(diagnostics, files, notices))
            }
        }
    }

    /// The project's files, found with the config's `paths` globs: discovery runs again with
    /// them only when the config writes some.
    pub(crate) fn discover(&self) -> Result<Discovery, EngineError> {
        let found = self.walk(&SourceFilter::default())?;
        written_filter(&found)?.map_or(Ok(found), |filter| self.walk(&filter))
    }

    /// The filter discovery uses: the config's `paths` globs, or the default one when it writes
    /// none; only the config is read. `vc watch` reports the saves it lets through, and the web
    /// UI's editor opens only the paths it allows.
    ///
    /// # Errors
    ///
    /// [`EngineError::Sources`] when the folder cannot be read or a glob does not parse.
    pub(crate) fn source_filter(&self) -> Result<SourceFilter, EngineError> {
        let config: Vec<SourcePath> =
            vc_model::CONFIG_FILES.iter().filter_map(|name| SourcePath::new(name).ok()).collect();
        let read = self.sources.read(&config).map_err(sources_error)?;
        Ok(written_filter(&read)?.unwrap_or_default())
    }

    /// `.env.schema` as it is now, for an import to add the secret names it references; none
    /// when the project has none. One there that cannot be read is a V1012 error, not none.
    pub(crate) fn secrets_schema(&self) -> Result<Option<SourceFile>, EngineError> {
        let path = SourcePath::new(DEFAULT_SECRETS_SCHEMA).map_err(sources_error)?;
        let mut read = self.sources.read(&[path]).map_err(sources_error)?;
        read.problems.retain(|problem| !matches!(problem, SourceError::Missing { .. }));
        if read.problems.is_empty() {
            return Ok(read.files.pop());
        }
        let (mut diagnostics, mut files) = (Diagnostics::default(), SourceFiles::default());
        vc_interfaces::add_problems(&read.problems, &mut diagnostics, &mut files);
        Err(invalid(diagnostics, files, Vec::new()))
    }

    fn walk(&self, filter: &SourceFilter) -> Result<Discovery, EngineError> {
        self.sources.discover(filter).map_err(sources_error)
    }

    /// Saves `cache` unless it remembers the same files as `previous`, which the store holds.
    fn save_cache(&self, cache: &CompileCache, previous: &CompileCache, notices: &mut Vec<String>) {
        if cache == previous {
            return;
        }
        if let Err(error) = self.compile_cache.save(&cache.to_bytes()) {
            notices.push(format!("the compile cache was not saved: {error}"));
        }
    }

    fn previous_cache(&self, notices: &mut Vec<String>) -> CompileCache {
        match self.compile_cache.load() {
            Ok(Some(bytes)) => CompileCache::from_bytes(&bytes),
            Ok(None) => CompileCache::new(),
            Err(error) => {
                notices.push(format!("the compile cache was not used: {error}"));
                CompileCache::new()
            }
        }
    }
}

/// The error that carries `diagnostics`, sorted, as a check report over every file.
pub fn invalid(diagnostics: Diagnostics, files: SourceFiles, notices: Vec<String>) -> EngineError {
    let mut diagnostics = diagnostics;
    diagnostics.sort();
    let checked = files.len();
    EngineError::Invalid(Box::new(CheckReport { diagnostics, files, checked, notices, complete: true }))
}

pub fn sources_error(error: impl std::fmt::Display) -> EngineError {
    EngineError::Sources { reason: error.to_string() }
}

/// The `.env.schema` a set of changes writes, and the other changes.
type SchemaSplit = (Option<SourceFile>, Vec<FileChange>);

/// The `.env.schema` that `changes` write, and the other changes.
fn schema_change(changes: &[FileChange]) -> Result<SchemaSplit, EngineError> {
    let (schema, definitions): (Vec<_>, Vec<_>) =
        changes.iter().cloned().partition(|change| change.path == DEFAULT_SECRETS_SCHEMA);
    let Some(change) = schema.into_iter().next_back() else { return Ok((None, definitions)) };
    let path = SourcePath::new(&change.path).map_err(edit::internal)?;
    let file = vc_interfaces::source_file(path, change.after.into_bytes()).map_err(edit::internal)?;
    Ok((Some(file), definitions))
}

/// The files of `changes` that may hold `callback:` functions: all of an SDK's, none of an edit's.
fn callback_files(changes: &[FileChange], overlay: Overlay) -> BTreeSet<SourcePath> {
    let paths = changes.iter().filter_map(|change| SourcePath::new(&change.path).ok());
    if overlay == Overlay::Sdk { paths.collect() } else { BTreeSet::new() }
}

/// The filter of the `paths` globs the config in `found` writes; none when it writes none.
fn written_filter(found: &Discovery) -> Result<Option<SourceFilter>, EngineError> {
    let globs = SourceGlobs::of(&found.files);
    if globs.is_default() {
        return Ok(None);
    }
    SourceFilter::written(&globs.include, globs.exclude.as_deref()).map(Some).map_err(sources_error)
}
