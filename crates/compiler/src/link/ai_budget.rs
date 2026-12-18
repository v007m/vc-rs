//! The config's `ai.budget` (D1246): how much judging a run may do, and `ai.budget.users`
//! (D1372), how much its simulated users may say. `calls` is a whole number the shape checks;
//! `cost` is a number of USD of at least 0, read exactly into picodollars, and any other `cost`
//! is V2302.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{AiBudget, UserBudget, micros};
use vc_parser::{Node, ScalarKind};

use super::project::Project;

/// Picodollars in a micro-USD.
const PICOS_PER_MICRO: u64 = 1_000_000;

/// V2302 at the config's `ai.budget.cost` and `ai.budget.users.cost` when either is not a
/// number of at least 0.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    let Some(budget) = project.config().and_then(|config| budget(config.root)) else { return diagnostics };
    let users = budget.get("users").and_then(|users| users.get("cost")).map(|cost| (cost, "ai.budget.users.cost"));
    let costs = budget.get("cost").map(|cost| (cost, "ai.budget.cost")).into_iter().chain(users);
    for (node, key) in costs.filter(|(node, _)| usd(node).is_none()) {
        let message = format!("`{key}` takes a number of USD");
        let help = "write a number of at least 0, such as `cost: 5` for $5 a run";
        diagnostics.push(Diagnostic::new(Code::V2302, node.span, message).label("not a cost").help(help));
    }
    diagnostics
}

/// The budget the config's `root` writes, the default for each key it leaves out; a `cost`
/// that does not read sets no limit, as [`check`] reports it.
pub fn read(root: &Node) -> AiBudget {
    let Some(budget) = budget(root) else { return AiBudget::default() };
    let users = budget.get("users").map_or_else(UserBudget::default, |users| UserBudget {
        cost: users.get("cost").and_then(usd),
        calls: calls(users).unwrap_or(UserBudget::DEFAULT_CALLS),
    });
    AiBudget { cost: budget.get("cost").and_then(usd), calls: calls(budget).unwrap_or(AiBudget::DEFAULT_CALLS), users }
}

fn budget(root: &Node) -> Option<&Node> {
    root.get("ai")?.get("budget")
}

/// The `calls` `node` writes.
fn calls(node: &Node) -> Option<u32> {
    node.get("calls")?.as_scalar()?.text.parse().ok()
}

/// `node`, a written number of USD, in picodollars.
fn usd(node: &Node) -> Option<u64> {
    let scalar = node.as_scalar().filter(|scalar| matches!(scalar.kind, ScalarKind::Int | ScalarKind::Float))?;
    micros(&scalar.text)?.checked_mul(PICOS_PER_MICRO)
}

#[cfg(test)]
#[path = "ai_budget_tests.rs"]
mod tests;
