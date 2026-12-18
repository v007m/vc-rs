//! The `ai.budget` keys a layer sets (D1246, D1372, D1465): the judges' calls and cost, and the
//! `users` and `paraphrase` pools', each read into [`Settings`] and applied over the config's own.

use std::sync::Arc;

use vc_interfaces::ConfigEntry;
use vc_model::{AiBudget, PoolBudget, Program};

use super::{Settings, whole};

impl Settings {
    /// `program` with the judge, simulated-user and paraphrase budgets' calls and cost these
    /// settings set, each over `ai.budget`'s.
    pub(super) fn apply_budget(&self, program: &mut Arc<Program>) {
        if self.budget_calls.is_some() || self.budget_cost.is_some() {
            let budget = &mut Arc::make_mut(program).config.ai_budget;
            budget.calls = self.budget_calls.unwrap_or(budget.calls);
            budget.cost = self.budget_cost.or(budget.cost);
        }
        pooled(program, (self.users_calls, self.users_cost), |budget| &mut budget.users);
        pooled(program, (self.paraphrase_calls, self.paraphrase_cost), |budget| &mut budget.paraphrase);
    }
}

pub(super) fn budget_calls(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.budget_calls = Some(whole(&entry.value)?);
    Ok(())
}

pub(super) fn budget_cost(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.budget_cost = Some(picodollars(entry)?);
    Ok(())
}

pub(super) fn users_calls(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.users_calls = Some(whole(&entry.value)?);
    Ok(())
}

pub(super) fn users_cost(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.users_cost = Some(picodollars(entry)?);
    Ok(())
}

pub(super) fn paraphrase_calls(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.paraphrase_calls = Some(whole(&entry.value)?);
    Ok(())
}

pub(super) fn paraphrase_cost(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.paraphrase_cost = Some(picodollars(entry)?);
    Ok(())
}

/// The pool of `program`'s `ai.budget` that `pool` picks, with the `calls` and `cost` a layer
/// set, each over the config's own.
fn pooled(
    program: &mut Arc<Program>,
    (calls, cost): (Option<u32>, Option<u64>),
    pool: fn(&mut AiBudget) -> &mut PoolBudget,
) {
    if calls.is_none() && cost.is_none() {
        return;
    }
    let pool = pool(&mut Arc::make_mut(program).config.ai_budget);
    pool.calls = calls.unwrap_or(pool.calls);
    pool.cost = cost.or(pool.cost);
}

/// A number of USD, read exactly into picodollars.
fn picodollars(entry: &ConfigEntry) -> Result<u64, String> {
    let picodollars = vc_model::micros(entry.value.trim()).and_then(|micros| micros.checked_mul(1_000_000));
    picodollars.ok_or_else(|| format!("`{}` is not a number of USD", entry.value))
}
