//! `vc check --fix`'s guard, fix by fix (D953): the fixes are checked together, and the ones whose
//! new text meets an error the check did not have before are left out, until the rest pass.

use vc_diagnostics::TextEdit;
use vc_model::{SourceFileId, SourceFiles};
use vc_parser::{Document, Syntax};

use crate::EngineError;
use crate::edit::{Added, Changes, FileChange, internal};
use crate::fix::NotApplied;
use crate::uncovering::{Known, Uncovering};

/// One certain fix: its title and its edits.
pub struct Pick {
    pub title: String,
    pub edits: Vec<TextEdit>,
}

/// Runs the guard on changes, with what is known of the project before them.
pub type Check<'c> = &'c dyn Fn(&Changes, &Uncovering) -> Result<Added, EngineError>;

/// What one guard run needs besides the fixes.
struct Round<'r> {
    files: &'r SourceFiles,
    known: Known,
    check: Check<'r>,
}

/// A fix with its index among the fixes picked.
type Indexed<'p> = (usize, &'p Pick);

impl Round<'_> {
    /// The changes of `picks`, what is known before them, and the first new error they add.
    fn probe(&self, picks: &[Indexed<'_>]) -> Result<(Changes, Uncovering, Added), EngineError> {
        let changes = changes_of(self.files, picks)?;
        let owned: Vec<(usize, TextEdit)> =
            picks.iter().flat_map(|(at, pick)| pick.edits.iter().map(move |edit| (*at, edit.clone()))).collect();
        let uncovering = Uncovering::new(self.known.clone(), &owned, (self.files, &changes));
        let added = (self.check)(&changes, &uncovering)?;
        Ok((changes, uncovering, added))
    }

    /// The fixes that add an error when they are the only ones applied.
    fn failing_alone(&self, picks: &[Indexed<'_>]) -> Result<Vec<usize>, EngineError> {
        let mut failing = Vec::new();
        for one in picks {
            if self.probe(std::slice::from_ref(one))?.2.is_some() {
                failing.push(one.0);
            }
        }
        Ok(failing)
    }
}

/// The changes of `picks` that pass `check`, and each fix left out with its reason. While the
/// check finds a new error, the fixes whose new text it meets are left out; when none does, the
/// fixes that add an error alone; when there are none, the fixes of its file, else all (D973).
/// Each round leaves out at least one fix, so the loop ends within the number of fixes.
pub fn settle(
    mut picks: Vec<Pick>,
    (files, known): (&SourceFiles, Known),
    check: Check<'_>,
) -> Result<(Changes, Vec<NotApplied>), EngineError> {
    let (round, mut dropped) = (Round { files, known, check }, Vec::new());
    while !picks.is_empty() {
        let all: Vec<Indexed<'_>> = picks.iter().enumerate().collect();
        let (changes, uncovering, added) = round.probe(&all)?;
        let Some((error, path)) = added else {
            return Ok((changes, dropped));
        };
        let mut blamed = uncovering.meeting(&error, &path);
        if blamed.is_empty() {
            blamed = round.failing_alone(&all)?;
        }
        if blamed.is_empty() {
            blamed = uncovering.in_file(&path);
        }
        if blamed.is_empty() {
            blamed = (0..picks.len()).collect();
        }
        let line = error.primary.span.start.line;
        let reason = format!("it would add error[{}] at {path}:{line}: {}", error.code, error.message);
        let (out, kept): (Vec<_>, Vec<_>) = picks.into_iter().enumerate().partition(|(at, _)| blamed.contains(at));
        dropped.extend(out.into_iter().map(|(_, pick)| NotApplied { title: pick.title, reason: reason.clone() }));
        picks = kept.into_iter().map(|(_, pick)| pick).collect();
    }
    Ok((changes_of(files, &[])?, dropped))
}

/// The changes the edits of `picks` make: each file they touch, with its titles.
fn changes_of(files: &SourceFiles, picks: &[Indexed<'_>]) -> Result<Changes, EngineError> {
    let taken: Vec<&TextEdit> = picks.iter().flat_map(|(_, pick)| &pick.edits).collect();
    let mut ids: Vec<SourceFileId> = taken.iter().map(|edit| edit.file).collect();
    ids.sort();
    ids.dedup();
    let files = ids.into_iter().map(|id| changed_file(files, id, &taken)).collect::<Result<_, _>>()?;
    Ok(Changes { files, titles: picks.iter().map(|(_, pick)| pick.title.clone()).collect() })
}

/// The file `id` with the edits in `taken` that touch it.
fn changed_file(files: &SourceFiles, id: SourceFileId, taken: &[&TextEdit]) -> Result<FileChange, EngineError> {
    let file = files.get(id).ok_or_else(|| internal(format!("a fix edits file #{} that was not read", id.index())))?;
    let edits: Vec<TextEdit> = taken.iter().filter(|edit| edit.file == id).copied().cloned().collect();
    let document = Document::parse(id, Syntax::of(&file.path), file.text.as_str()).map_err(internal)?;
    let after = document.apply(&edits).map_err(internal)?;
    Ok(FileChange {
        path: file.path.to_string(),
        before: Some(file.text.clone()),
        after: after.text().to_owned(),
        moved_from: None,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use vc_diagnostics::{Code, Diagnostic, Diagnostics, Stages, TextEdit};
    use vc_model::{ContentHash, Pos, SourceFile, SourceFileId, SourceFiles, SourcePath, SourceSpan};

    use super::{Pick, settle};
    use crate::edit::Added;
    use crate::uncovering::Known;

    const TEXT: &str = "tags: smoke\nrepeat: '3'\n";

    fn project(files: &[(&str, &str)]) -> SourceFiles {
        let mut set = SourceFiles::new();
        for (path, text) in files {
            let path = SourcePath::new(path).unwrap();
            set.push(SourceFile { path, text: (*text).to_owned(), hash: ContentHash::new([0; 32]) }).unwrap();
        }
        set
    }

    fn pick(title: &str, file: u32, (start, end): (usize, usize), new: &str) -> Pick {
        let edit = TextEdit { file: SourceFileId::new(file), range: start..end, new_text: new.to_owned() };
        Pick { title: title.to_owned(), edits: vec![edit] }
    }

    fn error_at(file: u32, start: usize) -> Diagnostic {
        let span = SourceSpan::new(SourceFileId::new(file), Pos::new(1, 1, start), Pos::new(1, 1, start + 1));
        Diagnostic::new(Code::V2302, span, "expected list of text, found text")
    }

    #[test]
    fn a_fix_whose_edit_meets_a_new_error_is_dropped_and_the_rest_apply() {
        let files = project(&[("a.test.yaml", TEXT)]);
        let picks = vec![pick("Write [smoke]", 0, (6, 11), "[smoke]"), pick("Write 3", 0, (20, 23), "3")];
        let calls = Cell::new(0);
        let check = |_: &_, _: &_| -> Result<Added, _> {
            calls.set(calls.get() + 1);
            Ok((calls.get() == 1).then(|| (error_at(0, 7), "a.test.yaml".to_owned())))
        };
        let (changes, dropped) =
            settle(picks, (&files, Known::new(Stages::new(), &Diagnostics::new(), &files)), &check).unwrap();
        assert_eq!(changes.titles, ["Write 3"]);
        assert_eq!(changes.files[0].after, "tags: smoke\nrepeat: 3\n");
        assert!(dropped[0].reason.contains("V2302"), "{:?}", dropped[0]);
        assert_eq!((dropped[0].title.as_str(), calls.get()), ("Write [smoke]", 2));
    }

    #[test]
    fn an_error_no_fix_touches_drops_the_fixes_of_its_file() {
        let files = project(&[("a.test.yaml", TEXT), ("b.test.yaml", TEXT)]);
        let picks = vec![pick("A", 0, (6, 11), "[smoke]"), pick("B", 1, (20, 23), "3")];
        let check = |changes: &crate::edit::Changes, _: &_| -> Result<Added, _> {
            let a_changed = changes.files.iter().any(|file| file.path == "a.test.yaml");
            Ok(a_changed.then(|| (error_at(0, 0), "a.test.yaml".to_owned())))
        };
        let (changes, dropped) =
            settle(picks, (&files, Known::new(Stages::new(), &Diagnostics::new(), &files)), &check).unwrap();
        assert_eq!(changes.titles, ["B"]);
        assert_eq!(dropped.len(), 1);
    }

    #[test]
    fn an_error_in_a_file_no_fix_touches_drops_only_the_fixes_that_add_it_alone() {
        let files = project(&[("a.test.yaml", TEXT), ("b.api.yaml", "")]);
        let picks = vec![pick("A", 0, (6, 11), "[smoke]"), pick("B", 0, (20, 23), "3")];
        let check = |changes: &crate::edit::Changes, _: &_| -> Result<Added, _> {
            let a_changed = changes.titles.iter().any(|title| title == "A");
            Ok(a_changed.then(|| (error_at(1, 0), "b.api.yaml".to_owned())))
        };
        let (changes, dropped) =
            settle(picks, (&files, Known::new(Stages::new(), &Diagnostics::new(), &files)), &check).unwrap();
        assert_eq!(changes.titles, ["B"]);
        assert_eq!(dropped.iter().map(|left| left.title.as_str()).collect::<Vec<_>>(), ["A"]);
    }

    #[test]
    fn the_loop_ends_within_the_number_of_fixes() {
        let files = project(&[("a.test.yaml", TEXT)]);
        let picks = vec![pick("A", 0, (6, 11), "[smoke]"), pick("B", 0, (20, 23), "3")];
        let calls = Cell::new(0);
        let check = |_: &_, _: &_| -> Result<Added, _> {
            calls.set(calls.get() + 1);
            Ok(Some((error_at(0, 100), "other.test.yaml".to_owned())))
        };
        let (changes, dropped) =
            settle(picks, (&files, Known::new(Stages::new(), &Diagnostics::new(), &files)), &check).unwrap();
        assert!(changes.is_empty());
        assert_eq!(dropped.len(), 2);
        assert!(calls.get() <= 3, "one check, then one for each fix alone: {}", calls.get());
    }
}
