//! When an api's `save` runs: its `saveOn`, else the success status of its type.

use vc_model::{Matcher, StatusPattern};
use vc_parser::Node;

use crate::link::project::Source;
use crate::parts::Piece;

/// When an api's `save` runs (D191): its `saveOn` at `node`, else `success`, its type's status
/// (D386, D856: the default no longer follows `expect.status`); and whether it is the written
/// `saveOn`, which is status only on a `graphql` api (D345). A `saveOn` that did not compile to a
/// matcher is not written.
pub fn save_on(source: &Source<'_>, node: Option<&Node>, success: StatusPattern) -> (Matcher, bool) {
    let written = node.and_then(|node| match source.piece(node) {
        Some(Piece::Matcher(matcher)) => Some(matcher.clone()),
        _ => None,
    });
    written.map_or_else(|| (Matcher::Status(vec![success]), false), |matcher| (matcher, true))
}
