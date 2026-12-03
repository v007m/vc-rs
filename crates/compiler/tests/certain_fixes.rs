//! D952: a certain fix writes the same word, so applying it alone never lands an error at its own
//! edit. Every golden case is compiled; each certain fix is applied alone, the project compiles
//! again, and the fixed diagnostic is gone with no new error at the edit.

use std::error::Error;
use std::path::Path;

use vc_compiler::Compiled;
use vc_diagnostics::{Diagnostic, Fix};
use vc_model::SourceFile;
use vc_parser::{Document, Syntax};

#[path = "common/compile.rs"]
mod compile;
#[path = "common/tree.rs"]
mod tree;

use compile::compile;
use tree::read_tree;

type Outcome = Result<(), Box<dyn Error>>;

fn read_case(dir: &Path) -> Result<Vec<SourceFile>, Box<dyn Error>> {
    let project = dir.join("project");
    let mut read = Vec::new();
    read_tree(&project, &project, &mut read)?;
    Ok(read)
}

/// `read` with `fix` applied alone, or why it cannot be.
fn applied(read: &[SourceFile], fix: &Fix, files: &vc_model::SourceFiles) -> Result<Vec<SourceFile>, Box<dyn Error>> {
    let mut changed = read.to_vec();
    let mut ids: Vec<_> = fix.edits.iter().map(|edit| edit.file).collect();
    ids.sort();
    ids.dedup();
    for id in ids {
        let path = files.get(id).ok_or("a fix edits an unknown file")?.path.clone();
        let file = changed.iter_mut().find(|file| file.path == path).ok_or("a fix edits a file not read")?;
        let edits: Vec<_> = fix.edits.iter().filter(|edit| edit.file == id).cloned().collect();
        let document = Document::parse(id, Syntax::of(&file.path), file.text.as_str())?;
        document.apply(&edits)?.text().clone_into(&mut file.text);
    }
    Ok(changed)
}

fn same(a: &Diagnostic, b: &Diagnostic) -> bool {
    (a.code, &a.message) == (b.code, &b.message)
}

/// The errors of `after` that sit on the new text of `fix` and were not in `before`.
fn new_errors_at_edit<'a>(fix: &Fix, before: &[Diagnostic], after: &'a [Diagnostic]) -> Vec<&'a Diagnostic> {
    let at = |diagnostic: &Diagnostic| {
        let span = diagnostic.primary.span;
        fix.edits.iter().any(|edit| {
            let end = edit.range.start + edit.new_text.len();
            span.file == edit.file
                && span.byte_range().start < end.max(edit.range.start + 1)
                && edit.range.start < span.byte_range().end.max(span.byte_range().start + 1)
        })
    };
    let errors = after.iter().filter(|diagnostic| diagnostic.is_error());
    errors.filter(|diagnostic| at(diagnostic) && !before.iter().any(|old| same(old, diagnostic))).collect()
}

/// What is wrong with applying `fix` of `diagnostic` alone to the case `read`, one line each.
fn problems_with(read: &[SourceFile], (diagnostic, fix): (&Diagnostic, &Fix), before: &Compiled) -> Vec<String> {
    let changed = match applied(read, fix, &before.files) {
        Ok(changed) => changed,
        Err(error) => return vec![format!("'{}' does not apply: {error}", fix.title)],
    };
    let after: Vec<Diagnostic> = compile(changed).diagnostics.iter().cloned().collect();
    let old: Vec<Diagnostic> = before.diagnostics.iter().cloned().collect();
    let mut problems: Vec<String> = new_errors_at_edit(fix, &old, &after)
        .into_iter()
        .map(|error| format!("'{}' lands {} {}", fix.title, error.code, error.message))
        .collect();
    let count = |all: &[Diagnostic]| all.iter().filter(|other| same(other, diagnostic)).count();
    if count(&after) >= count(&old) {
        problems.push(format!("'{}' leaves {} {}", fix.title, diagnostic.code, diagnostic.message));
    }
    problems
}

#[test]
fn no_certain_fix_adds_an_error_at_its_edit() -> Outcome {
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases");
    let (mut swept, mut problems) = (0, Vec::new());
    for entry in std::fs::read_dir(cases)? {
        let dir = entry?.path();
        let read = read_case(&dir)?;
        let compiled = compile(read.clone());
        let name = dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        for diagnostic in compiled.diagnostics.iter() {
            for fix in diagnostic.fixes.iter().filter(|fix| fix.certain) {
                swept += 1;
                let found = problems_with(&read, (diagnostic, fix), &compiled);
                problems.extend(found.into_iter().map(|problem| format!("{name}: {problem}")));
            }
        }
    }
    assert!(swept > 0, "no golden case has a certain fix");
    assert!(problems.is_empty(), "{swept} certain fixes swept:\n{}", problems.join("\n"));
    Ok(())
}
