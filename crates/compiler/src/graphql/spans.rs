//! Where bytes of a document are: in its file, or in the YAML of an inline one.

use std::ops::Range;

use vc_model::{SourceFileId, SourceFiles, SourceSpan};
use vc_parser::{Node, ScalarStyle, Value};

use crate::link::Source;
use crate::stage::position;

/// Where bytes `at` of the document file `id`, of `text`, are; an offset past the text, or inside
/// a character, is moved back to the nearest character boundary.
pub fn file_span(id: SourceFileId, text: &str, at: &Range<usize>) -> SourceSpan {
    SourceSpan::new(id, position(text, at.start), position(text, at.end))
}

/// Where bytes `at` of an inline document are in the YAML, when they can be placed exactly: for a
/// one-line scalar written without escapes and for a literal block, not for a folded one.
pub(super) fn exact_span(
    files: &SourceFiles,
    (source, query): (&Source<'_>, &Node),
    at: &Range<usize>,
) -> Option<SourceSpan> {
    let Value::Scalar(scalar) = &query.value else { return None };
    let offset = |at: usize| match scalar.style {
        ScalarStyle::Literal => block_offset((source.text, query), &scalar.text, at),
        ScalarStyle::Folded => None,
        _ => line_offset((source.text, query), &scalar.text, at),
    };
    let (from, to) = (offset(at.start)?, offset(at.end)?);
    let end = source.text.get(..query.span.end.offset).map_or(query.span.end.offset, |before| before.trim_end().len());
    let place = |offset: usize| files.position(query.span.file, offset.min(end));
    Some(SourceSpan::new(query.span.file, place(from)?, place(to.max(from))?))
}

/// The YAML offset of document offset `at` in a one-line plain or quoted scalar with no escapes.
fn line_offset((yaml, query): (&str, &Node), text: &str, at: usize) -> Option<usize> {
    let written = yaml.get(query.span.start.offset..query.span.end.offset)?;
    let start = query.span.start.offset + written.len().checked_sub(text.len())? / 2;
    let exact = written.len() <= text.len() + 2 && yaml.get(start..start + text.len()) == Some(text);
    exact.then_some(start + at)
}

/// The YAML offset of document offset `at` in a literal block, whose span starts at its first
/// line's text: the same line of the block, past the same indent.
fn block_offset((yaml, query): (&str, &Node), text: &str, at: usize) -> Option<usize> {
    let first = yaml.get(..query.span.start.offset)?.rfind('\n').map_or(0, |newline| newline + 1);
    let indent = query.span.start.offset - first;
    let before = text.get(..at).filter(|_| !text.starts_with('\n'))?;
    let line = before.matches('\n').count();
    let column = before.len() - before.rfind('\n').map_or(0, |newline| newline + 1);
    let start = if line == 0 { 0 } else { yaml.get(first..)?.match_indices('\n').nth(line - 1)?.0 + 1 };
    Some(first + start + indent + column)
}
