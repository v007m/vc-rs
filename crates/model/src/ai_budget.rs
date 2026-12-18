//! `ai.budget` (D1246, D1372, D1465): how much judging a run may do before its model scores are
//! `unknown`, how many simulated-user calls its conversations may make, and how many rewrites its
//! `paraphrase` pipes may ask for.

use serde::{Deserialize, Serialize};

/// The run's judge budget: every call a model score books counts against `calls`, and each
/// call's cost against `cost`. `users` and `paraphrase` are pools of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct AiBudget {
    /// `cost`: the most the run's judge calls may cost, in picodollars; `None` sets no limit.
    pub cost: Option<u64>,
    /// `calls`: the most judge and embedding calls a run makes.
    pub calls: u32,
    /// `users`: the simulated users' budget, apart from the judges' (D1372).
    #[serde(default = "PoolBudget::users")]
    pub users: PoolBudget,
    /// `paraphrase`: the `paraphrase` pipes' budget, apart from the judges' (D1465).
    #[serde(default = "PoolBudget::paraphrase")]
    pub paraphrase: PoolBudget,
}

impl AiBudget {
    /// The calls a run makes when the config sets no `ai.budget.calls`.
    pub const DEFAULT_CALLS: u32 = 1000;
}

impl Default for AiBudget {
    fn default() -> Self {
        Self {
            cost: None,
            calls: Self::DEFAULT_CALLS,
            users: PoolBudget::users(),
            paraphrase: PoolBudget::paraphrase(),
        }
    }
}

/// A pool of its own under `ai.budget` (`users`, `paraphrase`): every call booked counts against
/// `calls`, and each call's cost against `cost`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct PoolBudget {
    /// `cost`: the most the pool's calls may cost, in picodollars; `None` sets no limit.
    pub cost: Option<u64>,
    /// `calls`: the most calls a run books from the pool.
    pub calls: u32,
}

impl PoolBudget {
    /// The calls a run's simulated users make when the config sets no `ai.budget.users.calls`.
    pub const USER_CALLS: u32 = 2000;

    /// The rewrites a run asks for when the config sets no `ai.budget.paraphrase.calls`.
    pub const PARAPHRASE_CALLS: u32 = 1000;

    /// `ai.budget.users` when the config leaves it out.
    #[must_use]
    pub const fn users() -> Self {
        Self { cost: None, calls: Self::USER_CALLS }
    }

    /// `ai.budget.paraphrase` when the config leaves it out.
    #[must_use]
    pub const fn paraphrase() -> Self {
        Self { cost: None, calls: Self::PARAPHRASE_CALLS }
    }
}

#[cfg(test)]
mod tests {
    use super::{AiBudget, PoolBudget};

    #[test]
    fn a_run_makes_at_most_a_thousand_calls_and_spends_without_limit_by_default() {
        let users = PoolBudget { cost: None, calls: 2000 };
        let paraphrase = PoolBudget { cost: None, calls: 1000 };
        assert_eq!(AiBudget::default(), AiBudget { cost: None, calls: 1000, users, paraphrase });
    }

    #[test]
    fn a_budget_stored_before_the_pools_reads_their_defaults() {
        let budget: AiBudget = serde_json::from_str(r#"{"cost": null, "calls": 5}"#).unwrap();
        assert_eq!((budget.users.calls, budget.paraphrase.calls), (2000, 1000));
    }
}
