//! The words of V2302 for a value of the wrong kind: what the key takes and what to write
//! instead, with one article form. A key's own value says it as `` `notify` takes a list: write
//! `notify: [{slack: …}]` ``; a value inside a list or map says what was expected and found.

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_parser::{Node, ScalarKind};

use super::{Key, Shape, Ty};
use crate::shape_check::found;

/// What to write for a map whose single text or number is a common slip, by the shape's title.
const SCALAR_HELP: &[(&str, &str)] = &[("expect", "{status: 200}")];

/// What to write for a list of maps that no key of the shape says, by the key's name.
const LIST_HELP: &[(&str, &str)] = &[("notify", "[{slack: …}]")];

/// Words read letter by letter whose first letter sounds like a vowel: "an `mtls` auth".
const SPELLED: &[&str] = &["ID", "mtls"];

/// `word` with "a" or "an" before it.
#[must_use]
pub fn article(word: &str) -> String {
    let bare = word.trim_start_matches('`');
    let vowel = bare.starts_with(['a', 'e', 'i', 'o', 'u']) || SPELLED.iter().any(|spelled| bare.starts_with(spelled));
    format!("{} {word}", if vowel { "an" } else { "a" })
}

/// `` `min`, `max` ``: a shape's first three keys, and `…` when it has more.
fn first_keys(shape: &Shape) -> String {
    let names: Vec<String> = shape.all_keys().take(3).map(|key| format!("`{}`", key.name)).collect();
    let more = if shape.all_keys().nth(3).is_some() { ", …" } else { "" };
    format!("{}{more}", names.join(", "))
}

/// How a message names what `ty` takes: a map by its first keys, not by its shape's name.
pub fn expected(ty: Ty) -> String {
    match ty {
        Ty::Obj(shape) => format!("a map of {}", first_keys(shape())),
        Ty::List(Ty::Obj(shape)) => format!("a list of maps of {}", first_keys(shape())),
        Ty::MapOf(_) => "a map".to_owned(),
        Ty::List(Ty::MapOf(_)) => "a list of maps".to_owned(),
        Ty::Either(alternatives) => alternatives.iter().map(|ty| alternative(*ty)).collect::<Vec<_>>().join(" or "),
        other => article(&other.describe()),
    }
}

/// One alternative of an `Either`, with its article like the rest of the message: `an integer`.
fn alternative(ty: Ty) -> String {
    match ty {
        Ty::Enum(_) => ty.describe(),
        other => expected(other),
    }
}

/// V2302 for `node`, a value that is not what `ty` takes, inside a list or map.
pub fn mismatch(node: &Node, ty: Ty) -> Diagnostic {
    let message = format!("expected {}, found {}", expected(ty), found(node));
    let diagnostic = Diagnostic::new(Code::V2302, node.span, message).label(format!("expected {}", expected(ty)));
    match unquoted(node, ty) {
        Some(text) => {
            let help = format!("write `{text}` without quotes");
            let fix = Fix::certain(format!("Write `{text}`"), vec![TextEdit::replace(node.span, text)]);
            diagnostic.help(help).fix(fix)
        }
        None => diagnostic,
    }
}

/// V2302 for the value of `key` when it is not what `key` takes. A map or a list says what to
/// write; any other type says what was expected, as [`mismatch`] does.
pub fn takes(key: &Key, node: &Node) -> Diagnostic {
    let Some((kind, written)) = structure(key) else { return mismatch(node, key.ty) };
    let name = key.name;
    let message = format!("`{name}` takes {kind}: write `{name}: {written}`");
    Diagnostic::new(Code::V2302, node.span, message).label(format!("found {}", found(node)))
}

/// What `key` takes, "a map" or "a list", and one value of it, when its type is a map or a list.
fn structure(key: &Key) -> Option<(&'static str, String)> {
    let example = |own: &str| key.example.map_or_else(|| own.to_owned(), str::to_owned);
    match key.ty {
        Ty::Obj(shape) => Some(("a map", example(&map_example(shape())))),
        Ty::MapOf(_) => Some(("a map", example("{name: …}"))),
        Ty::List(item) => Some(("a list", example(&list_example(key.name, *item)))),
        _ => None,
    }
}

/// A map of `shape`: the written help for its title, else its first key.
fn map_example(shape: &Shape) -> String {
    let own = SCALAR_HELP.iter().find(|(title, _)| *title == shape.title).map(|(_, written)| (*written).to_owned());
    own.unwrap_or_else(|| format!("{{{}: …}}", shape.all_keys().next().map_or("key", |key| key.name)))
}

/// A list of `item`: the written help for the key, else one item.
fn list_example(name: &str, item: Ty) -> String {
    let own = LIST_HELP.iter().find(|(key, _)| *key == name).map(|(_, written)| (*written).to_owned());
    own.unwrap_or_else(|| match item {
        Ty::Obj(shape) => format!("[{}]", map_example(shape())),
        Ty::MapOf(_) => "[{name: …}]".to_owned(),
        _ => "[item, …]".to_owned(),
    })
}

/// The text of a quoted scalar that reads as the integer or boolean `ty` takes, or one of its
/// alternatives takes (`retry: "3"`).
fn unquoted(node: &Node, ty: Ty) -> Option<String> {
    let scalar = node.as_scalar().filter(|scalar| scalar.kind == ScalarKind::String)?;
    let plain = vc_parser::Scalar::new(scalar.text.clone(), vc_parser::ScalarStyle::Plain);
    reads_as(plain.kind, ty).then_some(plain.text)
}

/// Whether a plain scalar of `kind` is the integer or boolean `ty` takes.
fn reads_as(kind: ScalarKind, ty: Ty) -> bool {
    match ty {
        Ty::Int => matches!(kind, ScalarKind::Int),
        Ty::Bool => kind == ScalarKind::Bool,
        Ty::Either(alternatives) => alternatives.iter().any(|alternative| reads_as(kind, *alternative)),
        _ => false,
    }
}
