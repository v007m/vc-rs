//! One old spelling: the rewrite in the tree, and the V1019 with the fix that rewrites the text.

use vc_diagnostics::{Code, Diagnostic, Fix};
use vc_model::{SourceFileId, SourceSpan};
use vc_parser::{Entry, Node, Scalar, ScalarKind, Syntax, Value};

use super::Cx;
use super::edits::{self, Target};
use super::merge;
use crate::shapes::{Folded, HandFn, Rename, Renamed, Written};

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
    let Some(mut plan) = plan(entries, index, (rename, cx.text)) else {
        return by_hand_rename((entries, index), rename, cx);
    };
    if cx.json && !matches!(rename.to, Renamed::Key(_) | Renamed::Word(..)) {
        plan.fix = None;
        if let Some(entry) = entries.get(index).filter(|_| !plan.pairs.is_empty()) {
            plan.help = json_help(edits::written(entry, &plan.pairs));
        }
    }
    if !merge::fold(merge::Site { entries, index, plan: &mut plan }, cx) {
        return refused_move((entries, index), (rename, &plan), cx);
    }
    let help = if matches!(rename.to, Renamed::Removed(_)) { plan.help } else { help_of(&plan) };
    let diagnostic = Diagnostic::new(Code::V1019, plan.at, plan.message).label("old spelling").help(help);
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

/// Points a move whose target the author already wrote at the keys to move by hand.
fn refused_move((entries, index): (&mut Vec<Entry>, usize), (rename, plan): (&Rename, &Plan), cx: &mut Cx<'_>) {
    let Renamed::Moved(_, by_hand) = rename.to else { return };
    let taken = plan
        .pairs
        .iter()
        .map(|(key, _)| key.clone())
        .find(|key| entries.iter().enumerate().any(|(at, e)| at != index && e.key == *key));
    by_hand_moves((entries, index), (by_hand, taken.unwrap_or_default()), cx);
}

/// Reports an old key whose new spelling the author also wrote as a V1019 with no fix, and takes
/// it out of the tree so the unknown-key check does not say it again: they merge it by hand.
fn by_hand_rename((entries, index): (&mut Vec<Entry>, usize), rename: &Rename, cx: &mut Cx<'_>) {
    let (to, name) = match rename.to {
        Renamed::Key(new) | Renamed::Path(&[new]) => (new.to_owned(), new),
        Renamed::Path(path @ &[.., name]) if taken_path(entries, rename) => (path.join("."), name),
        _ => return,
    };
    let Some(entry) = entries.get(index) else { return };
    let message = format!("`{}` is now `{to}`, which is also written", entry.key);
    let help = format!("merge it into `{to}` by hand: `{name}` is already written");
    cx.diagnostics.push(Diagnostic::new(Code::V1019, entry.key_span, message).label("old spelling").help(help));
    entries.remove(index);
}

/// Whether the map a `Renamed::Path` names is written with the key the path ends in.
fn taken_path(entries: &[Entry], rename: &Rename) -> bool {
    let Renamed::Path(path) = rename.to else { return false };
    let Some((name, parent)) = path.split_last() else { return false };
    matches!(locate(entries, parent), Target::Map(map) if map.get(name).is_some())
}

/// What to write by hand in a JSON file, which gets no fix, for the YAML `pairs`:
/// `write "limits": {"concurrency": 4} by hand`.
pub(super) fn json_help(pairs: &[(String, String)]) -> String {
    let one = |(key, value): &(String, String)| {
        let (node, _) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, value);
        node.map_or_else(|| format!("\"{key}\": {value}"), |node| format!("\"{key}\": {}", json_text(&node)))
    };
    format!("write `{}` by hand", pairs.iter().map(one).collect::<Vec<_>>().join(", "))
}

/// `node` as JSON text.
fn json_text(node: &Node) -> String {
    match &node.value {
        Value::Scalar(scalar) if scalar.kind == ScalarKind::String => json_string(&scalar.text),
        Value::Scalar(scalar) => scalar.text.clone(),
        Value::Seq(items) => format!("[{}]", items.iter().map(json_text).collect::<Vec<_>>().join(", ")),
        Value::Map(entries) => {
            let one = |entry: &Entry| format!("{}: {}", json_string(&entry.key), json_text(&entry.value));
            format!("{{{}}}", entries.iter().map(one).collect::<Vec<_>>().join(", "))
        }
    }
}

