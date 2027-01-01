//! The web UI editor's files (M9b): one project file's text with its digest, and a save that is
//! refused when the file changed since the editor opened it. Only the config, the root
//! `.env.schema` (secret names, never values; D247) and the api, test and load files outside
//! hidden folders are opened this way, so `.env`, `.git/`, `.vibranium/`
//! and the rest of the folder are never read or written through the UI, nor what a link leads
//! to outside the project or in a hidden folder, nor a path discovery leaves out (`paths`
//! globs, `node_modules/` by default, ignore files). A save is not guarded
//! (D107): the editor keeps text with errors, and gets the project's diagnostics back. The
//! TUI's edit is: it is drafted through the compile guard and written as [`Changes`].
//!
//! A save compares the digest when it reads the file, and the writer compares the hash again
//! just before it replaces the file ([`vc_interfaces::SourceWriter::write_unchanged`]). No lock
//! is taken (locks are only for the token cache and the redactor), so a change another writer
//! makes between that second check and the replace is still lost.

use std::fmt::Write as _;

use vc_interfaces::{SourceError, content_hash};
use vc_model::{DEFAULT_SECRETS_SCHEMA, FileKind, SourceFile, SourcePath, build_mirror};

use crate::authoring::refused;
use crate::edit::{Changes, FileChange, declaring, internal};
use crate::project::sources_error;
use crate::{CheckReport, CheckRequest, Engine, EngineError};

/// What can be done about a path the editor does not open.
const PATH_HELP: &str =
    "open vibranium.config.yaml, .env.schema or a project path ending in .api.yaml, .test.yaml or .load.yaml";

/// What can be done about a path discovery leaves out.
const LEFT_OUT_HELP: &str =
    "pick a path the project reads, or change `paths` in vibranium.config.yaml or the ignore file that leaves it out";

/// What a path the editor opens holds, which decides when it opens and whether it is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorKind {
    /// `vibranium.config.yaml`: always read, so it opens even when the `paths` globs do not parse.
    Config,
    /// The root `.env.schema`: secret names, always read, never checked as a definition (D247).
    SecretsSchema,
    /// An api, test or load file outside a hidden folder: opens when discovery reads it.
    Definition,
}

/// A project file as the editor opens it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct OpenedFile {
    /// Its whole text.
    pub text: String,
    /// Its BLAKE3 hash in lowercase hex, which a save gives back to show what it changed.
    pub digest: String,
}

/// A save from the editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct SaveFile {
    /// Where, relative to the project root: `services/users/crud.test.yaml`.
    pub path: String,
    /// The file's whole new text.
    pub text: String,
    /// The digest the file had when it was opened; `None` for a file that does not exist yet.
    pub expected_digest: Option<String>,
}

/// What a save wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SavedFile {
    /// The digest of the text written.
    pub digest: String,
    /// The project's diagnostics with the file saved, or why it could not be checked; the file
    /// was written either way.
    pub check: Result<CheckReport, EngineError>,
}

impl Engine {
    /// The text of the file at `path`, with its digest.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] when the path is not the config, the root `.env.schema` or an api,
    /// test or load file outside a hidden folder, discovery leaves it out, or it links outside the project or to a
    /// hidden file; [`EngineError::NoFilesMatch`] when there is no file there;
    /// [`EngineError::Sources`] when it cannot be read or is not UTF-8, or the config's `paths`
    /// globs do not parse.
    pub fn read_file(&self, path: &str) -> Result<OpenedFile, EngineError> {
        let (path, _) = self.editable(path)?;
        let file = self.current(&path)?.ok_or_else(|| EngineError::NoFilesMatch { path: path.to_string() })?;
        Ok(OpenedFile { digest: hex(file.hash.as_bytes()), text: file.text })
    }

    /// Writes `request.text` to `request.path` when the file is as the editor opened it, then
    /// checks the project. Once the file is written, its digest comes back even when the check
    /// fails, so the next save is not stale.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] as [`Engine::read_file`]; [`EngineError::Stale`] when the file
    /// changed, appeared or was removed since it was opened; [`EngineError::Sources`] when it
    /// cannot be written.
    pub fn save_file(&self, request: &SaveFile) -> Result<SavedFile, EngineError> {
        let (path, _) = self.editable(&request.path)?;
        let before = self.current(&path)?;
        fresh(&path, before.as_ref(), request.expected_digest.as_deref())?;
        let writer = self.writer.as_ref().ok_or_else(|| internal("this engine has no folder to write into"))?;
        writer.write_unchanged(&path, &request.text, before.map(|file| file.hash)).map_err(|error| match error {
            SourceError::Changed { .. } => stale(&path, "it changed since it was opened"),
            other => sources_error(other),
        })?;
        let check = self.check(&CheckRequest::default());
        Ok(SavedFile { digest: hex(content_hash(request.text.as_bytes()).as_bytes()), check })
    }

