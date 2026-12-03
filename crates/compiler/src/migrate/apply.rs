//! One old spelling: the rewrite in the tree, and the V1019 with the fix that rewrites the text.

use vc_diagnostics::{Code, Diagnostic, Fix};
use vc_model::SourceSpan;
use vc_parser::{Entry, Node, Scalar, Syntax, Value};

use super::Cx;
use super::edits::{self, Target};
use super::merge;
use crate::shapes::{Folded, Rename, Renamed, Written};

/// What a rename does to the tree.
pub(super) enum Tree {
    /// The entry is replaced by these, none for a removal.
    Replace(Vec<Entry>),
    /// The entry is replaced by these, and the entries with the keys are removed.
    Fold(Vec<Entry>, &'static [&'static str]),
    /// The entry moves to the path below its map.
    Move(&'static [&'static str], Entry),
}

/// One old spelling found: what to say, where, and what to do about it.
pub(super) struct Plan {
    pub(super) at: SourceSpan,
    pub(super) message: String,
    pub(super) help: String,
    pub(super) fix: Option<Fix>,
    pub(super) tree: Tree,
    /// The entries a value rewrite writes; empty for the other renames.
    pub(super) pairs: Written,
}

/// Rewrites the entry of `map` that `rename` names, if it is written and the new spelling fits.
pub(super) fn rename(map: &mut Node, rename: &Rename, cx: &mut Cx<'_>) {
    let Value::Map(entries) = &mut map.value else { return };
    let Some(index) = entries.iter().position(|entry| entry.key == rename.old) else { return };
    let Some(mut plan) = plan(entries, index, (rename, cx.text)) else { return };
    if cx.json && !matches!(rename.to, Renamed::Key(_) | Renamed::Word(..)) {
        plan.fix = None;
    }
    if !merge::fold(merge::Site { entries, index, plan: &mut plan }, cx) {
        return;
    }
    let diagnostic = Diagnostic::new(Code::V1019, plan.at, plan.message).label("old spelling").help(plan.help);
    let diagnostic = plan.fix.into_iter().fold(diagnostic, Diagnostic::fix);
    if !plan.pairs.is_empty() {
        let product = merge::Product::new(entries.get(index), (cx.diagnostics.len(), plan.pairs));
        cx.products.extend(product);
    }
    cx.diagnostics.push(diagnostic);
    match plan.tree {
        Tree::Replace(new) => drop(entries.splice(index..=index, new)),
        Tree::Fold(new, gone) => {
            entries.splice(index..=index, new);
            entries.retain(|entry| !gone.contains(&entry.key.as_str()));
        }
        Tree::Move(path, moved) => {
            entries.remove(index);
            put(entries, path, moved);
        }
    }
}

fn plan(entries: &[Entry], index: usize, (rename, text): (&Rename, &str)) -> Option<Plan> {
    let entry = entries.get(index)?;
    let decision = rename.decision;
    match rename.to {
        Renamed::Key(new) | Renamed::Path(&[new]) => by_key(entries, entry, (new, decision, text)),
        Renamed::Path(path) => by_path(entries, entry, (path, text, decision)),
        Renamed::Value(rewrite) => by_value(entry, (rewrite(&entry.value)?, text, decision)),
        Renamed::PathBeside(sibling, path, rewrite) if entries.iter().any(|other| other.key == sibling) => {
            Some(by_beside(entry, (path, rewrite(&entry.value)?), (text, decision)))
        }
        Renamed::PathBeside(..) => None,
        Renamed::Fold(fold) => by_fold(entries, entry, (fold(entries)?, text, decision)),
        Renamed::Removed(why) => Some(removed(entry, (text, decision, why))),
        Renamed::Word(from, to) => by_word(entry, ((from, to), text, decision)),
    }
}

