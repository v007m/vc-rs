//! Value rewrites for a test and an action (D866, D867): `keep` and `standalone` say the opposite of their successors.

use vc_parser::Node;

use super::Written;

/// `keep: true` is `cleanup: false`, and `keep: false` is `cleanup: true`.
pub fn keep(node: &Node) -> Option<Written> {
    let kept = node.as_scalar()?.text.eq_ignore_ascii_case("true");
    Some(vec![("cleanup".to_owned(), (!kept).to_string())])
}

/// `standalone: false` is `reuseOnly: true`; `standalone: true` was the default and is dropped.
pub fn standalone(node: &Node) -> Option<Written> {
    let alone = node.as_scalar()?.text.eq_ignore_ascii_case("true");
    Some(if alone { Vec::new() } else { vec![("reuseOnly".to_owned(), "true".to_owned())] })
}
