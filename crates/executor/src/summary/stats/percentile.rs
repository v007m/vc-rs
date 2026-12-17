//! The run metrics (D1313): nearest-rank percentiles of call timings and an exact cost sum.

use std::time::Duration;

/// The nearest-rank percentile of `values`: x(⌈p·n⌉) of the sorted values, with `percent` = 100p
/// (Hyndman and Fan 1996, type 1); 100 is the maximum. `None` when there are no values.
pub fn nearest_rank(values: &[Duration], percent: u32) -> Option<Duration> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let count = u64::try_from(sorted.len()).ok()?;
    let rank = (u64::from(percent.min(100)) * count).div_ceil(100).max(1);
    sorted.get(usize::try_from(rank - 1).ok()?).copied()
}

/// The sum of `costs` in picodollars, saturating rather than wrapping.
pub fn total(costs: impl IntoIterator<Item = u64>) -> u64 {
    costs.into_iter().fold(0, u64::saturating_add)
}

#[cfg(test)]
#[path = "percentile_tests.rs"]
mod tests;
