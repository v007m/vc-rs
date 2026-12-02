//! The text edits of a V1019 fix.

use std::fmt::Write;

use vc_diagnostics::TextEdit;
use vc_model::SourceSpan;
use vc_parser::{Entry, Node};

use crate::link::whole_lines;

/// Where a moved key lands.
pub enum Target<'n> {
    /// The first map of the path is not written: it is added.
    Absent,
    /// The whole parent path is written; this is its innermost map.
    Map(&'n Node),
    /// Part of the path is written: nothing to edit safely.
    Partial,
    /// Something that is not a map is in the way: the key is left as it is.
    Blocked,
}

/// Replaces the key of `entry` with `new`, in the quotes it was written in (a JSON key always has them).
pub fn key(text: &str, entry: &Entry, new: &str) -> Vec<TextEdit> {
    let written = text.get(entry.key_span.byte_range()).and_then(|written| written.chars().next());
    let new = written
        .filter(|mark| matches!(mark, '"' | '\''))
        .map_or_else(|| new.to_owned(), |mark| format!("{mark}{new}{mark}"));
    vec![TextEdit::replace(entry.key_span, new)]
}

/// Replaces the word `value` holds with `to`, in the quotes it was written in.
pub fn word(text: &str, value: &Node, to: &str) -> Vec<TextEdit> {
    let quote = text.get(value.span.byte_range()).and_then(|written| written.chars().next());
    let new = quote
        .filter(|mark| matches!(mark, '"' | '\''))
        .map_or_else(|| to.to_owned(), |mark| format!("{mark}{to}{mark}"));
    vec![TextEdit::replace(value.span, new)]
}

/// Writes `pairs` in place of `entry`: on its own line each when there are several.
pub fn rewrite(text: &str, entry: &Entry, pairs: &[(String, String)]) -> Option<Vec<TextEdit>> {
    if let [(key, value)] = pairs {
        let span = SourceSpan::new(entry.key_span.file, entry.key_span.start, entry.value.span.end);
        return Some(vec![TextEdit::replace(span, format!("{key}: {value}"))]);
    }
    let range = whole_lines(text, entry)?;
    let indent = indent(entry);
    let lines = pairs.iter().fold(String::new(), |mut lines, (key, value)| {
        let _ = writeln!(lines, "{indent}{key}: {value}");
        lines
    });
    Some(vec![TextEdit { file: entry.key_span.file, range, new_text: lines }])
}

/// Deletes the lines of `entry`.
pub fn remove(text: &str, entry: &Entry) -> Option<Vec<TextEdit>> {
    let range = whole_lines(text, entry)?;
    Some(vec![TextEdit { file: entry.key_span.file, range, new_text: String::new() }])
}

/// Deletes `entry` and writes it at `path` below `siblings`' map: a new block after its last entry
/// when the path's first map is not written, else inside the written map. The second item is
/// whether the fix is certain: it is, unless the entry goes into a block map someone wrote.
pub fn moved(
    text: &str,
    (entry, siblings): (&Entry, &[Entry]),
    (target, path): (&Target<'_>, &[&str]),
) -> Option<(Vec<TextEdit>, bool)> {
    let written = text.get(entry.value.span.byte_range()).filter(|written| !written.contains('\n'))?;
    let delete = remove(text, entry)?;
    let (mut place, certain) = match target {
        Target::Absent => (append_block(text, siblings.last()?, (entry, path, written)), true),
        Target::Map(map) => into_map(text, map, (entry, path, written))?,
        Target::Partial | Target::Blocked => return None,
    };
    if delete.iter().any(|gone| gone.range.end == place.range.start) {
        let trimmed = place.new_text.trim_start_matches('\n').to_owned();
        place.new_text = trimmed;
    }
    Some((delete.into_iter().chain([place]).collect(), certain))
}

/// A new block `path` holding `written`, after the lines of `last`.
fn append_block(text: &str, last: &Entry, (entry, path, written): (&Entry, &[&str], &str)) -> TextEdit {
    let at = line_end(text, last.value.span.end.offset);
    let indent = indent(entry);
    let depth = path.len();
    let lines = path.iter().enumerate().map(|(level, name)| {
        let value = if level + 1 == depth { format!(" {written}") } else { String::new() };
        format!("{indent}{}{name}:{value}\n", "  ".repeat(level))
    });
    let new_text = format!("{}{}", newline_before(text, at), lines.collect::<String>());
    TextEdit { file: entry.key_span.file, range: at..at, new_text }
}

/// A newline to put before text inserted at `at`, when the line before has none (the last line of a file).
fn newline_before(text: &str, at: usize) -> &'static str {
    if at > 0 && at >= text.len() && !text.ends_with('\n') { "\n" } else { "" }
}

/// The entry `path`'s last key inside the written `map`: before its `}` when it is a flow map,
/// else on a line after its last entry (suggested).
fn into_map(text: &str, map: &Node, (entry, path, written): (&Entry, &[&str], &str)) -> Option<(TextEdit, bool)> {
    let name = path.last()?;
    let file = entry.key_span.file;
    let end = map.span.end.offset;
    let inner = map.entries();
    if text.get(map.span.byte_range())?.starts_with('{') {
        let at = end.checked_sub(1).filter(|at| text.get(*at..end) == Some("}"))?;
        let comma = if inner.is_empty() { "" } else { ", " };
        return Some((TextEdit { file, range: at..at, new_text: format!("{comma}{name}: {written}") }, true));
    }
    let first = inner.first()?;
    let at = line_end(text, end);
    let new_text = format!("{}{}{name}: {written}\n", newline_before(text, at), indent(first));
    Some((TextEdit { file, range: at..at, new_text }, false))
}

/// The spaces before `entry`'s key.
fn indent(entry: &Entry) -> String {
    " ".repeat(entry.key_span.start.column.saturating_sub(1) as usize)
}

/// The offset after the newline that ends the line `offset` is on; the end of the text if none.
fn line_end(text: &str, offset: usize) -> usize {
    text.get(offset..).and_then(|rest| rest.find('\n')).map_or(text.len(), |at| offset + at + 1)
}
