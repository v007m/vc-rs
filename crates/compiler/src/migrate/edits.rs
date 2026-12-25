//! The text edits of a V1019 fix.

use vc_diagnostics::TextEdit;
use vc_model::SourceSpan;
use vc_parser::{Entry, Node};

use super::block;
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

/// Writes `pairs` in place of `entry`: on its own line each when there are several. A value of a
/// block entry is written in block style.
pub fn rewrite(text: &str, entry: &Entry, pairs: &[(String, String)]) -> Option<Vec<TextEdit>> {
    rewrite_in(text, (entry, block::is_block(entry)), pairs)
}

/// As [`rewrite`], with the style given: `block` writes block style whatever `entry` is.
pub fn rewrite_in(text: &str, (entry, block): (&Entry, bool), pairs: &[(String, String)]) -> Option<Vec<TextEdit>> {
    if keeps_entry(entry, pairs) {
        return split(text, (entry, block), pairs);
    }
    if let Some(renames) = renamed_keys(text, entry, pairs) {
        return Some(renames);
    }
    let indent = indent(entry);
    if let [(key, value)] = pairs {
        let span = SourceSpan::new(entry.key_span.file, entry.key_span.start, entry.value.span.end);
        let written = block.then(|| block::pair(key, value, indent.len())).flatten();
        let new_text = written.map_or_else(
            || format!("{key}: {value}"),
            |lines| {
                let lines = lines.trim_end();
                lines.strip_prefix(&indent).unwrap_or(lines).to_owned()
            },
        );
        return Some(vec![TextEdit::replace(span, new_text)]);
    }
    let range = whole_lines(text, entry)?;
    let lines = pairs.iter().fold(String::new(), |mut lines, (key, value)| {
        let written = block.then(|| block::pair(key, value, indent.len())).flatten();
        lines.push_str(&written.unwrap_or_else(|| format!("{indent}{key}: {value}\n")));
        lines
    });
    Some(vec![TextEdit { file: entry.key_span.file, range, new_text: lines }])
}

/// A block entry that `pairs` write again as one map with the same values in the same order,
/// only under other keys (`defaults: {concurrency, perHost}` as `limits: {concurrency,
/// connectionsPerHost}`), as key renames: the block's lines, comments and blank lines stay.
fn renamed_keys(text: &str, entry: &Entry, pairs: &[(String, String)]) -> Option<Vec<TextEdit>> {
    let [(new_key, value)] = pairs else { return None };
    let (node, problems) = vc_parser::parse(entry.key_span.file, vc_parser::Syntax::Yaml, value);
    let node = node.filter(|_| !problems.has_errors() && block::is_block(entry))?;
    let (old, new) = (entry.value.entries(), node.entries());
    let same = old.len() == new.len() && old.iter().zip(new).all(|(old, new)| same_value(&old.value, &new.value));
    if !same || old.is_empty() {
        return None;
    }
    let renamed = old.iter().zip(new).filter(|(old, new)| old.key != new.key);
    let mut edits: Vec<TextEdit> = renamed.flat_map(|(old, new)| key(text, old, &new.key)).collect();
    if entry.key != *new_key {
        edits.extend(key(text, entry, new_key));
    }
    Some(edits)
}

/// Whether two values are written alike, wherever they are: the same scalars, keys and items.
fn same_value(old: &Node, new: &Node) -> bool {
    match (&old.value, &new.value) {
        (vc_parser::Value::Scalar(old), vc_parser::Value::Scalar(new)) => old.text == new.text && old.kind == new.kind,
        (vc_parser::Value::Seq(old), vc_parser::Value::Seq(new)) => {
            old.len() == new.len() && old.iter().zip(new).all(|(old, new)| same_value(old, new))
        }
        (vc_parser::Value::Map(old), vc_parser::Value::Map(new)) => {
            old.len() == new.len()
                && old.iter().zip(new).all(|(old, new)| old.key == new.key && same_value(&old.value, &new.value))
        }
        _ => false,
    }
}

