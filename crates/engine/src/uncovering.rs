//! What `vc check --fix` knows of the project before its fixes.

use std::ops::Range;

use vc_diagnostics::{Diagnostic, Stages, TextEdit};
use vc_model::SourceFiles;

/// A file's path, the range of new text in it and the index of the fix that wrote it.
type Region = (String, Range<usize>, usize);

/// What `vc check --fix` knows of the project before its fixes, to tell an error the fixes add
/// from one they uncover (D934): a check runs only once the checks before it are clean enough,
/// so fixing the errors of the earlier ones lets the later ones report.
pub struct Uncovering {
    stages: Stages,
    /// Where each applied edit's new text lies in the fixed file, by path, and the index of the
    /// fix that owns the edit.
    regions: Vec<Region>,
}

impl Uncovering {
    /// The state before `edits`, each with the index of its fix, were applied to `files`, where
    /// the checks in `stages` ran.
    pub(crate) fn new(stages: Stages, edits: &[(usize, TextEdit)], files: &SourceFiles) -> Self {
        let mut sorted: Vec<&(usize, TextEdit)> = edits.iter().collect();
        sorted.sort_by_key(|(_, edit)| (edit.file, edit.range.start));
        let (mut regions, mut file, mut shift) = (Vec::with_capacity(sorted.len()), None, 0_isize);
        for (owner, edit) in sorted {
            if file != Some(edit.file) {
                (file, shift) = (Some(edit.file), 0);
            }
            let start = edit.range.start.saturating_add_signed(shift);
            shift += edit.new_text.len().cast_signed() - edit.range.len().cast_signed();
            let path = files.get(edit.file).map(|source| source.path.to_string()).unwrap_or_default();
            regions.push((path, start..start + edit.new_text.len(), *owner));
        }
        Self { stages, regions }
    }

    /// Whether the new error `new`, in the file at `path`, is one the fixes leave for the author:
    /// its check did not run before them, and it is not at text they wrote.
    pub(crate) fn takes(&self, new: &Diagnostic, path: &str) -> bool {
        let hidden = new.stage.is_some_and(|stage| !self.stages.contains(&stage));
        hidden && self.meeting(new, path).is_empty()
    }

    /// The fixes whose new text the error `new`, in the file at `path`, meets.
    pub(crate) fn meeting(&self, new: &Diagnostic, path: &str) -> Vec<usize> {
        let (start, end) = (new.primary.span.start.offset, new.primary.span.end.offset);
        let meets = |at: &Range<usize>| start < at.end.max(at.start + 1) && at.start < end.max(start + 1);
        self.owners(|file, at| file == path && meets(at))
    }

    /// The fixes that edit the file at `path`.
    pub(crate) fn in_file(&self, path: &str) -> Vec<usize> {
        self.owners(|file, _| file == path)
    }

    fn owners(&self, keep: impl Fn(&str, &Range<usize>) -> bool) -> Vec<usize> {
        let mut owners: Vec<usize> =
            self.regions.iter().filter(|(file, at, _)| keep(file, at)).map(|(_, _, owner)| *owner).collect();
        owners.sort_unstable();
        owners.dedup();
        owners
    }
}

#[cfg(test)]
mod tests {
    use vc_diagnostics::{Code, Diagnostic, Stage, Stages, TextEdit};
    use vc_model::{ContentHash, Pos, SourceFile, SourceFileId, SourceFiles, SourcePath, SourceSpan};

    use super::Uncovering;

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
        let before = Uncovering::new(ran, &[(0, edit)], &files);
        let at = "a.test.yaml";
        assert!(before.takes(&error_at(Some(Stage::Lint), 40, 44), at), "a later check was waiting");
        assert!(!before.takes(&error_at(Some(Stage::Link), 40, 44), at), "its check ran before");
        assert!(!before.takes(&error_at(None, 40, 44), at), "an unrecorded stage stays strict");
        assert!(!before.takes(&error_at(Some(Stage::Lint), 15, 18), at), "it is inside the new text");
        assert!(before.takes(&error_at(Some(Stage::Lint), 20, 24), at), "the new text ends at 20");
        assert!(!before.takes(&error_at(Some(Stage::Lint), 5, 11), "a.test.yaml"), "it meets the edit's start");
        assert!(before.takes(&error_at(Some(Stage::Lint), 15, 18), "b.test.yaml"), "another file");
    }
}
