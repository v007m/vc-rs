//! What an authoring command would write, and the compile guard every such write passes (D107):
//! a change that would add an error `vc check` reports is refused, so nothing is written.

use std::ops::Range;

use vc_diagnostics::{Diagnostic, Diagnostics, Stages, TextEdit};
use vc_interfaces::{SourceError, SourceWriter, content_hash};
use vc_model::{SourceFile, SourceFiles, SourcePath, schema_names};

use crate::editor_files::hex;
use crate::project::sources_error;
use crate::snapshot_guard::is_snapshot;
use crate::{Engine, EngineError};

/// One definition file an authoring command changes or creates.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FileChange {
    /// Where the file is, relative to the project root, with `/` separators.
    pub path: String,
    /// Its text now; `None` for a new file.
    pub before: Option<String>,
    /// Its text after the change.
    pub after: String,
    /// Where the file was before a move (`vc rename` of a file ID); written to `path`, then
    /// removed from here.
    pub moved_from: Option<String>,
}

/// What an authoring command would write. The engine never writes it: the app shows it, asks
/// when it should, and writes each file's `after` text to its path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Changes {
    /// The files, in path order.
    pub files: Vec<FileChange>,
    /// What each change does, one line each: `Rename to listsUsers`.
    pub titles: Vec<String>,
}

impl FileChange {
    /// The change as a unified diff with three lines of context, headed by the path.
    #[must_use]
    pub fn diff(&self) -> String {
        let before = self.before.as_deref().unwrap_or_default();
        let diff = similar::TextDiff::from_lines(before, &self.after);
        let was = self.moved_from.as_ref().unwrap_or(&self.path);
        let old = if self.before.is_some() { format!("a/{was}") } else { "/dev/null".to_owned() };
        diff.unified_diff().context_radius(3).header(&old, &format!("b/{}", self.path)).to_string()
    }
}

impl Changes {
    /// Whether nothing would change.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

impl Engine {
    /// Writes `changes`, as a guarded engine call returned them, through the source writer.
    /// Apps cannot build [`Changes`] themselves, so only text the guard passed is written.
    ///
    /// # Errors
    ///
    /// [`EngineError::Sources`] naming the first file that could not be written; the files
    /// before it are written. A moved file is written at its new path before the old one is
    /// removed. A spec snapshot `openapi/<fileId>.yaml` replaces the file there only while it is
    /// still the one read, or still not there.
    pub fn write(&self, changes: &Changes) -> Result<(), EngineError> {
        self.write_each(changes, false)
    }

    /// Writes each file of `changes`, every one only while it is the text the change was made
    /// from when `every` is set, else only a spec snapshot.
    pub(crate) fn write_each(&self, changes: &Changes, every: bool) -> Result<(), EngineError> {
        let writer = self.writer.as_ref().ok_or_else(|| internal("this engine has no folder to write into"))?;
        for change in &changes.files {
            let path = SourcePath::new(&change.path).map_err(internal)?;
            written(writer.as_ref(), &path, (change, every)).map_err(|error| match error {
                SourceError::Changed { .. } if every => changed(&change.path),
                other => sources_error(other),
            })?;
            if let Some(was) = &change.moved_from {
                writer.remove(&SourcePath::new(was).map_err(internal)?).map_err(sources_error)?;
            }
        }
        Ok(())
    }

    /// The digest of the files `changes` change, as they are now: what a preview of them gives
    /// and a write of them passes to [`Engine::write_previewed`]. Each file's is its
    /// [`Engine::read_file`] digest, `new` for a file the change creates.
    ///
    /// # Errors
    ///
    /// [`EngineError::Stale`] when a file is no longer the text the change was made from; as
    /// [`Engine::read_file`].
    pub fn preview_digest(&self, changes: &Changes) -> Result<String, EngineError> {
        let mut digests = Vec::with_capacity(changes.files.len());
        for change in &changes.files {
            let Some(before) = &change.before else {
                digests.push("new".to_owned());
                continue;
            };
            let opened = self.read_file(&change.path)?;
            if &opened.text != before {
                return Err(changed(&change.path));
            }
            digests.push(opened.digest);
        }
        Ok(digests.join(","))
    }

