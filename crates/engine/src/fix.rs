//! `vc check --fix`: the certain fixes of the selected diagnostics, as one guarded change.

use vc_diagnostics::{Code, Diagnostics, TextEdit};
use vc_model::{SourceFileId, SourceFiles};
use vc_parser::{Document, Syntax};

use crate::edit::Changes;
use crate::fix_json::for_syntax;
use crate::fix_settle::{Pick, settle};
use crate::uncovering::{Known, Uncovering};
use crate::{CheckReport, CheckRequest, Engine, EngineError};

/// What `vc check --fix` found and would change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FixReport {
    /// The check as it is now.
    pub report: CheckReport,
    /// The certain fixes, applied to the files they touch; empty when there are none.
    pub changes: Changes,
    /// Each certain fix left out, with why: it would break its file (its text would not parse, or
    /// a key would be written twice), a JSON file cannot take it, or it would add an error; the
    /// rest are still applied (D908, D953).
    pub not_applied: Vec<NotApplied>,
}

/// A certain fix `vc check --fix` did not apply.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NotApplied {
    /// The fix's title.
    pub title: String,
    /// Why it was left out.
    pub reason: String,
}

impl Engine {
    /// Checks the project as [`Engine::check`] does and gathers the certain fix of each selected
    /// diagnostic that has one, such as the close name for an `http.tls` file (V2011).
    /// A fix whose edits overlap an earlier one's is left for the next run, and nothing is
    /// written: the app shows the changes and writes them. A fix whose new text meets an error
    /// that a check before it could have reported, or that lies at text it writes, is left out
    /// and listed in [`FixReport::not_applied`]; the rest apply. An error the fixes only
    /// uncover, because a later check was waiting on the ones they fix, is left for the next
    /// pass (D934, D953).
    ///
    /// # Errors
    ///
    /// As [`Engine::check`].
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
        let known = Known::new(compiled.stages.clone(), &before, &compiled.files);
        let report = Self::selected(compiled, request)?;
        let (picks, mut not_applied) = certain_fixes(&report.diagnostics, &report.files, codes);
        let check = |changes: &Changes, uncovering: &Uncovering| {
            self.first_added(&before, (changes, &|new, path| uncovering.takes(new, path)))
        };
        let (changes, dropped) = settle(picks, (&report.files, known), &check)?;
        not_applied.extend(dropped);
        Ok(FixReport { report, changes, not_applied })
    }
}

/// The first certain fix of each diagnostic with a code in `codes` (any, when empty), skipping
/// one that overlaps a fix already taken. A fix that a JSON file cannot take ([`for_syntax`]), or
/// that would leave its file unparsable or with a key twice, is not applied (D908, D935): the
/// second item lists those.
fn certain_fixes(diagnostics: &Diagnostics, files: &SourceFiles, codes: &[Code]) -> (Vec<Pick>, Vec<NotApplied>) {
    let (mut picks, mut not_applied): (Vec<Pick>, Vec<NotApplied>) = (Vec::new(), Vec::new());
    let wanted = diagnostics.iter().filter(|d| codes.is_empty() || codes.contains(&d.code));
    for fix in wanted.filter_map(|d| d.fixes.iter().find(|fix| fix.certain)) {
        let left = |reason: &str| NotApplied { title: fix.title.clone(), reason: reason.to_owned() };
        let Some(edits) = for_syntax(fix, files) else {
            not_applied.push(left("a JSON file cannot take it"));
            continue;
        };
        let taken: Vec<TextEdit> = picks.iter().flat_map(|pick| pick.edits.iter().cloned()).collect();
        if edits.iter().any(|edit| taken.iter().any(|done| overlaps(done, edit))) {
            continue;
        }
        if !keeps_files_valid(files, &taken, &edits) {
            not_applied.push(left("it would break the file"));
            continue;
        }
        picks.push(Pick { title: fix.title.clone(), edits });
    }
    (picks, not_applied)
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
        let rename = Fix::certain("Write `vars`", vec![TextEdit::replace(span(8, 13), "vars")]);
        let unquote = Fix::certain("Write 3", vec![TextEdit::replace(span(25, 28), "3")]);
        let found: Diagnostics =
            [rename, unquote].into_iter().map(|fix| Diagnostic::new(Code::V1004, span(8, 13), "x").fix(fix)).collect();
        let (picks, skipped) = certain_fixes(&found, &files, &[]);
        assert_eq!(skipped.iter().map(|left| left.title.as_str()).collect::<Vec<_>>(), ["Write `vars`"]);
        assert_eq!(skipped[0].reason, "it would break the file");
        assert_eq!(picks.iter().map(|pick| pick.title.as_str()).collect::<Vec<_>>(), ["Write 3"]);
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
