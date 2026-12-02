//! Value rewrites for `expect` (D855): the words `none` and `any` of `errors` are now matchers.

use vc_parser::Node;

use super::Written;

/// `errors: none` is `errors: []`, and `errors: any` is `errors: {$empty: false}`; any other value stays.
pub fn errors(node: &Node) -> Option<Written> {
    let written = match node.as_str()? {
        "none" => "[]",
        "any" => "{$empty: false}",
        _ => return None,
    };
    Some(vec![("errors".to_owned(), written.to_owned())])
}
