//! The JSON Lines reader for datasets (D1469): one JSON object per non-blank line, each read by
//! the strict JSON reader (D148) with the file's positions, into a list of maps.

use vc_diagnostics::Diagnostics;
use vc_model::{Pos, SourceFileId, SourceSpan};

use crate::{Node, Value, json, problems};

const BOM: char = '\u{feff}';

/// One line: where it starts and its text without the line break.
struct Line<'t> {
    start: Pos,
    end: usize,
    text: &'t str,
}

/// Reads `text` as JSON Lines: a list with one map per non-blank line. A line that is not JSON
/// is V1001 at it and one that is not an object V1002; either leaves the root out, and every
/// line is still read so each bad one is reported.
pub fn read(file: SourceFileId, text: &str) -> (Option<Node>, Diagnostics) {
    let mut diagnostics = Diagnostics::new();
    let mut rows = Some(Vec::new());
    for line in lines(text).filter(|line| !line.text.trim().is_empty()) {
        let (node, found) = json::read_at(file, text.get(..line.end).unwrap_or_default(), line.start);
        diagnostics.extend(found);
        match node {
            Some(row) if matches!(row.value, Value::Map(_)) => {
                if let Some(rows) = &mut rows {
                    rows.push(row);
                }
            }
            Some(other) => {
                diagnostics.push(problems::jsonl_row(other.span, line.start.line));
                rows = None;
            }
            None => rows = None,
        }
    }
    let span = SourceSpan::new(file, Pos::START, end(text));
    (rows.map(|rows| Node { value: Value::Seq(rows), span }), diagnostics)
}

/// Each line of `text`, after a byte order mark, without its `\n` or `\r\n`.
fn lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    let first = if text.starts_with(BOM) { BOM.len_utf8() } else { 0 };
    let mut offset = first;
    let mut number: u32 = 0;
    std::iter::from_fn(move || {
        let rest = text.get(offset..).filter(|rest| !rest.is_empty())?;
        let length = rest.find('\n').unwrap_or(rest.len());
        let body = rest.get(..length).unwrap_or_default();
        let body = body.strip_suffix('\r').unwrap_or(body);
        number = number.saturating_add(1);
        let line = Line { start: Pos::new(number, 1, offset), end: offset.saturating_add(body.len()), text: body };
        offset = offset.saturating_add(length).saturating_add(1);
        Some(line)
    })
}

/// The position after the last character of `text`.
fn end(text: &str) -> Pos {
    let line = u32::try_from(text.matches('\n').count()).unwrap_or(u32::MAX).saturating_add(1);
    let last = text.rfind('\n').map_or(0, |at| at.saturating_add(1));
    let column = u32::try_from(text.get(last..).unwrap_or_default().chars().count()).unwrap_or(u32::MAX);
    Pos::new(line, column.saturating_add(1), text.len())
}
