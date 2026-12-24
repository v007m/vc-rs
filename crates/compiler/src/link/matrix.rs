//! A test's `matrix` (D1314) and its summary's `baseline` (D1310). A matrix var takes a non-empty
//! list of distinct literal scalars (V2223; a template is V2302), at most [`MATRIX_VARS`] vars
//! and [`MATRIX_CELLS`] cells (V2223), and is not also a test var (V2223); one named like an
//! example column hides it (V4019). A `baseline.cell` names matrix vars and values (V2223); a
//! `baseline.test` exists (V2003), is not this test, has the same `examples`, and no matrix or
//! the same one (V2223).

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::{FileKind, MATRIX_CELLS, MATRIX_VARS};
use vc_parser::{Entry, Node, Value};

use super::columns::{self, Columns};
use super::data::Data;
use super::project::{self, Project, Source};
use super::summary;

pub fn check(project: &Project<'_>, data: &Data<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Test) {
        for test in project::list(source.root, "tests") {
            if let Some(matrix) = test.entry("matrix") {
                diagnostics.extend(summary::templated(&matrix.value));
                diagnostics.extend(self::matrix(source, test, matrix));
                diagnostics.extend(hidden(test, columns::known(source, test, data)));
            }
            let baseline = test.get("summary").and_then(|summary| summary.get("baseline"));
            diagnostics.extend(baseline.map(|node| self::baseline(project, (source, test), node)).unwrap_or_default());
        }
    }
    diagnostics
}

/// The problems of `matrix`, written on `test`.
fn matrix(source: &Source<'_>, test: &Node, matrix: &Entry) -> Vec<Diagnostic> {
    let vars = matrix.value.entries();
    let mut found: Vec<Diagnostic> = vars.iter().flat_map(|var| values(source, var)).collect();
    let cells = vars.iter().try_fold(1_usize, |cells, var| cells.checked_mul(count(&var.value)));
    if vars.len() > MATRIX_VARS || cells.is_none_or(|cells| cells > MATRIX_CELLS) {
        let message = format!("a matrix takes at most {MATRIX_VARS} vars and {MATRIX_CELLS} cells");
        let diagnostic = Diagnostic::new(Code::V2223, matrix.key_span, message).label("too large");
        found.push(diagnostic.help("drop vars or values; compare the rest in another test"));
    }
    let own = test.get("vars").map(Node::entries).unwrap_or_default();
    let clashes = vars.iter().filter(|var| own.iter().any(|written| written.key == var.key));
    found.extend(clashes.map(|var| clash(var, "a test var: a cell's value takes its place")));
    found
}

/// How many values a matrix var lists.
const fn count(node: &Node) -> usize {
    if let Value::Seq(items) = &node.value { items.len() } else { 1 }
}

/// The problems of one matrix var's values.
fn values(source: &Source<'_>, var: &Entry) -> Vec<Diagnostic> {
    let Value::Seq(items) = &var.value.value else { return Vec::new() };
    if items.is_empty() {
        return vec![clash(var, "an empty list, which makes no cell")];
    }
    let mut found = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let Some(scalar) = item.as_scalar() else {
            found.push(not_scalar(item));
            continue;
        };
        if items[..at].iter().any(|earlier| earlier.as_scalar().is_some_and(|earlier| earlier.text == scalar.text)) {
            found.push(duplicate(source, item));
        }
    }
    found
}

fn clash(var: &Entry, what: &str) -> Diagnostic {
    let message = format!("the matrix var `{}` is {what}", var.key);
    let diagnostic = Diagnostic::new(Code::V2223, var.key_span, message).label("does not fit the matrix");
    diagnostic.help("give each matrix var a list of distinct values, and leave it out of `vars`")
}

fn not_scalar(item: &Node) -> Diagnostic {
    let message = "a matrix value is text, a number or a flag, not a list or a map";
    Diagnostic::new(Code::V2223, item.span, message).label("not a scalar").help("write one value per cell")
}

fn duplicate(source: &Source<'_>, item: &Node) -> Diagnostic {
    let message = "this value is already in the list, so two cells would be the same";
    let diagnostic = Diagnostic::new(Code::V2223, item.span, message).label("a duplicate");
    let edit = TextEdit { file: source.file, range: deleted(source.text, item), new_text: String::new() };
    diagnostic.fix(Fix::suggested("Delete the duplicate", vec![edit]))
}

