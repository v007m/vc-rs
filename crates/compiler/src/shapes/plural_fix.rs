//! Singular and plural keys, and one text where a list goes (D954). A key that is another plus
//! `s` gets one certain fix, a rename, only when its value is what the known key takes, and a plain
//! text where a list of text goes is wrapped in the same fix (`tag: smoke` becomes
//! `tags: [smoke]`). A value that does not fit gets no certain fix.

use vc_diagnostics::{Diagnostic, Fix, TextEdit};
use vc_parser::{Entry, Node, ScalarKind, ScalarStyle, Value};

use super::{Key, Ty};
use crate::shape_check::{accepts, mismatch};

/// Characters that make a text more than one plain list item, or one that needs care to write.
const UNSAFE: &[char] = &[',', '[', ']', '{', '}', '#', ':', '\'', '"', '\\'];

/// The certain fix for `entry`, a key that is `known` plus or minus an `s`.
pub fn plural_fix(entry: &Entry, known: &Key) -> Option<Fix> {
    let (written, name) = (entry.key.as_str(), known.name);
    if written == name || !(written == format!("{name}s") || name == format!("{written}s")) {
        return None;
    }
    let rename = TextEdit::replace(entry.key_span, renamed(entry, name)?);
    if fits(known.ty, &entry.value) {
        return Some(Fix::certain(format!("Write `{name}`"), vec![rename]));
    }
    let Ty::List(item) = known.ty else { return None };
    let wrapped = wrapped(&entry.value, *item)?;
    let edit = TextEdit::replace(entry.value.span, wrapped.clone());
    Some(Fix::certain(format!("Write `{name}: {wrapped}`"), vec![rename, edit]))
}

/// V2302 for one text where the list `key` takes goes: the help says to write a list, and the fix
/// wraps a plain text.
pub fn one_for_list(entry: &Entry, key: &Key) -> Option<Diagnostic> {
    let Ty::List(item) = key.ty else { return None };
    let text = entry.value.as_str().filter(|_| !accepts(key.ty, &entry.value))?;
    let found = mismatch(&entry.value, key.ty);
    match wrapped(&entry.value, *item) {
        Some(list) => {
            let edit = TextEdit::replace(entry.value.span, list.clone());
            let fix = Fix::certain(format!("Write `{}: {list}`", key.name), vec![edit]);
            Some(found.help(format!("write a list: `{}: {list}`", key.name)).fix(fix))
        }
        None if text.contains(['"', '\\']) || text.contains(char::is_control) => {
            Some(found.help(format!("write a list: `{}: [item, …]`", key.name)))
        }
        None if text.contains(UNSAFE) => Some(found.help(format!("write a list: `{}: [\"{text}\"]`", key.name))),
        None => Some(found.help(format!("write a list: `{}: [{text}]`", key.name))),
    }
}

/// `node`'s text as a one-item flow list when `item` takes it: plain text with none of
/// `,[]{}#:` and no quote, written plain when it was plain and in double quotes otherwise.
fn wrapped(node: &Node, item: Ty) -> Option<String> {
    let scalar = node.as_scalar().filter(|scalar| scalar.kind == ScalarKind::String)?;
    let text = scalar.text.as_str();
    let safe = !text.is_empty() && text == text.trim() && !text.contains(UNSAFE) && !text.contains(char::is_control);
    let takes = match item {
        Ty::Text | Ty::Template => true,
        Ty::Enum(words) => words.contains(&text),
        _ => false,
    };
    if !safe || !takes {
        return None;
    }
    Some(if scalar.style == ScalarStyle::Plain { format!("[{text}]") } else { format!("[\"{text}\"]") })
}

/// The key `name` as `entry` writes its key: bare, or in the quotes it has.
fn renamed(entry: &Entry, name: &str) -> Option<String> {
    let length = entry.key_span.byte_range().len();
    if length == entry.key.len() {
        Some(name.to_owned())
    } else if length == entry.key.len() + 2 {
        Some(format!("\"{name}\""))
    } else {
        None
    }
}

/// Whether `node` is a value `ty` takes, down to the words of an enum.
fn fits(ty: Ty, node: &Node) -> bool {
    match (ty, &node.value) {
        (Ty::Enum(words), _) => node.as_str().is_some_and(|text| words.contains(&text)),
        (Ty::List(item), Value::Seq(items)) => items.iter().all(|each| fits(*item, each)),
        (Ty::List(_), _) => false,
        (other, _) => accepts(other, node),
    }
}
