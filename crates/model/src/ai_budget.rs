//! `ai.budget` (D1246): how much judging a run may do before its model scores are `unknown`.

use serde::{Deserialize, Serialize};

/// The run's judge budget: every call a model score books counts against `calls`, and each
/// call's cost against `cost`.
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
}

impl AiBudget {
    /// The calls a run makes when the config sets no `ai.budget.calls`.
    pub const DEFAULT_CALLS: u32 = 1000;
}

impl Default for AiBudget {
    fn default() -> Self {
        Self { cost: None, calls: Self::DEFAULT_CALLS }
    }
}

#[cfg(test)]
mod tests {
    use super::AiBudget;

    #[test]
    fn a_run_makes_at_most_a_thousand_calls_and_spends_without_limit_by_default() {
        assert_eq!(AiBudget::default(), AiBudget { cost: None, calls: 1000 });
    }
}
