//! The old spelling of the load file's check scope (D882): `checks: full` is `expect: all`.

use vc_parser::Node;

use super::Written;

/// `checks: api|full` is `expect: api|all`; any other word moves with the key and is refused there.
pub fn checks(node: &Node) -> Option<Written> {
    let word = node.as_scalar()?.text.as_str();
    let word = if word == "full" { "all" } else { word };
    Some(vec![("expect".to_owned(), word.to_owned())])
}