    /// Writes `changes` as [`Engine::write`] does, but only while their files are the ones a
    /// preview with `digest` showed: the digest is compared first, then each file is written
    /// only while its bytes are still the ones the change was made from
    /// ([`SourceWriter::write_unchanged`]), so a save made between the two is not overwritten.
    ///
    /// # Errors
    ///
    /// [`EngineError::Stale`] when a file changed since the preview; that file, and the ones
    /// after it, are not written. As [`Engine::write`] otherwise.
    pub fn write_previewed(&self, changes: &Changes, digest: &str) -> Result<(), EngineError> {
        if self.preview_digest(changes)? != digest {
            let path = changes.files.first().map_or("", |change| change.path.as_str());
            return Err(changed(path));
        }
        self.write_each(changes, true)
    }

    /// Compiles the project as it would be after `changes` and refuses them when that adds an
    /// error: one whose code and message are not among the errors in `before`, the project's
    /// diagnostics now. A new error that `expected` takes, given the path of its file, passes:
    /// one the change leaves for the author to fix, as `vc check` reports it.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] naming the first new error; as [`Engine::check`] when the project
    /// cannot be read.
    pub(crate) fn guard_expecting(
        &self,
        before: &Diagnostics,
        (changes, expected): (&Changes, Expected<'_>),
    ) -> Result<(), EngineError> {
        let after = self.compiled_with(&changes.files)?;
        let path = |new: &Diagnostic| after.files.get(new.primary.span.file).map(|file| file.path.to_string());
        let known = |new: &&Diagnostic| {
            before.iter().any(|old| same_error(old, new)) || expected(new, &path(new).unwrap_or_default())
        };
        match after.diagnostics.iter().filter(|d| d.is_error()).find(|new| !known(new)) {
            None => Ok(()),
            Some(new) => Err(refusal(new, &after.files)),
        }
    }
}

/// Writes `change` at `path`. A spec snapshot `openapi/<fileId>.yaml`, and with `every` any
/// file, is written only while the file there is still the one read, or still not there, and
/// it replaces that file rather than writing into it: a hard link there leaves the file it
/// shares as it was, and a file or link put there since the guard ran is refused.
fn written(
    writer: &dyn SourceWriter,
    path: &SourcePath,
    (change, every): (&FileChange, bool),
) -> Result<(), SourceError> {
    if !every && !is_snapshot(&change.path) {
        return writer.write(path, &change.after);
    }
    let was = change.before.as_deref().map(|before| vc_interfaces::content_hash(before.as_bytes()));
    writer.write_unchanged(path, &change.after, was)
}

/// Whether a new error, in the file at the path given, is one a change means to leave.
pub type Expected<'e> = &'e dyn Fn(&Diagnostic, &str) -> bool;

/// `files` with each change in place: a changed file replaced, a new one added, a moved one
/// taken from where it was.
///
/// # Errors
///
/// [`EngineError::Internal`] when a change's path is not a project path.
pub fn overlay(files: &mut Vec<SourceFile>, changes: &[FileChange]) -> Result<(), EngineError> {
    for change in changes {
        let path = SourcePath::new(&change.path).map_err(internal)?;
        let file = vc_interfaces::source_file(path, change.after.clone().into_bytes()).map_err(internal)?;
        files.retain(|old| old.path != file.path && Some(old.path.as_str()) != change.moved_from.as_deref());
        files.push(file);
    }
    Ok(())
}

/// The change to `schema` that declares each of `names` it does not declare yet, as `NAME=`
/// lines at its end in the file's own line endings, with those names; none when it declares
/// them all.
pub fn declaring<'n>(schema: &SourceFile, names: &[&'n str]) -> Option<(FileChange, Vec<&'n str>)> {
    let declared = schema_names(&schema.text).declared;
    let missing: Vec<&str> = names.iter().copied().filter(|name| !declared.iter().any(|known| known == name)).collect();
    if missing.is_empty() {
        return None;
    }
    let newline = if schema.text.contains("\r\n") { "\r\n" } else { "\n" };
    let lead = if schema.text.is_empty() || schema.text.ends_with('\n') { "" } else { newline };
    let lines: String = missing.iter().flat_map(|name| [*name, "=", newline]).collect();
    let after = format!("{}{lead}{lines}", schema.text);
    let path = schema.path.to_string();
    Some((FileChange { path, before: Some(schema.text.clone()), after, moved_from: None }, missing))
}

