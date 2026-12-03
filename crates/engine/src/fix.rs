//! `vc check --fix`: the certain fixes of the selected diagnostics, as one guarded change.

use vc_diagnostics::{Code, Diagnostics, TextEdit};
use vc_model::{SourceFileId, SourceFiles};
use vc_parser::{Document, Syntax};

use crate::edit::{Changes, FileChange, Uncovering, internal};
use crate::fix_json::for_syntax;
use crate::{CheckReport, CheckRequest, Engine, EngineError};

/// What `vc check --fix` found and would change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FixReport {
    /// The check as it is now.
    pub report: CheckReport,
    /// The certain fixes, applied to the files they touch; empty when there are none.
    pub changes: Changes,
    /// The title of each certain fix left out because it would break its file (its text would
    /// not parse, or a key would be written twice); the rest are still applied (D908).
    pub not_applied: Vec<String>,
}

impl Engine {
    /// Checks the project as [`Engine::check`] does and gathers the certain fix of each selected
    /// diagnostic that has one, such as the close name for an `http.tls` file (V2011).
    /// A fix whose edits overlap an earlier one's is left for the next run, and nothing is
    /// written: the app shows the changes and writes them.
    ///
    /// # Errors
    ///
    /// As [`Engine::check`]; [`EngineError::Edit`] when the fixes together would add an error: one
    /// that a check before them could have reported, or one at a place they edit. An error the
    /// fixes only uncover, because a later check was waiting on the ones they fix, is left for
    /// the next pass (D934).
    pub fn fix(&self, request: &CheckRequest) -> Result<FixReport, EngineError> {
        self.fix_codes(request, &[])
    }

    /// As [`Engine::fix`], with only the fixes of diagnostics whose code is in `codes`; every
    /// code when it is empty, as the Problems panel's "Fix all" and its per-code fix ask (D680).
    ///
    /// # Errors
    ///
    /// As [`Engine::fix`].
    pub fn fix_codes(&self, request: &CheckRequest, codes: &[Code]) -> Result<FixReport, EngineError> {
        let compiled = self.with_check_findings(self.compiled()?, &request.paths);
        let (before, stages) = (compiled.diagnostics.clone(), compiled.stages.clone());
        let report = Self::selected(compiled, request)?;
        let (changes, not_applied, taken) = certain_fixes(&report.diagnostics, &report.files, codes)?;
        if !changes.is_empty() {
            let uncovering = Uncovering::new(stages, &taken, &report.files);
            self.guard_expecting(&before, (&changes, &|new, path| uncovering.takes(new, path)))?;
        }
        Ok(FixReport { report, changes, not_applied })
    }
}

/// The changes of the certain fixes, the titles of those not applied and the edits taken.
type Picked = (Changes, Vec<String>, Vec<TextEdit>);

/// The first certain fix of each diagnostic with a code in `codes` (any, when empty), skipping
/// one that overlaps a fix already taken. A fix that a JSON file cannot take ([`for_syntax`]), or
/// that would leave its file unparsable or with a key twice, is not applied; its title is the
/// second item (D908, D935). The third is the edits taken.
fn certain_fixes(diagnostics: &Diagnostics, files: &SourceFiles, codes: &[Code]) -> Result<Picked, EngineError> {
    let mut taken: Vec<TextEdit> = Vec::new();
    let (mut titles, mut not_applied) = (Vec::new(), Vec::new());
    let wanted = diagnostics.iter().filter(|d| codes.is_empty() || codes.contains(&d.code));
    for fix in wanted.filter_map(|d| d.fixes.iter().find(|fix| fix.certain)) {
        let Some(edits) = for_syntax(fix, files) else {
            not_applied.push(fix.title.clone());
            continue;
        };
        if edits.iter().any(|edit| taken.iter().any(|done| overlaps(done, edit))) {
            continue;
        }
        if !keeps_files_valid(files, &taken, &edits) {
            not_applied.push(fix.title.clone());
            continue;
        }
        taken.extend(edits);
        titles.push(fix.title.clone());
    }
    let mut ids: Vec<SourceFileId> = taken.iter().map(|edit| edit.file).collect();
    ids.sort();
    ids.dedup();
    let changed = ids.into_iter().map(|id| changed_file(files, id, &taken));
    let files = changed.collect::<Result<_, _>>()?;
    Ok((Changes { files, titles }, not_applied, taken))
}

