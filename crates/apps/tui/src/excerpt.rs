//! A check's source excerpt (D1566): the line before the one it is written on and that line,
//! numbered, with the span marked `^` under it, as a diagnostic shows its place.

use ratatui::text::{Line, Span};

use crate::theme::{self, clean};

/// Where a check is written: its file, and the span's first and last positions, from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanAt {
    /// The file's project path.
    pub path: String,
    /// The span's first line and column.
    pub start: (u32, u32),
    /// The line and column just after its last character.
    pub end: (u32, u32),
}

/// The excerpt of `text` around `at`: each line numbered, then the marks under the span's first
/// line. Nothing when `text` has no such line.
pub fn excerpt(text: &str, at: &SpanAt) -> Vec<Line<'static>> {
    let line = at.start.0;
    let Some(row) = line.checked_sub(1).and_then(|row| usize::try_from(row).ok()) else { return Vec::new() };
    let lines: Vec<&str> = text.lines().collect();
    let Some(shown) = lines.get(row) else { return Vec::new() };
    let width = line.to_string().len();
    let mut out: Vec<Line<'static>> = Vec::new();
    if let Some(before) = row.checked_sub(1).and_then(|before| lines.get(before)) {
        out.push(numbered(Some(line.saturating_sub(1)), width, before));
    }
    out.push(numbered(Some(line), width, shown));
    let (from, to) = marked(at, shown.chars().count());
    let marks = format!("{}{}", " ".repeat(from), "^".repeat(to.saturating_sub(from).max(1)));
    out.push(Line::from(vec![gutter(None, width), Span::styled(marks, theme::FAIL)]));
    out
}

/// The columns, from 0, the marks run between on the span's first line of `length` characters:
/// to its end column on one line, to the end of the line when it runs on.
fn marked(at: &SpanAt, length: usize) -> (usize, usize) {
    let column = |value: u32| usize::try_from(value.saturating_sub(1)).unwrap_or(usize::MAX);
    let from = column(at.start.1).min(length);
    let to = if at.end.0 == at.start.0 { column(at.end.1) } else { length };
    (from, to.min(length).max(from))
}

/// `  8 │ ` before a line of the file, or the blank gutter before the marks.
fn gutter(line: Option<u32>, width: usize) -> Span<'static> {
    let number = line.map(|line| line.to_string()).unwrap_or_default();
    Span::styled(format!("  {number:>width$} │ "), theme::DIM)
}

/// A line of the file, numbered.
fn numbered(line: Option<u32>, width: usize, text: &str) -> Line<'static> {
    Line::from(vec![gutter(line, width), Span::raw(clean(text))])
}

#[cfg(test)]
#[path = "excerpt_tests.rs"]
mod tests;