    /// The change writing `request.text` to `request.path` makes, once the compile guard passes
    /// it, nothing written: a person's edit in the TUI, which [`Engine::write`] then writes. It
    /// is the person's, so no agent policy or agent log applies (as D241). Text the same as the
    /// file's is no change. Unlike [`Engine::save_file`] (D227), text that adds an error is
    /// refused.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] as [`Engine::read_file`], or when the text adds an error, naming
    /// it; [`EngineError::Stale`] as [`Engine::save_file`]; [`EngineError::Sources`] when the
    /// file or the project cannot be read.
    pub fn edit_file(&self, request: &SaveFile) -> Result<Changes, EngineError> {
        self.edit_file_declaring(request, &[])
    }

    /// As [`Engine::edit_file`], the compile guard reading the project's `.env.schema` with
    /// `names` declared in it (D1850); that schema change, never written, follows the file's.
    pub(crate) fn edit_file_declaring(&self, request: &SaveFile, names: &[&str]) -> Result<Changes, EngineError> {
        let (path, _) = self.editable(&request.path)?;
        let before = self.current(&path)?;
        fresh(&path, before.as_ref(), request.expected_digest.as_deref())?;
        if before.as_ref().is_some_and(|file| file.text == request.text) {
            return Ok(Changes::default());
        }
        let project = self.authoring()?;
        let title = format!("{} {path}", if before.is_some() { "Edit" } else { "Create" });
        let before = before.map(|file| file.text);
        let change = FileChange { path: path.to_string(), before, after: request.text.clone(), moved_from: None };
        let mut files = vec![change];
        let schema = if names.is_empty() { None } else { self.secrets_schema()? };
        files.extend(schema.and_then(|schema| declaring(&schema, names)).map(|(change, _)| change));
        self.guarded(&project, Changes { files, titles: vec![title] })
    }

    /// Sends the api, test or load file at `path` to the system's trash (D683) when it is the
    /// file the editor opened with `expected_digest`, and gives where it went as the system
    /// names it, or an empty string. Nothing is deleted.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] as [`Engine::read_file`], and for the config or `.env.schema`;
    /// [`EngineError::NoFilesMatch`] when there is no file there; [`EngineError::Stale`] when it
    /// changed since it was opened; [`EngineError::Sources`] when the trash does not take it.
    pub fn trash_file(&self, path: &str, expected_digest: &str) -> Result<String, EngineError> {
        let path = self.definition_path(path)?;
        let file = self.current(&path)?.ok_or_else(|| EngineError::NoFilesMatch { path: path.to_string() })?;
        fresh(&path, Some(&file), Some(expected_digest))?;
        let writer = self.writer.as_ref().ok_or_else(|| internal("this engine has no folder to write into"))?;
        writer.trash(&path, file.hash).map_err(|error| match error {
            SourceError::Changed { .. } => stale(&path, "it changed since it was opened"),
            other => sources_error(other),
        })
    }

    /// `text` as the path of an api, test or load file the editor opens: never the config or
    /// `.env.schema`, which hold no items to refer to and are never trashed.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] and [`EngineError::Sources`] as [`Engine::read_file`].
    pub(crate) fn definition_path(&self, text: &str) -> Result<SourcePath, EngineError> {
        match self.editable(text)? {
            (path, EditorKind::Definition) => Ok(path),
            (path, _) => Err(refused(format!("`{path}` is not an api, test or load file"), PATH_HELP)),
        }
    }

    /// `text` as a definition path the editor checks unsaved: the config or an api, test or load
    /// file outside a hidden folder that discovery reads, that is not a link out of the project
    /// or to a hidden file and that can be read when it is there. A file that is not there yet is
    /// a path the editor may create. `.env.schema` is not a definition, so it is not checked.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] and [`EngineError::Sources`] as [`Engine::read_file`].
    pub(crate) fn editor_path(&self, text: &str) -> Result<SourcePath, EngineError> {
        match self.editable(text)? {
            (path, EditorKind::SecretsSchema) => {
                Err(refused(format!("`{path}` is not a definition file to check"), PATH_HELP))
            }
            (path, EditorKind::Config | EditorKind::Definition) => {
                self.current(&path)?;
                Ok(path)
            }
        }
    }

