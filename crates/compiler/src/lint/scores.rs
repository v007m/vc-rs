//! V4024: an `expect.scores` entry with a `threshold` beside a literal `weight: 0`. Such an entry
//! is measured only and never fails its call, so the threshold gates nothing (D1151, D1195).
//! Either key may be the one meant, so there is no fix.

use vc_diagnostics::{Code, Diagnostic};
use vc_parser::{Entry, Node};

use super::{Lint, LintCx};
use crate::link;

/// Reports each `threshold` an entry's `weight: 0` keeps from gating.
pub struct IdleThresholds;

impl Lint for IdleThresholds {
    fn code(&self) -> Code {
        Code::V4024
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let entries = cx.project.sources.iter().flat_map(link::score_entries);
        entries.filter_map(|entry| idle(&entry.value)).collect()
    }
}

/// V4024 at `node`'s `threshold` when its `weight` is a literal 0.
fn idle(node: &Node) -> Option<Diagnostic> {
    let threshold: &Entry = node.entry("threshold")?;
    let weight = node.get("weight").filter(|weight| zero(weight))?;
    let diagnostic = Diagnostic::new(Code::V4024, threshold.key_span, "`threshold` beside `weight: 0` gates nothing")
        .label("never fails the call")
        .secondary(weight.span, "measured only");
    Some(diagnostic.help("remove `weight: 0` to gate, or `threshold` to measure only"))
}

fn zero(node: &Node) -> bool {
    node.as_scalar().and_then(|scalar| scalar.text.parse::<f64>().ok()) == Some(0.0)
}

#[cfg(test)]
#[path = "scores_tests.rs"]
mod tests;
