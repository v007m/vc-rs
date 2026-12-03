//! Value rewrites for a test's `defaults` block (D851): `auth`, `headers`, `query` and `expect`
//! written beside `steps` are what every step starts from, so they move into `defaults`.

use vc_parser::Node;

use super::Written;
use super::config_moves::flow;

/// `key: value` beside `steps` is `defaults: {key: value}`; sibling rewrites fold into one block.
fn into_defaults(key: &str, node: &Node) -> Written {
    vec![("defaults".to_owned(), format!("{{{key}: {}}}", flow(node)))]
}

/// `auth` beside `steps`.
#[expect(clippy::unnecessary_wraps, reason = "every rewrite has the `RewriteFn` signature")]
pub fn auth(node: &Node) -> Option<Written> {
    Some(into_defaults("auth", node))
}

/// `headers` beside `steps`.
#[expect(clippy::unnecessary_wraps, reason = "every rewrite has the `RewriteFn` signature")]
pub fn headers(node: &Node) -> Option<Written> {
    Some(into_defaults("headers", node))
}

/// `query` beside `steps`.
#[expect(clippy::unnecessary_wraps, reason = "every rewrite has the `RewriteFn` signature")]
pub fn query(node: &Node) -> Option<Written> {
    Some(into_defaults("query", node))
}

/// `expect` beside `steps`.
#[expect(clippy::unnecessary_wraps, reason = "every rewrite has the `RewriteFn` signature")]
pub fn expect(node: &Node) -> Option<Written> {
    Some(into_defaults("expect", node))
}

#[cfg(test)]
#[path = "test_defaults_tests.rs"]
mod tests;
