//! Example columns: `${example.x}` in a test whose `examples` rows have no `x` (V2103), and a test
//! var that hides a column, which every row's column is a var below (V4019, D850). The rows are
//! written inline, or come from a dataset or `$file` the compile was given (D173); rows from any
//! other template are only known at run time, and an empty list has none yet, so neither is
//! checked (D1497).

use std::collections::{BTreeSet, HashSet};

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::{FileKind, Namespace, Reference, Segment, SourceSpan, TemplateValue};
use vc_parser::{Entry, Node, Value};

use crate::parts::Piece;

use super::data::Data;
use super::project;
use super::project::{Project, Source};
use super::uses;
use crate::suggest;

/// A test's inline rows: where they are written, and every key any row has.
struct Rows<'a> {
    span: SourceSpan,
    columns: BTreeSet<&'a str>,
}

/// Checks every `${example.…}` of every test whose rows are known.
pub fn check(project: &Project<'_>, data: &Data<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Test) {
        for test in project::list(source.root, "tests") {
            let Some(examples) = test.get("examples") else { continue };
            let Some(rows) = rows(examples, data.rows_at(source, examples).unwrap_or(examples)) else { continue };
            diagnostics.extend(unknown(source, test, &rows));
            diagnostics.extend(hidden(source, test, &rows));
        }
    }
    diagnostics
}

/// The columns of a test's `examples`.
pub enum Columns {
    /// Every key any row has.
    Known(Vec<String>),
    /// The rows are only known at run time, so any name may be a column.
    Open,
}

/// The columns the rows of `test` have; `None` when the test has no `examples`.
pub fn known(source: &Source<'_>, test: &Node, data: &Data<'_>) -> Option<Columns> {
    let examples = test.get("examples")?;
    let rows = rows(examples, data.rows_at(source, examples).unwrap_or(examples));
    Some(rows.map_or(Columns::Open, |rows| Columns::Known(rows.columns.into_iter().map(str::to_owned).collect())))
}

/// The rows, when `rows` is a list of maps with at least one; `examples` is where they are named.
/// An empty list, such as a file still waiting for its rows, names no column either way.
fn rows<'a>(examples: &Node, rows: &'a Node) -> Option<Rows<'a>> {
    let Value::Seq(rows) = &rows.value else { return None };
    if rows.is_empty() || !rows.iter().all(|row| matches!(row.value, Value::Map(_))) {
        return None;
    }
    let columns = rows.iter().flat_map(|row| row.entries().iter().map(|entry| entry.key.as_str())).collect();
    Some(Rows { span: examples.span, columns })
}

/// V2103 for each column `test` reads that no row has; the rows themselves are not read.
fn unknown(source: &Source<'_>, test: &Node, rows: &Rows<'_>) -> Vec<Diagnostic> {
    let holes = [rows.span];
    let mut found = Vec::new();
    for piece in source.pieces(test.span, &holes) {
        uses::piece_refs(piece, &mut found);
    }
    let mut seen = HashSet::new();
    let examples = found.into_iter().filter(|reference| reference.ns == Namespace::Example);
    examples
        .filter(|reference| seen.insert(reference.span))
        .filter_map(|reference| column(source, reference, rows))
        .collect()
}

fn column(source: &Source<'_>, reference: &Reference, rows: &Rows<'_>) -> Option<Diagnostic> {
    let Some(Segment::Key(name)) = reference.path.segments.first() else { return None };
    if rows.columns.contains(name.as_str()) {
        return None;
    }
    let message = format!("`${{example.{name}}}` names no column of this test's examples");
    let diagnostic = Diagnostic::new(Code::V2103, reference.span, message)
        .label(format!("no row has `{name}`"))
        .secondary(rows.span, "the rows");
    let known: Vec<&str> = rows.columns.iter().copied().collect();
    let diagnostic = diagnostic.help(format!("the columns are {}", suggest::quoted(&known)));
    Some(uses::did_you_mean(diagnostic, (source, reference, name), &known))
}

/// V4019 for each test var named like a column: the var wins, so every row would run with it.
fn hidden(source: &Source<'_>, test: &Node, rows: &Rows<'_>) -> Vec<Diagnostic> {
    let Some(vars) = test.entry("vars") else { return Vec::new() };
    let entries = vars.value.entries();
    let found = entries.iter().filter(|entry| rows.columns.contains(entry.key.as_str()));
    found.map(|entry| hides(source, (vars, entry), rows)).collect()
}

fn hides(source: &Source<'_>, (vars, entry): (&Entry, &Entry), rows: &Rows<'_>) -> Diagnostic {
    let name = entry.key.as_str();
    let message = format!("the test var `{name}` hides the example column `{name}`");
    let diagnostic = Diagnostic::new(Code::V4019, entry.key_span, message).label("hides the column");
    let diagnostic = diagnostic.secondary(rows.span, "the rows");
    let diagnostic = diagnostic.help("a test var wins over a column; delete the var, or rename one of them");
    if !repeats(source, entry) {
        return diagnostic;
    }
    let only = vars.value.entries().len() == 1;
    let lines = project::whole_lines(source.text, if only { vars } else { entry });
    let Some(range) = lines else { return diagnostic };
    let edit = TextEdit { file: source.file, range, new_text: String::new() };
    diagnostic.fix(Fix::suggested(format!("Drop the var `{name}`"), vec![edit]))
}

/// Whether the var is `name: ${example.name}` and nothing more.
fn repeats(source: &Source<'_>, entry: &Entry) -> bool {
    let Some(Piece::Value(TemplateValue::String(template))) = source.piece(&entry.value) else { return false };
    let Some(reference) = template.single_ref().filter(|reference| reference.pipes.is_empty()) else { return false };
    let [Segment::Key(column)] = reference.path.segments.as_slice() else { return false };
    reference.ns == Namespace::Example && *column == entry.key
}

#[cfg(test)]
#[path = "columns_tests.rs"]
mod tests;