/// Whether `pairs` write `entry` again under its own key, first, with what else it holds: the
/// entry then stays in the text, and only what moves out of it changes.
pub fn keeps_entry(entry: &Entry, pairs: &[(String, String)]) -> bool {
    pairs.len() > 1 && pairs.first().is_some_and(|(key, _)| *key == entry.key) && entry.value.as_scalar().is_none()
}

/// The pairs a fix says it writes: without the entry that stays, when `pairs` keep it.
pub fn written<'p>(entry: &Entry, pairs: &'p [(String, String)]) -> &'p [(String, String)] {
    if keeps_entry(entry, pairs) { pairs.get(1..).unwrap_or_default() } else { pairs }
}

/// Deletes the lines of the entries of `entry` that the first pair no longer holds, and writes
/// the other pairs after it, so the lines and comments that stay are not touched.
fn split(text: &str, (entry, block): (&Entry, bool), pairs: &[(String, String)]) -> Option<Vec<TextEdit>> {
    let (kept, moved) = pairs.split_first()?;
    let (node, problems) = vc_parser::parse(entry.key_span.file, vc_parser::Syntax::Yaml, &kept.1);
    let node = node.filter(|_| !problems.has_errors())?;
    let gone: Vec<&Entry> = entry.value.entries().iter().filter(|child| node.get(&child.key).is_none()).collect();
    let mut edits = Vec::new();
    for child in &gone {
        edits.extend(remove_in(text, child, entry.value.entries())?);
    }
    whole_lines(text, entry)?;
    let indent = indent(entry);
    let at = line_end(text, entry.value.span.end.offset);
    let lines = moved.iter().fold(String::new(), |mut lines, (key, value)| {
        let written = block.then(|| block::pair(key, value, indent.len())).flatten();
        lines.push_str(&written.unwrap_or_else(|| format!("{indent}{key}: {value}\n")));
        lines
    });
    let new_text = format!("{}{lines}", newline_before(text, at));
    edits.push(TextEdit { file: entry.key_span.file, range: at..at, new_text });
    Some(edits)
}

/// Deletes the lines of `entry`.
pub fn remove(text: &str, entry: &Entry) -> Option<Vec<TextEdit>> {
    let range = whole_lines(text, entry)?;
    Some(vec![TextEdit { file: entry.key_span.file, range, new_text: String::new() }])
}

/// What a moved entry writes: its value after the key on one line, or a block of lines of its own.
enum Moving<'t> {
    Inline(&'t str),
    Block(&'t str),
}

/// What `entry` writes for its value: a scalar or flow collection on the key's line, or the whole
/// lines of a block map or list under it. `None` for a value over several lines in flow style.
fn moving<'t>(text: &'t str, entry: &Entry) -> Option<Moving<'t>> {
    if entry.value.span.start.line == entry.key_span.start.line {
        return text.get(entry.value.span.byte_range()).filter(|written| !written.contains('\n')).map(Moving::Inline);
    }
    let from = line_end(text, entry.key_span.start.offset);
    let to = line_end(text, entry.value.span.end.offset);
    text.get(from..to).map(Moving::Block)
}

/// `block` with `by` more spaces before each line.
fn shifted(block: &str, by: usize) -> String {
    let pad = " ".repeat(by);
    block
        .split_inclusive('\n')
        .map(|line| if line.trim().is_empty() { line.to_owned() } else { format!("{pad}{line}") })
        .collect()
}