/// Whether every file `edits` touch still parses, with no key twice, once `taken` and `edits` are
/// applied.
fn keeps_files_valid(files: &SourceFiles, taken: &[TextEdit], edits: &[TextEdit]) -> bool {
    let mut ids: Vec<SourceFileId> = edits.iter().map(|edit| edit.file).collect();
    ids.sort();
    ids.dedup();
    ids.into_iter().all(|id| {
        let Some(file) = files.get(id) else { return false };
        let mine: Vec<TextEdit> = taken.iter().chain(edits).filter(|edit| edit.file == id).cloned().collect();
        Document::parse(id, Syntax::of(&file.path), file.text.as_str()).and_then(|doc| doc.apply(&mine)).is_ok()
    })
}

/// The file `id` with the edits in `taken` that touch it.
fn changed_file(files: &SourceFiles, id: SourceFileId, taken: &[TextEdit]) -> Result<FileChange, EngineError> {
    let file = files.get(id).ok_or_else(|| internal(format!("a fix edits file #{} that was not read", id.index())))?;
    let edits: Vec<TextEdit> = taken.iter().filter(|edit| edit.file == id).cloned().collect();
    let document = Document::parse(id, Syntax::of(&file.path), file.text.as_str()).map_err(internal)?;
    let after = document.apply(&edits).map_err(internal)?;
    Ok(FileChange {
        path: file.path.to_string(),
        before: Some(file.text.clone()),
        after: after.text().to_owned(),
        moved_from: None,
    })
}

/// Whether two edits touch the same bytes of one file; two insertions at one place overlap.
fn overlaps(a: &TextEdit, b: &TextEdit) -> bool {
    let end = |edit: &TextEdit| edit.range.end.max(edit.range.start + 1);
    a.file == b.file && a.range.start < end(b) && b.range.start < end(a)
}

#[cfg(test)]
mod tests {
    use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
    use vc_model::{ContentHash, Pos, SourceFile, SourceFileId, SourceFiles, SourcePath, SourceSpan};

    use super::{certain_fixes, overlaps};

    fn edit(file: u32, start: usize, end: usize) -> TextEdit {
        TextEdit { file: SourceFileId::new(file), range: start..end, new_text: String::new() }
    }

    #[test]
    fn a_fix_that_duplicates_a_key_is_skipped_and_reported_and_the_rest_apply() {
        let text = "vars: 1\nvars2: 2\nrepeat: '3'\n";
        let mut files = SourceFiles::new();
        let path = SourcePath::new("a.test.yaml").unwrap();
        let id = files.push(SourceFile { path, text: text.to_owned(), hash: ContentHash::new([0; 32]) }).unwrap();
        let span = |start: usize, end: usize| SourceSpan::new(id, Pos::new(1, 1, start), Pos::new(1, 1, end));
        let rename = Fix::certain("Replace with vars", vec![TextEdit::replace(span(8, 13), "vars")]);
        let unquote = Fix::certain("Write 3", vec![TextEdit::replace(span(25, 28), "3")]);
        let found: Diagnostics =
            [rename, unquote].into_iter().map(|fix| Diagnostic::new(Code::V1004, span(8, 13), "x").fix(fix)).collect();
        let (changes, skipped, _) = certain_fixes(&found, &files, &[]).unwrap();
        assert_eq!(skipped, ["Replace with vars"]);
        assert_eq!(changes.titles, ["Write 3"]);
        assert_eq!(changes.files[0].after, "vars: 1\nvars2: 2\nrepeat: 3\n");
    }

    #[test]
    fn edits_overlap_only_on_shared_bytes_of_one_file() {
        assert!(overlaps(&edit(0, 2, 5), &edit(0, 4, 8)));
        assert!(overlaps(&edit(0, 3, 3), &edit(0, 3, 3)));
        assert!(overlaps(&edit(0, 3, 3), &edit(0, 2, 4)));
        assert!(!overlaps(&edit(0, 2, 5), &edit(0, 5, 8)));
        assert!(!overlaps(&edit(0, 2, 5), &edit(1, 2, 5)));
        assert!(!overlaps(&edit(0, 5, 5), &edit(0, 2, 5)));
    }
}
