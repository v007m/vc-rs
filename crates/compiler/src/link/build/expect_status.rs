//! When an api's `save` runs: its `saveOn` and the status its `expect` checks.

use vc_model::{Expect, Matcher, StatusPattern};
use vc_parser::Node;

use crate::link::project::Source;
use crate::parts::Piece;

/// When an api's `save` runs (D191): its `saveOn` at `node`, else the status its `expect`
/// checks ([`Expect::status_or`]), else `success`, its type's (D386); and whether it is the
/// written `saveOn`, which is status only on a `graphql` api (D345). A `saveOn` that did not
/// compile to a matcher is not written.
pub fn save_on(
    source: &Source<'_>,
    node: Option<&Node>,
    (expect, success): (&Expect, StatusPattern),
) -> (Matcher, bool) {
    let written = node.and_then(|node| match source.piece(node) {
        Some(Piece::Matcher(matcher)) => Some(matcher.clone()),
        _ => None,
    });
    written.map_or_else(|| (expect.status_or(success), false), |matcher| (matcher, true))
}
