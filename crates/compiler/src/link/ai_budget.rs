//! The config's `ai.budget` (D1246): how much judging a run may do. `calls` is a whole number
//! the shape checks; `cost` is a number of USD of at least 0, read exactly into picodollars, and
//! any other `cost` is V2302.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{AiBudget, micros};
use vc_parser::{Node, ScalarKind};

use super::project::Project;

/// Picodollars in a micro-USD.
const PICOS_PER_MICRO: u64 = 1_000_000;

/// V2302 at the config's `ai.budget.cost` when it is not a number of at least 0.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    let cost = project.config().and_then(|config| budget(config.root)).and_then(|budget| budget.get("cost"));
    if let Some(node) = cost.filter(|node| usd(node).is_none()) {
        let message = "`ai.budget.cost` takes a number of USD".to_owned();
        let help = "write a number of at least 0, such as `cost: 5` for $5 a run";
        diagnostics.push(Diagnostic::new(Code::V2302, node.span, message).label("not a cost").help(help));
    }
    diagnostics
}

/// The budget the config's `root` writes, the default for each key it leaves out; a `cost`
/// that does not read sets no limit, as [`check`] reports it.
pub fn read(root: &Node) -> AiBudget {
    let Some(budget) = budget(root) else { return AiBudget::default() };
    let calls = budget.get("calls").and_then(|node| node.as_scalar()?.text.parse().ok());
    AiBudget { cost: budget.get("cost").and_then(usd), calls: calls.unwrap_or(AiBudget::DEFAULT_CALLS) }
}

fn budget(root: &Node) -> Option<&Node> {
    root.get("ai")?.get("budget")
}

/// `node`, a written number of USD, in picodollars.
fn usd(node: &Node) -> Option<u64> {
    let scalar = node.as_scalar().filter(|scalar| matches!(scalar.kind, ScalarKind::Int | ScalarKind::Float))?;
    micros(&scalar.text)?.checked_mul(PICOS_PER_MICRO)
}

#[cfg(test)]
#[path = "ai_budget_tests.rs"]
mod tests;