fn by_key(entries: &[Entry], entry: &Entry, (new, decision, text): (&str, &str, &str)) -> Option<Plan> {
    if entries.iter().any(|other| other.key == new) {
        return None;
    }
    let fix = Fix::certain(format!("Rename `{}` to `{new}`", entry.key), edits::key(text, entry, new));
    let message = format!("`{}` is now `{new}`", entry.key);
    let renamed = made(entry, new, entry.value.clone());
    Some(Plan {
        at: entry.key_span,
        message,
        help: format!("write `{new}` ({decision})"),
        fix: Some(fix),
        tree: Tree::Replace(vec![renamed]),
        pairs: Written::new(),
    })
}

fn by_word(entry: &Entry, ((from, to), text, decision): ((&str, &str), &str, &str)) -> Option<Plan> {
    let scalar = entry.value.as_scalar().filter(|scalar| scalar.text == from)?;
    let value = Node { value: Value::Scalar(Scalar::new(to, scalar.style)), span: entry.value.span };
    let fix = Fix::certain(format!("Write `{to}`"), edits::word(text, &entry.value, to));
    let message = format!("`{}: {from}` is now `{}: {to}`", entry.key, entry.key);
    let new = made(entry, &entry.key, value);
    Some(Plan {
        at: entry.value.span,
        message,
        help: format!("write `{to}` ({decision})"),
        fix: Some(fix),
        tree: Tree::Replace(vec![new]),
        pairs: Written::new(),
    })
}

fn removed(entry: &Entry, (text, decision, why): (&str, &str, &str)) -> Plan {
    let fix = edits::remove(text, entry).map(|edits| Fix::certain(format!("Remove `{}`", entry.key), edits));
    let message = format!("`{}` is no longer used", entry.key);
    Plan {
        at: entry.key_span,
        message,
        help: format!("remove it ({decision}): {why}"),
        fix,
        tree: Tree::Replace(Vec::new()),
        pairs: Written::new(),
    }
}

fn by_value(entry: &Entry, (pairs, text, decision): (Written, &str, &str)) -> Option<Plan> {
    let new: Vec<Entry> = pairs.iter().map(|(key, value)| read(entry, key, value)).collect::<Option<_>>()?;
    let written = pairs.iter().map(|(key, value)| format!("{key}: {value}")).collect::<Vec<_>>().join(", ");
    let fix = edits::rewrite(text, entry, &pairs).map(|edits| Fix::certain(format!("Write `{written}`"), edits));
    let message = format!("`{}` is written another way now", entry.key);
    let help =
        if written.is_empty() { format!("remove it ({decision})") } else { format!("write `{written}` ({decision})") };
    Some(Plan { at: entry.key_span, message, help, fix, tree: Tree::Replace(new), pairs })
}

fn by_fold(entries: &[Entry], entry: &Entry, (folded, text, decision): (Folded, &str, &str)) -> Option<Plan> {
    let new: Vec<Entry> = folded.written.iter().map(|(key, value)| read(entry, key, value)).collect::<Option<_>>()?;
    let written = folded.written.iter().map(|(key, value)| format!("{key}: {value}")).collect::<Vec<_>>().join(", ");
    let taken: Vec<&Entry> = entries.iter().filter(|other| folded.gone.contains(&other.key.as_str())).collect();
    let mut edits = edits::rewrite(text, entry, &folded.written);
    for other in &taken {
        let removal = edits::remove_in(text, other, entries);
        edits = edits.zip(removal).map(|(own, gone)| own.into_iter().chain(gone).collect());
    }
    let title = format!("Write `{written}`");
    let fix = edits.map(|edits| if folded.certain { Fix::certain(title, edits) } else { Fix::suggested(title, edits) });
    let message = format!("`{}` is written another way now", entry.key);
    let by = taken.iter().fold(String::new(), |by, other| format!("{by} and remove `{}`", other.key));
    let help = format!("write `{written}`{by} ({decision})");
    Some(Plan { at: entry.key_span, message, help, fix, tree: Tree::Fold(new, folded.gone), pairs: Written::new() })
}

