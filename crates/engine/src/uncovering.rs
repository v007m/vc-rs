//! What `vc check --fix` knows of the project before its fixes.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Stage, Stages, TextEdit};
use vc_model::SourceFiles;

use crate::edit::Changes;
use crate::uncovering_items::{self as items, Item, Ranges};

/// A file's path, the range of new text in it and the index of the fix that wrote it.
type Region = (String, Range<usize>, usize);

/// What is known of the project before any fix, to tell an error the fixes add from one they
/// uncover (D934, D973): a check runs only once the checks before it are clean enough, so fixing
/// the errors of the earlier ones lets the later ones report.
#[derive(Clone)]
pub struct Known {
    stages: Stages,
    /// The files that did not load: a unit error other than an old spelling (V1019).
    unloaded: BTreeSet<String>,
    /// The items that held an error.
    broken: BTreeSet<Item>,
    /// The items of each file that holds an error.
    ranges: BTreeMap<String, Ranges>,
}

impl Known {
    /// What the check of `files`, where the checks in `stages` ran and found `before`, knows.
    pub(crate) fn new(stages: Stages, before: &Diagnostics, files: &SourceFiles) -> Self {
        let unit = |d: &&Diagnostic| d.is_error() && d.stage == Some(Stage::Unit) && d.code != Code::V1019;
        let path = |d: &Diagnostic| files.get(d.primary.span.file).map(|file| file.path.to_string());
        let unloaded = before.iter().filter(unit).filter_map(path).collect();
        let (broken, ranges) = items::broken(before, files);
        Self { stages, unloaded, broken, ranges }
    }
}

/// [`Known`] and where each applied edit's new text lies, to tell an error the fixes add from one
/// they leave for the author.
pub struct Uncovering {
    known: Known,
    /// Where each applied edit's new text lies in the fixed file, by path, and the index of the
    /// fix that owns the edit.
    regions: Vec<Region>,
    /// The items of each file the fixes change, as they are once fixed.
    changed: BTreeMap<String, Ranges>,
}

impl Uncovering {
    /// The state before `edits`, each with the index of its fix, were applied to `files`, giving
    /// `changes`.
    pub(crate) fn new(known: Known, edits: &[(usize, TextEdit)], (files, changes): (&SourceFiles, &Changes)) -> Self {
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
        let fixed = changes.files.iter().map(|c| (c.path.clone(), items::ranges(&c.path, &c.after))).collect();
        Self { known, regions, changed: fixed }
    }

    /// Whether the new error `new`, in the file at `path`, is one the fixes leave for the author:
    /// its item had an error already; or it is not at text they wrote and its check did not run
    /// before them, or it is a link error in a file beside one that did not load.
    pub(crate) fn takes(&self, new: &Diagnostic, path: &str) -> bool {
        let hidden = new.stage.is_some_and(|stage| !self.known.stages.contains(&stage));
        let apart = self.meeting(new, path).is_empty();
        self.in_broken_item(new, path) || (apart && (hidden || self.behind_unloaded(new, path)))
    }

    /// Whether `new` is a link error that a file which did not load kept from showing.
    fn behind_unloaded(&self, new: &Diagnostic, path: &str) -> bool {
        new.stage == Some(Stage::Link) && !self.known.unloaded.is_empty() && !self.known.unloaded.contains(path)
    }

    /// Whether `new` lies in an item of its file that held an error before the fixes.
    fn in_broken_item(&self, new: &Diagnostic, path: &str) -> bool {
        let Some(ranges) = self.changed.get(path).or_else(|| self.known.ranges.get(path)) else { return false };
        items::locate(ranges, new.primary.span.start.offset)
            .is_some_and(|(key, index)| self.known.broken.contains(&(path.to_owned(), key.to_owned(), index)))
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
    use vc_diagnostics::{Code, Diagnostic, Diagnostics, Stage, Stages, TextEdit};
    use vc_model::{ContentHash, Pos, SourceFile, SourceFileId, SourceFiles, SourcePath, SourceSpan};

    use super::{Known, Uncovering};
    use crate::edit::Changes;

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
        let known = Known::new(ran, &Diagnostics::new(), &files);
        let before = Uncovering::new(known, &[(0, edit)], (&files, &Changes::default()));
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
