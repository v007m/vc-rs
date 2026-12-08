//! Header names are stored in lowercase, so a literal key read from `response.headers` or
//! `request.headers` is lowercased when the program is prepared: `response.headers['X-Id']`
//! reads `x-id` (D873).

use cel::common::ast::{CallExpr, Expr, IdedExpr, LiteralValue};
use cel::common::types::CelString;

/// The index operator, `x[i]`.
const INDEX: &str = "_[_]";

/// The roots whose `headers` hold lowercase names.
const ROOTS: &[&str] = &["response", "request"];

/// Lowercases the literal key of `call` when it indexes `response.headers` or `request.headers`.
pub fn lowercase_key(call: &mut CallExpr) {
    if call.func_name != INDEX || call.target.is_some() {
        return;
    }
    let [headers, key] = call.args.as_mut_slice() else { return };
    if !is_headers(headers) {
        return;
    }
    if let Expr::Literal(LiteralValue::String(name)) = &mut key.expr {
        *name = CelString::from(name.inner().to_lowercase());
    }
}

fn is_headers(expr: &IdedExpr) -> bool {
    let Expr::Select(select) = &expr.expr else { return false };
    let Expr::Ident(root) = &select.operand.expr else { return false };
    select.field == "headers" && ROOTS.contains(&root.as_str())
}