/// The bytes that delete `item`: with the `, ` before it in a flow list, or its whole `- item`
/// line, newline included, in a block list.
fn deleted(text: &str, item: &Node) -> std::ops::Range<usize> {
    let range = item.span.byte_range();
    let before = text.get(..range.start).unwrap_or_default();
    if let Some(start) = before.trim_end().strip_suffix(',').map(str::len) {
        return start..range.end;
    }
    block_line(text, before, range.end).unwrap_or(range)
}

/// The line of a block list item ending at `end`, when only `- ` comes before it on its line.
fn block_line(text: &str, before: &str, end: usize) -> Option<std::ops::Range<usize>> {
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    let dash = before.get(start..)?.trim_start().strip_prefix('-')?;
    if !dash.trim().is_empty() {
        return None;
    }
    let after = text.get(end..)?;
    Some(start..after.find('\n').map_or(text.len(), |at| end + at + 1))
}

/// V4019 at each matrix var named like an example column: the cell's value wins in every row.
fn hidden(test: &Node, columns: Option<Columns>) -> Vec<Diagnostic> {
    let Some(Columns::Known(known)) = columns else { return Vec::new() };
    let vars = test.get("matrix").map(Node::entries).unwrap_or_default();
    let hides = vars.iter().filter(|var| known.contains(&var.key));
    let message = |var: &Entry| format!("the matrix var `{}` hides the example column `{}`", var.key, var.key);
    let diagnostic = |var: &Entry| Diagnostic::new(Code::V4019, var.key_span, message(var)).label("hides the column");
    hides.map(|var| diagnostic(var).help("a cell's value wins over a column; rename one of them")).collect()
}

/// The problems of `node`, the summary's `baseline`, on `test`.
fn baseline(project: &Project<'_>, (source, test): (&Source<'_>, &Node), node: &Node) -> Vec<Diagnostic> {
    if let Some(cell) = node.entry("cell") {
        return cell_baseline(test, cell);
    }
    let Some(written) = node.entry("test") else { return Vec::new() };
    let Some(other) = written.value.as_str().map(|id| source.resolve(id)) else { return Vec::new() };
    let Some(item) = project.tests.get(&other) else {
        let message = format!("unknown test `{other}`");
        return vec![Diagnostic::new(Code::V2003, written.value.span, message).label("no test has this ID")];
    };
    let own = project::text(test, "id").map(|id| source.full(id));
    let problem = if own.as_deref() == Some(other.as_str()) {
        Some("is this test: a test is no baseline of itself")
    } else {
        unpaired(test, item.node)
    };
    problem.map(|what| not_paired(written, what)).into_iter().collect()
}

/// Why `other` cannot be paired with `test` by row: other `examples`, or another matrix.
fn unpaired(test: &Node, other: &Node) -> Option<&'static str> {
    let json = |node: &Node, key| node.get(key).map(crate::to_json);
    if json(test, "examples") != json(other, "examples") {
        return Some("has other `examples`, so its rows cannot be paired");
    }
    let matrix = json(other, "matrix");
    (matrix.is_some() && matrix != json(test, "matrix")).then_some("has another matrix")
}

fn not_paired(written: &Entry, what: &str) -> Diagnostic {
    let message = format!("the baseline test {what}");
    let diagnostic = Diagnostic::new(Code::V2223, written.value.span, message).label("not a baseline");
    diagnostic.help("name a test with the same `examples`, and no matrix or the same one")
}

/// V2223 at each var or value of `cell` the test's matrix does not have.
fn cell_baseline(test: &Node, cell: &Entry) -> Vec<Diagnostic> {
    let Some(matrix) = test.get("matrix") else {
        let message = "`baseline.cell` names a matrix cell, and the test has no `matrix`";
        let diagnostic = Diagnostic::new(Code::V2223, cell.key_span, message).label("no matrix");
        return vec![diagnostic.help("add a `matrix`, or compare with another test: `baseline: {test: <id>}`")];
    };
    let outside = |var: &&Entry| {
        let values = matrix.get(&var.key).map(crate::to_json);
        !values.is_some_and(|values| values.as_array().is_some_and(|list| list.contains(&crate::to_json(&var.value))))
    };
    let message = |var: &Entry| format!("the matrix has no cell with `{}` set to this value", var.key);
    let diagnostic = |var: &Entry| Diagnostic::new(Code::V2223, var.value.span, message(var)).label("not a cell");
    let found = cell.value.entries().iter().filter(outside);
    found.map(|var| diagnostic(var).help("name a matrix var and one of its values")).collect()
}

#[cfg(test)]
#[path = "matrix_tests.rs"]
mod tests;
