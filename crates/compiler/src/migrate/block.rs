//! A moved or rewritten value in the style its author wrote: flow text gives block text when the
//! old entry was a block map or list. Comments inside the old block are not kept, since the
//! value is written again from its tree; a rewrite that only renames keys is written as key
//! renames instead, which keeps them (`edits::rewrite_in`, D1635).

use vc_model::SourceFileId;
use vc_parser::{Entry, Node, ScalarKind, Syntax, Value, write_text};

/// Whether `entry` holds a map or list over lines of its own, below its key.
pub(super) const fn is_block(entry: &Entry) -> bool {
    matches!(entry.value.value, Value::Map(_) | Value::Seq(_))
        && entry.value.span.start.line > entry.key_span.start.line
}

/// `key: flow` as block lines at `indent` spaces, each ending in a newline; `None` when `flow`
/// does not read as YAML.
pub(super) fn pair(key: &str, flow: &str, indent: usize) -> Option<String> {
    let (node, problems) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, flow);
    let node = node.filter(|_| !problems.has_errors())?;
    let mut out = String::new();
    labelled(&mut out, (&format!("{}:", write_text(key, false)), &node), indent);
    Some(out)
}

/// `label` and the value: on its line when it is a scalar or empty, else the block below.
fn labelled(out: &mut String, (label, node): (&str, &Node), indent: usize) {
    let pad = " ".repeat(indent);
    if let Some(text) = inline(node) {
        return line(out, &[&pad, label, " ", &text]);
    }
    line(out, &[&pad, label]);
    body(out, node, indent + 2);
}

fn body(out: &mut String, node: &Node, indent: usize) {
    match &node.value {
        Value::Map(entries) => {
            for entry in entries {
                labelled(out, (&format!("{}:", write_text(&entry.key, false)), &entry.value), indent);
            }
        }
        Value::Seq(items) => items.iter().for_each(|item| item_lines(out, item, indent)),
        Value::Scalar(_) => {}
    }
}

/// A list item: `- scalar`, or the item's block with its first line led by the dash.
fn item_lines(out: &mut String, item: &Node, indent: usize) {
    let pad = " ".repeat(indent);
    if let Some(text) = inline(item) {
        return line(out, &[&pad, "- ", &text]);
    }
    let mut block = String::new();
    body(&mut block, item, indent + 2);
    let first = " ".repeat(indent + 2);
    match block.strip_prefix(&first) {
        Some(rest) => out.extend([pad.as_str(), "- ", rest]),
        None => out.push_str(&block),
    }
}

/// The text of a scalar or an empty collection, which sits on its key's line.
fn inline(node: &Node) -> Option<String> {
    match &node.value {
        Value::Scalar(scalar) if scalar.kind == ScalarKind::String => Some(write_text(&scalar.text, false)),
        Value::Scalar(scalar) => Some(scalar.text.clone()),
        Value::Map(entries) if entries.is_empty() => Some("{}".to_owned()),
        Value::Seq(items) if items.is_empty() => Some("[]".to_owned()),
        _ => None,
    }
}

/// One line made of `parts`.
fn line(out: &mut String, parts: &[&str]) {
    out.extend(parts.iter().copied());
    out.push('\n');
}