/// `text` as a JSON string, with quotes, backslashes and control characters escaped.
fn json_string(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// Reports each entry the rewrite moves as a V1019 with no fix, and takes it out of the tree: the
/// key `taken` it moves to is already written, so the author moves it (D963).
fn by_hand_moves((entries, index): (&mut [Entry], usize), (by_hand, taken): (HandFn, String), cx: &mut Cx<'_>) {
    let Some(entry) = entries.get_mut(index) else { return };
    let moves = by_hand(&entry.value);
    let help = format!("move it by hand: `{taken}` already exists");
    for (at, message) in &moves {
        cx.diagnostics
            .push(Diagnostic::new(Code::V1019, *at, message.clone()).label("old spelling").help(help.clone()));
    }
    if let Value::Map(children) = &mut entry.value.value {
        children.retain(|child| moves.iter().all(|(at, _)| *at != child.key_span));
    }
}

/// The help of `plan`: its fix's title, so what is said is what `--fix` writes (D942).
pub(super) fn help_of(plan: &Plan) -> String {
    plan.fix.as_ref().map_or_else(|| plan.help.clone(), |fix| lower_first(&fix.title))
}

/// `text` with its first letter in lower case.
pub(super) fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_lowercase().chain(chars).collect())
}

fn plan(entries: &[Entry], index: usize, (rename, text): (&Rename, &str)) -> Option<Plan> {
    let entry = entries.get(index)?;
    match rename.to {
        Renamed::Key(new) | Renamed::Path(&[new]) => by_key(entries, entry, (new, text)),
        Renamed::Path(path) => by_path(entries, entry, (path, text)),
        Renamed::Value(rewrite) | Renamed::Moved(rewrite, _) => by_value(entry, (rewrite(&entry.value)?, text)),
        Renamed::ValueAt(rewrite, focus) => {
            let mut plan = by_value(entry, (rewrite(&entry.value)?, text))?;
            if let Some((at, message)) = focus(&entry.value) {
                (plan.at, plan.message) = (at, message);
            }
            Some(plan)
        }
        Renamed::PathBeside(sibling, path, rewrite) if entries.iter().any(|other| other.key == sibling) => {
            Some(by_beside(entry, (path, rewrite(&entry.value)?), text))
        }
        Renamed::PathBeside(..) => None,
        Renamed::Fold(fold) => by_fold(entries, entry, (fold(entries)?, text)),
        Renamed::Removed(why) => Some(removed(entry, (text, why))),
        Renamed::Word(from, to) => by_word(entry, ((from, to), text)),
    }
}

fn by_key(entries: &[Entry], entry: &Entry, (new, text): (&str, &str)) -> Option<Plan> {
    if entries.iter().any(|other| other.key == new) {
        return None;
    }
    let fix = Fix::certain(format!("Rename `{}` to `{new}`", entry.key), edits::key(text, entry, new));
    let message = format!("`{}` is now `{new}`", entry.key);
    let renamed = made(entry, new, entry.value.clone());
    Some(Plan {
        at: entry.key_span,
        message,
        help: format!("write `{new}`"),
        fix: Some(fix),
        tree: Tree::Replace(vec![renamed]),
        pairs: Written::new(),
    })
}

fn by_word(entry: &Entry, ((from, to), text): ((&str, &str), &str)) -> Option<Plan> {
    let scalar = entry.value.as_scalar().filter(|scalar| scalar.text == from)?;
    let value = Node { value: Value::Scalar(Scalar::new(to, scalar.style)), span: entry.value.span };
    let fix = Fix::certain(format!("Write `{to}`"), edits::word(text, &entry.value, to));
    let message = format!("`{}: {from}` is now `{}: {to}`", entry.key, entry.key);
    let new = made(entry, &entry.key, value);
    Some(Plan {
        at: entry.value.span,
        message,
        help: format!("write `{to}`"),
        fix: Some(fix),
        tree: Tree::Replace(vec![new]),
        pairs: Written::new(),
    })
}

fn removed(entry: &Entry, (text, why): (&str, &str)) -> Plan {
    let fix = edits::remove(text, entry).map(|edits| Fix::certain(format!("Drop `{}`", entry.key), edits));
    let message = format!("`{}` is no longer used", entry.key);
    Plan {
        at: entry.key_span,
        message,
        help: format!("remove it: {why}"),
        fix,
        tree: Tree::Replace(Vec::new()),
        pairs: Written::new(),
    }
}

