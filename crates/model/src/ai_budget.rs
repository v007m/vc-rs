//! `ai.budget` (D1246, D1372): how much judging a run may do before its model scores are
//! `unknown`, and how many simulated-user calls its conversations may make.

use serde::{Deserialize, Serialize};

/// The run's judge budget: every call a model score books counts against `calls`, and each
/// call's cost against `cost`. `users` is the simulated users' own pool.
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
    #[serde(default)]
    pub users: UserBudget,
}

impl AiBudget {
    /// The calls a run makes when the config sets no `ai.budget.calls`.
    pub const DEFAULT_CALLS: u32 = 1000;
}

impl Default for AiBudget {
    fn default() -> Self {
        Self { cost: None, calls: Self::DEFAULT_CALLS, users: UserBudget::default() }
    }
}

/// `ai.budget.users` (D1372): every simulated-user turn a conversation books counts against
/// `calls`, and each call's cost against `cost`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct UserBudget {
    /// `cost`: the most the run's simulated users may cost, in picodollars; `None` sets no limit.
    pub cost: Option<u64>,
    /// `calls`: the most simulated-user calls a run makes.
    pub calls: u32,
}

impl UserBudget {
    /// The calls a run's simulated users make when the config sets no `ai.budget.users.calls`.
    pub const DEFAULT_CALLS: u32 = 2000;
}

impl Default for UserBudget {
    fn default() -> Self {
        Self { cost: None, calls: Self::DEFAULT_CALLS }
    }
}

#[cfg(test)]
mod tests {
    use super::{AiBudget, UserBudget};

    #[test]
    fn a_run_makes_at_most_a_thousand_calls_and_spends_without_limit_by_default() {
        let users = UserBudget { cost: None, calls: 2000 };
        assert_eq!(AiBudget::default(), AiBudget { cost: None, calls: 1000, users });
    }
}
