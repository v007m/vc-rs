//! The config's `ai.budget` (D1246): how much judging a run may do, `ai.budget.users` (D1372),
//! how much its simulated users may say, and `ai.budget.paraphrase` (D1465), how many rewrites
//! its `paraphrase` pipes may ask for. `calls` is a whole number the shape checks;
//! `cost` is a number of USD of at least 0, read exactly into picodollars, and any other `cost`
//! is V2302.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{AiBudget, PoolBudget, micros};
use vc_parser::{Node, ScalarKind};

use super::project::Project;

/// Picodollars in a micro-USD.
const PICOS_PER_MICRO: u64 = 1_000_000;

/// V2302 at the config's `ai.budget.cost`, `ai.budget.users.cost` and
/// `ai.budget.paraphrase.cost` when one is not a number of at least 0.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    let Some(budget) = project.config().and_then(|config| budget(config.root)) else { return diagnostics };
    let pool = |key: &'static str, path: &'static str| budget.get(key)?.get("cost").map(|cost| (cost, path));
    let pools = [pool("users", "ai.budget.users.cost"), pool("paraphrase", "ai.budget.paraphrase.cost")];
    let costs = budget.get("cost").map(|cost| (cost, "ai.budget.cost")).into_iter().chain(pools.into_iter().flatten());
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
    let users = pool(budget.get("users"), PoolBudget::users());
    let paraphrase = pool(budget.get("paraphrase"), PoolBudget::paraphrase());
    let calls = calls(budget).unwrap_or(AiBudget::DEFAULT_CALLS);
    AiBudget { cost: budget.get("cost").and_then(usd), calls, users, paraphrase }
}

/// A pool `node` writes, `default`'s value for each key it leaves out.
fn pool(node: Option<&Node>, default: PoolBudget) -> PoolBudget {
    node.map_or(default, |node| PoolBudget {
        cost: node.get("cost").and_then(usd),
        calls: calls(node).unwrap_or(default.calls),
    })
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