fn by_value(entry: &Entry, (pairs, text): (Written, &str)) -> Option<Plan> {
    let new: Vec<Entry> = pairs.iter().map(|(key, value)| read(entry, key, value)).collect::<Option<_>>()?;
    let written = edits::written(entry, &pairs)
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join(", ");
    let fix = edits::rewrite(text, entry, &pairs).map(|edits| Fix::certain(format!("Write `{written}`"), edits));
    let message = value_message(entry, (&pairs, &written), text);
    let help = if written.is_empty() { "remove it".to_owned() } else { format!("write `{written}`") };
    Some(Plan { at: entry.key_span, message, help, fix, tree: Tree::Replace(new), pairs })
}

/// What a value rewrite changes: `` `on: failure` is now `on: failed` `` when the old value is
/// written on the key's line, else where its keys went, as in `` part of `defaults` moved to `limits` ``.
fn value_message(entry: &Entry, (pairs, written): (&Written, &str), text: &str) -> String {
    let span = entry.value.span;
    let inline = !super::block::is_block(entry) && !written.is_empty();
    let old = text.get(span.start.offset..span.end.offset).filter(|old| inline && !old.contains('\n'));
    if let Some(old) = old {
        return format!("`{}: {old}` is now `{written}`", entry.key);
    }
    let moved: Vec<&str> = pairs.iter().map(|(key, _)| key.as_str()).filter(|key| *key != entry.key).collect();
    let to = crate::suggest::quoted(&moved);
    match (moved.is_empty(), pairs.iter().any(|(key, _)| *key == entry.key)) {
        (true, _) => format!("`{}` is written another way now", entry.key),
        (false, true) => format!("part of `{}` moved to {to}", entry.key),
        (false, false) => format!("`{}` moved to {to}", entry.key),
    }
}

fn by_fold(entries: &[Entry], entry: &Entry, (folded, text): (Folded, &str)) -> Option<Plan> {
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
    let help = format!("write `{written}`{by}");
    Some(Plan { at: entry.key_span, message, help, fix, tree: Tree::Fold(new, folded.gone), pairs: Written::new() })
}

fn by_beside(entry: &Entry, (path, pairs): (&'static [&'static str], Written), text: &str) -> Plan {
    let written = pairs.iter().map(|(key, value)| format!("{key}: {value}")).collect::<Vec<_>>().join(", ");
    let fix = edits::rewrite(text, entry, &pairs).map(|edits| Fix::certain(format!("Write `{written}`"), edits));
    let to = path.join(".");
    let message = format!("`{}` moved to `{to}`", entry.key);
    let help = format!("write it as `{to}`");
    Plan { at: entry.key_span, message, help, fix, tree: Tree::Move(path, entry.clone()), pairs }
}

fn by_path(entries: &[Entry], entry: &Entry, (path, text): (&'static [&'static str], &str)) -> Option<Plan> {
    let (name, parent) = path.split_last()?;
    let target = locate(entries, parent);
    let taken = matches!(&target, Target::Map(map) if map.get(name).is_some());
    if taken || matches!(target, Target::Blocked) {
        return None;
    }
    let to = path.join(".");
    let fix = edits::moved(text, (entry, entries), (&target, path)).map(|(edits, certain)| {
        let title = format!("Rename `{}` to `{to}`", entry.key);
        if certain { Fix::certain(title, edits) } else { Fix::suggested(title, edits) }
    });
    let message = format!("`{}` moved to `{to}`", entry.key);
    let tree = Tree::Move(path, entry.clone());
    let help = format!("write it as `{to}`");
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
    respan(&mut node, &entry.value);
    Some(made(entry, key, node))
}

/// `entry` with the key `key` and the value `value`; its spans stay.
fn made(entry: &Entry, key: &str, value: Node) -> Entry {
    let mut made = entry.clone();
    key.clone_into(&mut made.key);
    made.value = value;
    made
}

/// Gives `node` the span of `original`, and each key it shares with `original` that key's own span,
/// so a rename inside a moved map underlines the key, not the whole map.
fn respan(node: &mut Node, original: &Node) {
    let span = original.span;
    node.span = span;
    match (&mut node.value, &original.value) {
        (Value::Map(entries), Value::Map(old)) => entries.iter_mut().for_each(|entry| {
            let known = old.iter().find(|known| known.key == entry.key);
            entry.key_span = known.map_or(span, |known| known.key_span);
            respan(&mut entry.value, known.map_or(original, |known| &known.value));
        }),
        (Value::Map(entries), _) => entries.iter_mut().for_each(|entry| {
            entry.key_span = span;
            respan(&mut entry.value, original);
        }),
        (Value::Seq(items), _) => items.iter_mut().for_each(|item| respan(item, original)),
        (Value::Scalar(_), _) => {}
    }
}