    /// `text` as an overlay path an SDK compiles ([`Engine::compile`]): a path the editor checks
    /// ([`Engine::editor_path`]), or an api, test or load path under `.vibranium/build/<ts|py|go>/`,
    /// which stands in for the YAML `vc build` writes there (D335). The rest of `.vibranium/`
    /// stays refused, and so does a mirror path through a linked folder or a file that links
    /// out of the project (D1046).
    ///
    /// # Errors
    ///
    /// As [`Engine::editor_path`].
    pub(crate) fn overlay_path(&self, text: &str) -> Result<SourcePath, EngineError> {
        let path =
            SourcePath::new(text).map_err(|_| refused(format!("`{text}` is not a path in the project"), PATH_HELP))?;
        let Some(mirror) = build_mirror(path.as_str()) else { return self.editor_path(text) };
        if self.sources.linked(&path) {
            return Err(refused(
                format!("`{text}` goes through a link to a folder, which may lead out of the project"),
                PATH_HELP,
            ));
        }
        match definition(mirror) {
            Ok((_, EditorKind::Definition)) => self.current(&path).map(|_| path),
            _ => Err(not_opened(text)),
        }
    }

    /// The file at `path` as it is now; `None` when there is no file there. A file that is there
    /// but cannot be read, or is not UTF-8, is an error, so a save never takes it for a new file.
    fn current(&self, path: &SourcePath) -> Result<Option<SourceFile>, EngineError> {
        let mut read = self.sources.read(std::slice::from_ref(path)).map_err(sources_error)?;
        match read.problems.pop() {
            None => Ok(read.files.pop()),
            Some(SourceError::Missing { .. }) => Ok(None),
            Some(SourceError::OutsideRoot { .. }) => {
                Err(refused(format!("`{path}` links to a file outside the project or a hidden one"), PATH_HELP))
            }
            Some(problem) => Err(sources_error(problem)),
        }
    }

    /// `text` as a definition path the editor opens ([`definition`]) that discovery would read:
    /// the config's `paths` globs and the project's ignore files keep it in. The config and
    /// `.env.schema` are always read, so they open even when the globs do not parse.
    fn editable(&self, text: &str) -> Result<(SourcePath, EditorKind), EngineError> {
        let (path, kind) = definition(text)?;
        let read = match kind {
            EditorKind::Config | EditorKind::SecretsSchema => true,
            EditorKind::Definition => self.source_filter()?.allows(&path) && !self.sources.ignores(&path),
        };
        if read {
            return Ok((path, kind));
        }
        Err(refused(format!("`{path}` is a path the project leaves out of discovery"), LEFT_OUT_HELP))
    }
}

/// `text` as a project path naming the config, the root `.env.schema` (D247) or an api, test or
/// load file outside a hidden folder. No other hidden path opens: not `.env`, not `.env.local`,
/// not a `.env.schema` in a folder.
fn definition(text: &str) -> Result<(SourcePath, EditorKind), EngineError> {
    let path =
        SourcePath::new(text).map_err(|_| refused(format!("`{text}` is not a path in the project"), PATH_HELP))?;
    let kind = match FileKind::from_path(&path) {
        _ if path.as_str() == DEFAULT_SECRETS_SCHEMA => EditorKind::SecretsSchema,
        Some(_) if path.is_hidden() => return Err(not_opened(text)),
        Some(FileKind::Config) => EditorKind::Config,
        Some(_) => EditorKind::Definition,
        None => return Err(not_opened(text)),
    };
    Ok((path, kind))
}

/// The refusal of `text`, which names no file the editor opens.
fn not_opened(text: &str) -> EngineError {
    refused(format!("`{text}` is not a definition file the editor opens"), PATH_HELP)
}

/// Whether the file at `path`, `before`, is the one the editor opened with `expected`.
fn fresh(path: &SourcePath, before: Option<&SourceFile>, expected: Option<&str>) -> Result<(), EngineError> {
    let reason = match (before, expected) {
        (None, None) => return Ok(()),
        (Some(file), Some(digest)) if hex(file.hash.as_bytes()) == digest => return Ok(()),
        (Some(_), Some(_)) => "it changed since it was opened",
        (Some(_), None) => "it exists already",
        (None, Some(_)) => "it was removed since it was opened",
    };
    Err(stale(path, reason))
}

/// The refusal of a save over `path`, which is not the file the editor opened, for `reason`.
fn stale(path: &SourcePath, reason: &str) -> EngineError {
    EngineError::Stale { reason: format!("{path}: nothing was written: {reason}") }
}

/// `bytes` in lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
#[path = "editor_files_tests.rs"]
mod tests;
