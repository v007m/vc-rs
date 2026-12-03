//! A matcher below a literal object (D896): `payment: {amount: {$gt: 0}}` compares the whole
//! object, and a `$gt` key there would be compared as data, so it is V2217 instead of a literal
//! that can never be equal. `$eq` takes an object whole and never comes here.

use vc_diagnostics::{Code, Diagnostic};
use vc_parser::{Node, Value};

use super::find;
use crate::parts::Cx;

/// V2217 for each matcher key written below the literal `node`, its map or list.
pub(super) fn check(cx: &mut Cx<'_>, node: &Node) {
    match &node.value {
        Value::Map(entries) => {
            for entry in entries {
                if find(&entry.key).is_some() {
                    cx.push(inside(&entry.key, entry.key_span));
                } else {
                    check(cx, &entry.value);
                }
            }
        }
        Value::Seq(items) => items.iter().for_each(|item| check(cx, item)),
        Value::Scalar(_) => {}
    }
}

fn inside(key: &str, span: vc_model::SourceSpan) -> Diagnostic {
    let message = format!("`{key}` is inside a literal object, where it is compared as data");
    Diagnostic::new(Code::V2217, span, message)
        .label("not a matcher here")
        .note("a map of plain keys is compared whole, so a matcher in it never runs")
        .help(
            "under `body.match`, name the field by its path, as in `payment.amount: {$gt: 0}`, or each item of a \
             list as in `items[*].price: {$every: {$gt: 0}}`; to compare the object whole, write it under `$eq: {…}`",
        )
}
