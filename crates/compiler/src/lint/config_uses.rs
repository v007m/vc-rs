//! Where the config repeats a test ID or a tag as text: an alert's `tags` and a schedule's
//! `selectors`. A certain rename of the test ID or the tag edits them too (D970).

use vc_diagnostics::TextEdit;
use vc_parser::Node;

use super::item_ids::respelled;
use crate::link::{self, Source};

/// The tag flags a selector may write before the tag: `-t smoke`, `--tag smoke`, `--tag=smoke`.
const TAG_FLAGS: [&str; 3] = ["-t ", "--tag ", "--tag="];

/// The edits that write the tag `to` where the config writes `from`: in `alerts[].tags`, and in a
/// schedule selector that is exactly a tag flag and the tag.
pub fn tag_edits(config: &Source<'_>, from: &str, to: &str) -> Vec<TextEdit> {
    let alerts = link::list(config.root, "alerts");
    let tags = alerts.iter().flat_map(|alert| link::one_or_more(alert, "tags"));
    let mut edits: Vec<TextEdit> =
        tags.filter(|tag| tag.as_str() == Some(from)).map(|tag| respelled(config, tag, to)).collect();
    for node in selectors(config.root) {
        let Some(text) = node.as_str() else { continue };
        let flag = TAG_FLAGS.iter().find(|flag| text.strip_prefix(**flag) == Some(from));
        edits.extend(flag.map(|flag| respelled(config, node, &format!("{flag}{to}"))));
    }
    edits
}

/// The edits that write the full test ID `to` where a schedule selector is exactly `from`.
pub fn id_edits(config: &Source<'_>, from: &str, to: &str) -> Vec<TextEdit> {
    let found = selectors(config.root).into_iter().filter(|node| node.as_str() == Some(from));
    found.map(|node| respelled(config, node, to)).collect()
}

fn selectors(root: &Node) -> Vec<&Node> {
    link::schedules(root).iter().flat_map(|schedule| link::one_or_more(schedule, "selectors")).collect()
}
