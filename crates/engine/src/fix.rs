//! `vc check --fix`: the certain fixes of the selected diagnostics, as one guarded change.

use vc_diagnostics::{Code, Diagnostics, Fix, TextEdit};
use vc_model::{SourceFileId, SourceFiles};
use vc_parser::{Document, Syntax};

use crate::edit::{Changes, FileChange, internal};
use crate::{CheckReport, CheckRequest, Engine, EngineError};

/// What `vc check --fix` found and would change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FixReport {
    /// The check as it is now.
    pub report: CheckReport,
    /// The certain fixes, applied to the files they touch; empty when there are none.
    pub changes: Changes,
}

impl Engine {
    /// Checks the project as [`Engine::check`] does and gathers the certain fix of each selected
    /// diagnostic that has one, such as the close name for an `http.tls` file (V2011).
    /// A fix whose edits overlap an earlier one's is left for the next run, and nothing is
    /// written: the app shows the changes and writes them.
    ///
    /// # Errors
    ///
    /// As [`Engine::check`]; [`EngineError::Edit`] when the fixes together would add an error.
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
        let before = compiled.diagnostics.clone();
        let report = Self::selected(compiled, request)?;
        let changes = certain_fixes(&report.diagnostics, &report.files, codes)?;
        if !changes.is_empty() {
            self.guard(&before, &changes)?;
        }
        Ok(FixReport { report, changes })
    }
}

/// The first certain fix of each diagnostic with a code in `codes` (any, when empty), skipping
/// one that overlaps a fix already taken, or that a JSON file cannot take ([`for_syntax`]).
fn certain_fixes(diagnostics: &Diagnostics, files: &SourceFiles, codes: &[Code]) -> Result<Changes, EngineError> {
    let mut taken: Vec<TextEdit> = Vec::new();
    let mut titles = Vec::new();
    let wanted = diagnostics.iter().filter(|d| codes.is_empty() || codes.contains(&d.code));
    for fix in wanted.filter_map(|d| d.fixes.iter().find(|fix| fix.certain)) {
        let Some(edits) = for_syntax(fix, files) else { continue };
        if edits.iter().any(|edit| taken.iter().any(|done| overlaps(done, edit))) {
            continue;
        }
        taken.extend(edits);
        titles.push(fix.title.clone());
    }
    let mut ids: Vec<SourceFileId> = taken.iter().map(|edit| edit.file).collect();
    ids.sort();
    ids.dedup();
    let changed = ids.into_iter().map(|id| changed_file(files, id, &taken));
    Ok(Changes { files: changed.collect::<Result<_, _>>()?, titles })
}

/// The edits of `fix` as the files they touch take them: as they are for YAML, and for a JSON
/// file only when every edit replaces one span of text with other text (a key or value renamed;
/// text that is not a JSON value is written as a string) and the file still parses as JSON. A
/// line delete, an insertion or anything else could corrupt JSON, so such a fix is left to be
/// done by hand; it stays in the diagnostic as help.
fn for_syntax(fix: &Fix, files: &SourceFiles) -> Option<Vec<TextEdit>> {
    let mut edits = Vec::with_capacity(fix.edits.len());
    for edit in &fix.edits {
        let file = files.get(edit.file)?;
        if Syntax::of(&file.path) == Syntax::Json {
            edits.push(json_edit(file.text.as_str(), edit)?);
        } else {
            edits.push(edit.clone());
        }
    }
    let mut ids: Vec<SourceFileId> = edits.iter().map(|edit| edit.file).collect();
    ids.dedup();
    let parses = |id: SourceFileId| {
        let file = files.get(id).filter(|file| Syntax::of(&file.path) == Syntax::Json);
        let mine: Vec<TextEdit> = edits.iter().filter(|edit| edit.file == id).cloned().collect();
        file.is_none_or(|file| {
            Document::parse(id, Syntax::Json, file.text.as_str()).and_then(|doc| doc.apply(&mine)).is_ok()
        })
    };
    ids.into_iter().all(parses).then_some(edits)
}

/// `edit` for a JSON file: a replacement of some text by other text, the new text written as a
/// JSON string unless it already is a JSON value; `None` for any other edit.
fn json_edit(text: &str, edit: &TextEdit) -> Option<TextEdit> {
    let replaced = text.get(edit.range.clone()).filter(|replaced| !replaced.is_empty())?;
    if edit.new_text.is_empty() || replaced == edit.new_text {
        return None;
    }
    let value = serde_json::from_str::<serde_json::Value>(&edit.new_text).is_ok();
    let new_text = if value { edit.new_text.clone() } else { serde_json::to_string(&edit.new_text).ok()? };
    Some(TextEdit { new_text, ..edit.clone() })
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
    use vc_diagnostics::TextEdit;
    use vc_model::SourceFileId;

    use super::overlaps;

    fn edit(file: u32, start: usize, end: usize) -> TextEdit {
        TextEdit { file: SourceFileId::new(file), range: start..end, new_text: String::new() }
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
