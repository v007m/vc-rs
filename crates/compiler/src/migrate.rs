//! The migration pass: rewrites old spellings of keys and values to the current ones, once,
//! right after the parse (spec review P0).
//!
//! The rewrite is in the tree only. Every node keeps the span of the text the author wrote, so
//! later diagnostics still underline it; the text changes only through the fix of the V1019
//! each rewrite reports. It works on the parsed tree, so it reads a JSON source as it reads YAML;
//! for JSON only the fixes of one replaced span (a key, an enum word) are written. Old spellings are declared on the shapes ([`Rename`](crate::shapes::Rename)).

mod apply;
mod block;
mod edits;
mod merge;

pub use edits::key as key_edit;
#[cfg(test)]
mod tests;

use vc_diagnostics::{Diagnostic, Diagnostics};
use vc_parser::{Node, Syntax, Value};

use crate::shapes::{Shape, Ty};

/// What a walk needs besides the tree: the file's text and the V1019s so far.
struct Cx<'t> {
    text: &'t str,
    /// A JSON source: only a fix of one replaced span is written for it.
    json: bool,
    diagnostics: Vec<Diagnostic>,
    /// The value rewrites so far, for a later one that writes the same key.
    products: Vec<merge::Product>,
}

/// Rewrites the old spellings in `root`, a file of the shape `shape`, and reports each as V1019.
pub fn run(root: &mut Node, shape: &'static Shape, (text, syntax): (&str, Syntax)) -> Diagnostics {
    let mut cx = Cx { text, json: syntax == Syntax::Json, diagnostics: Vec::new(), products: Vec::new() };
    map(root, shape, &mut cx);
    cx.diagnostics.into_iter().collect()
}

fn walk(node: &mut Node, ty: Ty, cx: &mut Cx<'_>) {
    match ty {
        Ty::Obj(shape) if matches!(node.value, Value::Map(_)) => map(node, shape(), cx),
        Ty::List(inner) | Ty::MapOf(inner) => children(node, *inner, cx),
        Ty::Either(alternatives) => {
            if let Some(ty) = alternatives.iter().find(|ty| has_kind(**ty, node)) {
                walk(node, *ty, cx);
            }
        }
        _ => {}
    }
}

fn children(node: &mut Node, ty: Ty, cx: &mut Cx<'_>) {
    match &mut node.value {
        Value::Seq(items) => items.iter_mut().for_each(|item| walk(item, ty, cx)),
        Value::Map(entries) => entries.iter_mut().for_each(|entry| walk(&mut entry.value, ty, cx)),
        Value::Scalar(_) => {}
    }
}

/// Renames the keys of the map `node`, then walks what its declared keys hold.
fn map(node: &mut Node, shape: &'static Shape, cx: &mut Cx<'_>) {
    for rename in shape.all_renames() {
        apply::rename(node, rename, cx);
    }
    if let Value::Map(entries) = &mut node.value {
        for entry in entries {
            if let Some(key) = shape.find(&entry.key) {
                walk(&mut entry.value, key.ty, cx);
            }
        }
    }
}

/// Whether `node` is the kind of value `ty` describes, as far as a walk into it needs.
fn has_kind(ty: Ty, node: &Node) -> bool {
    match (ty, &node.value) {
        (Ty::Obj(_) | Ty::MapOf(_), Value::Map(_)) | (Ty::List(_), Value::Seq(_)) => true,
        (Ty::Either(alternatives), _) => alternatives.iter().any(|ty| has_kind(*ty, node)),
        _ => false,
    }
}