fn by_beside(entry: &Entry, (path, pairs): (&'static [&'static str], Written), (text, decision): (&str, &str)) -> Plan {
    let written = pairs.iter().map(|(key, value)| format!("{key}: {value}")).collect::<Vec<_>>().join(", ");
    let fix = edits::rewrite(text, entry, &pairs).map(|edits| Fix::certain(format!("Write `{written}`"), edits));
    let to = path.join(".");
    let message = format!("`{}` moved to `{to}`", entry.key);
    let help = format!("write it as `{to}` ({decision})");
    Plan { at: entry.key_span, message, help, fix, tree: Tree::Move(path, entry.clone()), pairs }
}

fn by_path(
    entries: &[Entry],
    entry: &Entry,
    (path, text, decision): (&'static [&'static str], &str, &str),
) -> Option<Plan> {
    let (name, parent) = path.split_last()?;
    let target = locate(entries, parent);
    let taken = matches!(&target, Target::Map(map) if map.get(name).is_some());
    if taken || matches!(target, Target::Blocked) {
        return None;
    }
    let to = path.join(".");
    let fix = edits::moved(text, (entry, entries), (&target, path)).map(|(edits, certain)| {
        let title = format!("Move `{}` to `{to}`", entry.key);
        if certain { Fix::certain(title, edits) } else { Fix::suggested(title, edits) }
    });
    let message = format!("`{}` moved to `{to}`", entry.key);
    let tree = Tree::Move(path, entry.clone());
    let help = format!("write it as `{to}` ({decision})");
    Some(Plan { at: entry.key_span, message, help, fix, tree, pairs: Written::new() })
}

/// The map at `parent` below `entries`, if it is written.
fn locate<'n>(entries: &'n [Entry], parent: &[&str]) -> Target<'n> {
    let (mut list, mut at) = (entries, None);
    for (depth, name) in parent.iter().enumerate() {
        let Some(found) = list.iter().find(|entry| entry.key == *name) else {
            return if depth == 0 { Target::Absent } else { Target::Partial };
        };
        if !matches!(found.value.value, Value::Map(_)) {
            return Target::Blocked;
        }
        (list, at) = (found.value.entries(), Some(&found.value));
    }
    at.map_or(Target::Absent, Target::Map)
}

/// Adds `moved` under `path` in `entries`, adding the maps the path names that are not there.
fn put(entries: &mut Vec<Entry>, path: &[&str], moved: Entry) {
    let Some((head, rest)) = path.split_first() else { return };
    if rest.is_empty() {
        return entries.push(made(&moved, head, moved.value.clone()));
    }
    let at = entries.iter().position(|entry| entry.key == *head).unwrap_or_else(|| {
        let value = Node { value: Value::Map(Vec::new()), span: moved.value.span };
        entries.push(made(&moved, head, value));
        entries.len() - 1
    });
    if let Some(Value::Map(inner)) = entries.get_mut(at).map(|entry| &mut entry.value.value) {
        put(inner, rest, moved);
    }
}

/// `entry` with the key `key` and the YAML `value` read in place of its own, spans kept.
pub(super) fn read(entry: &Entry, key: &str, value: &str) -> Option<Entry> {
    let (node, problems) = vc_parser::parse(entry.value.span.file, Syntax::Yaml, value);
    let mut node = node.filter(|_| !problems.has_errors())?;
    respan(&mut node, entry.value.span);
    Some(made(entry, key, node))
}

/// `entry` with the key `key` and the value `value`; its spans stay.
fn made(entry: &Entry, key: &str, value: Node) -> Entry {
    let mut made = entry.clone();
    key.clone_into(&mut made.key);
    made.value = value;
    made
}

fn respan(node: &mut Node, span: SourceSpan) {
    node.span = span;
    match &mut node.value {
        Value::Seq(items) => items.iter_mut().for_each(|item| respan(item, span)),
        Value::Map(entries) => entries.iter_mut().for_each(|entry| {
            entry.key_span = span;
            respan(&mut entry.value, span);
        }),
        Value::Scalar(_) => {}
    }
}