/// Deletes `entry` and writes it at `path` below `siblings`' map: a new block after its last entry
/// when the path's first map is not written, else inside the written map. The second item is
/// whether the fix is certain: it is, unless the block map it goes into has entries at different
/// indents, which no line could follow safely.
pub fn moved(
    text: &str,
    (entry, siblings): (&Entry, &[Entry]),
    (target, path): (&Target<'_>, &[&str]),
) -> Option<(Vec<TextEdit>, bool)> {
    let written = moving(text, entry)?;
    let delete = remove(text, entry)?;
    let (mut place, certain) = match target {
        Target::Absent => (append_block(text, siblings.last()?, (entry, path, &written)), true),
        Target::Map(map) => into_map(text, map, (entry, path, &written))?,
        Target::Partial | Target::Blocked => return None,
    };
    if delete.iter().any(|gone| gone.range.end == place.range.start) {
        let trimmed = place.new_text.trim_start_matches('\n').to_owned();
        place.new_text = trimmed;
    }
    Some((delete.into_iter().chain([place]).collect(), certain))
}

/// A new block `path` holding `written`, after the lines of `last`.
fn append_block(text: &str, last: &Entry, (entry, path, written): (&Entry, &[&str], &Moving<'_>)) -> TextEdit {
    let at = line_end(text, last.value.span.end.offset);
    let indent = indent(entry);
    let depth = path.len();
    let lines = path.iter().enumerate().map(|(level, name)| {
        let pad = format!("{indent}{}", "  ".repeat(level));
        match (level + 1 == depth, written) {
            (true, Moving::Inline(value)) => format!("{pad}{name}: {value}\n"),
            (true, Moving::Block(block)) => format!("{pad}{name}:\n{}", shifted(block, 2 * (depth - 1))),
            (false, _) => format!("{pad}{name}:\n"),
        }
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
fn into_map(
    text: &str,
    map: &Node,
    (entry, path, written): (&Entry, &[&str], &Moving<'_>),
) -> Option<(TextEdit, bool)> {
    let name = path.last()?;
    let file = entry.key_span.file;
    let end = map.span.end.offset;
    let inner = map.entries();
    if text.get(map.span.byte_range())?.starts_with('{') {
        let Moving::Inline(written) = written else { return None };
        let at = end.checked_sub(1).filter(|at| text.get(*at..end) == Some("}"))?;
        let comma = if inner.is_empty() { "" } else { ", " };
        return Some((TextEdit { file, range: at..at, new_text: format!("{comma}{name}: {written}") }, true));
    }
    let first = inner.first()?;
    let same_indent = inner.iter().all(|other| other.key_span.start.column == first.key_span.start.column);
    let at = line_end(text, end);
    let line = match written {
        Moving::Inline(value) => format!("{}{name}: {value}\n", indent(first)),
        Moving::Block(block) => {
            let by = indent(first).len().checked_sub(indent(entry).len())?;
            format!("{}{name}:\n{}", indent(first), shifted(block, by))
        }
    };
    Some((TextEdit { file, range: at..at, new_text: format!("{}{line}", newline_before(text, at)) }, same_indent))
}

/// The spaces before `entry`'s key.
fn indent(entry: &Entry) -> String {
    " ".repeat(entry.key_span.start.column.saturating_sub(1) as usize)
}

/// The offset after the newline that ends the line `offset` is on; the end of the text if none.
fn line_end(text: &str, offset: usize) -> usize {
    text.get(offset..).and_then(|rest| rest.find('\n')).map_or(text.len(), |at| offset + at + 1)
}

/// Deletes `entry` from the map `siblings`: its lines when it has them to itself, else, in a flow
/// map, the text from its neighbour's value (or up to its next neighbour's key) to its own end.
pub fn remove_in(text: &str, entry: &Entry, siblings: &[Entry]) -> Option<Vec<TextEdit>> {
    if let Some(lines) = remove(text, entry) {
        return Some(lines);
    }
    let at = siblings.iter().position(|other| other.key_span == entry.key_span)?;
    let range = match (at.checked_sub(1).and_then(|before| siblings.get(before)), siblings.get(at + 1)) {
        (Some(before), _) => before.value.span.end.offset..entry.value.span.end.offset,
        (None, Some(after)) => entry.key_span.start.offset..after.key_span.start.offset,
        (None, None) => return None,
    };
    let between = text.get(range.clone())?;
    (!between.contains('\n') && between.contains(','))
        .then(|| vec![TextEdit { file: entry.key_span.file, range, new_text: String::new() }])
}