/// What `vc check --fix` knows of the project before its fixes, to tell an error the fixes add
/// from one they uncover (D934): a check runs only once the checks before it are clean enough,
/// so fixing the errors of the earlier ones lets the later ones report.
pub struct Uncovering {
    stages: Stages,
    /// Where each applied edit's new text lies in the fixed file, by path.
    regions: Vec<(String, Range<usize>)>,
}

impl Uncovering {
    /// The state before `edits` were applied to `files`, where the checks in `stages` ran.
    pub(crate) fn new(stages: Stages, edits: &[TextEdit], files: &SourceFiles) -> Self {
        let mut sorted: Vec<&TextEdit> = edits.iter().collect();
        sorted.sort_by_key(|edit| (edit.file, edit.range.start));
        let (mut regions, mut file, mut shift) = (Vec::with_capacity(sorted.len()), None, 0_isize);
        for edit in sorted {
            if file != Some(edit.file) {
                (file, shift) = (Some(edit.file), 0);
            }
            let start = edit.range.start.saturating_add_signed(shift);
            shift += edit.new_text.len().cast_signed() - edit.range.len().cast_signed();
            let path = files.get(edit.file).map(|source| source.path.to_string()).unwrap_or_default();
            regions.push((path, start..start + edit.new_text.len()));
        }
        Self { stages, regions }
    }

    /// Whether the new error `new`, in the file at `path`, is one the fixes leave for the author:
    /// its check did not run before them, and it is not at text they wrote.
    pub(crate) fn takes(&self, new: &Diagnostic, path: &str) -> bool {
        let hidden = new.stage.is_some_and(|stage| !self.stages.contains(&stage));
        let (start, end) = (new.primary.span.start.offset, new.primary.span.end.offset);
        let meets = |at: &Range<usize>| start < at.end.max(at.start + 1) && at.start < end.max(start + 1);
        hidden && !self.regions.iter().any(|(file, at)| file == path && meets(at))
    }
}

/// Whether `old` and `new` are the same error, wherever each is.
fn same_error(old: &Diagnostic, new: &Diagnostic) -> bool {
    old.is_error() && old.code == new.code && old.message == new.message
}

/// The refusal for a change that would add `error`.
fn refusal(error: &Diagnostic, files: &SourceFiles) -> EngineError {
    let span = error.primary.span;
    let path = files.get(span.file).map_or_else(String::new, |file| file.path.to_string());
    let reason = format!(
        "nothing was written: the change would add error[{}] at {path}:{}: {}",
        error.code, span.start.line, error.message
    );
    let help = error.help.first().cloned().or_else(|| Some("run `vc check` to see the project's problems".to_owned()));
    EngineError::Edit { reason, help }
}

/// An error that should not happen, as a bug to report.
pub fn internal(error: impl std::fmt::Display) -> EngineError {
    EngineError::Internal { reason: error.to_string() }
}

/// The error for a file that changed since a preview of a change to it.
/// The digest of `changes` themselves: each file's path, text before (or none) and text after,
/// so a write made from fresh changes goes ahead only when they are the ones a preview showed.
pub fn changes_digest(changes: &Changes) -> String {
    let mut text = String::new();
    for change in &changes.files {
        for part in [change.path.as_str(), change.before.as_deref().unwrap_or("\0new"), change.after.as_str()] {
            text.push_str(part);
            text.push('\0');
        }
    }
    hex(content_hash(text.as_bytes()).as_bytes())
}

/// Refuses a write as stale, with `reason`, unless its `expected` digest is `digest`.
pub fn stale_unless(expected: &str, digest: &str, reason: &str) -> Result<(), EngineError> {
    if expected == digest { Ok(()) } else { Err(EngineError::Stale { reason: reason.to_owned() }) }
}

fn changed(path: &str) -> EngineError {
    EngineError::Stale { reason: format!("{path}: changed since the preview; nothing was written") }
}

#[cfg(test)]
mod tests {
    use vc_diagnostics::{Code, Diagnostic, Stage, Stages, TextEdit};
    use vc_model::{ContentHash, Pos, SourceFile, SourceFileId, SourceFiles, SourcePath, SourceSpan};

    use super::{Changes, FileChange, Uncovering, declaring};

    fn change(before: Option<&str>, after: &str) -> FileChange {
        let (path, before, after) = ("services/a/b.test.yaml".to_owned(), before.map(str::to_owned), after.to_owned());
        FileChange { path, before, after, moved_from: None }
    }

    #[test]
    fn a_diff_shows_the_changed_lines_with_the_path() {
        let diff = change(Some("a: 1\nb: 2\n"), "a: 1\nb: 3\n").diff();
        assert!(diff.contains("--- a/services/a/b.test.yaml\n+++ b/services/a/b.test.yaml\n"), "{diff}");
        assert!(diff.contains("-b: 2\n+b: 3\n") && diff.contains(" a: 1\n"), "{diff}");
    }

    #[test]
    fn a_moved_file_diffs_from_where_it_was() {
        let moved =
            FileChange { moved_from: Some("services/a/old.test.yaml".to_owned()), ..change(Some("a: 1\n"), "a: 2\n") };
        assert!(
            moved.diff().contains("--- a/services/a/old.test.yaml\n+++ b/services/a/b.test.yaml\n"),
            "{}",
            moved.diff()
        );
    }

    #[test]
    fn a_new_file_diffs_from_nothing() {
        let diff = change(None, "a: 1\n").diff();
        assert!(diff.starts_with("--- /dev/null\n") && diff.contains("+a: 1\n"), "{diff}");
    }

    fn schema(text: &str) -> SourceFile {
        let path = SourcePath::new(".env.schema").unwrap();
        SourceFile { path, text: text.to_owned(), hash: ContentHash::new([0; 32]) }
    }

    #[test]
    fn declaring_appends_the_names_not_yet_declared_in_the_file_s_line_endings() {
        let (change, added) = declaring(&schema("A_TOKEN=\nB_KEY="), &["B_KEY", "C_KEY"]).unwrap();
        assert_eq!((change.after.as_str(), added), ("A_TOKEN=\nB_KEY=\nC_KEY=\n", vec!["C_KEY"]));
        let (change, _) = declaring(&schema("A_TOKEN=\r\nB_KEY="), &["C_KEY", "D_KEY"]).unwrap();
        assert_eq!(change.after, "A_TOKEN=\r\nB_KEY=\r\nC_KEY=\r\nD_KEY=\r\n");
        assert!(declaring(&schema("A_TOKEN=\r\n"), &["A_TOKEN"]).is_none());
    }

    fn error_at(stage: Option<Stage>, start: usize, end: usize) -> Diagnostic {
        let span = SourceSpan::new(SourceFileId::new(0), Pos::new(1, 1, start), Pos::new(1, 1, end));
        Diagnostic { stage, ..Diagnostic::new(Code::V3105, span, "x") }
    }

    #[test]
    fn a_new_error_from_a_stage_that_ran_before_is_refused() {
        let mut files = SourceFiles::new();
        let path = SourcePath::new("a.test.yaml").unwrap();
        files.push(SourceFile { path, text: String::new(), hash: ContentHash::new([0; 32]) }).unwrap();
        let edit = TextEdit { file: SourceFileId::new(0), range: 10..13, new_text: "{gte: 200}".to_owned() };
        let ran = Stages::from([Stage::Unit, Stage::Link]);
        let before = Uncovering::new(ran, &[edit], &files);
        let at = "a.test.yaml";
        assert!(before.takes(&error_at(Some(Stage::Lint), 40, 44), at), "a later check was waiting");
        assert!(!before.takes(&error_at(Some(Stage::Link), 40, 44), at), "its check ran before");
        assert!(!before.takes(&error_at(None, 40, 44), at), "an unrecorded stage stays strict");
        assert!(!before.takes(&error_at(Some(Stage::Lint), 15, 18), at), "it is inside the new text");
        assert!(before.takes(&error_at(Some(Stage::Lint), 20, 24), at), "the new text ends at 20");
        assert!(!before.takes(&error_at(Some(Stage::Lint), 5, 11), "a.test.yaml"), "it meets the edit's start");
        assert!(before.takes(&error_at(Some(Stage::Lint), 15, 18), "b.test.yaml"), "another file");
    }

    #[test]
    fn changes_are_empty_without_files() {
        assert!(Changes::default().is_empty());
        assert!(!Changes { files: vec![change(None, "")], titles: Vec::new() }.is_empty());
    }
}
