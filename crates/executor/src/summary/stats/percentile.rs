//! The run metrics (D1313): nearest-rank percentiles of call timings and an exact cost sum.

use std::time::Duration;

/// The nearest-rank percentile of `values`: x(⌈p·n⌉) of the sorted values, with `percent` = 100p
/// (Hyndman and Fan 1996, type 1); 100 is the maximum. `None` when there are no values.
pub fn nearest_rank(values: &[Duration], percent: u32) -> Option<Duration> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.get(rank(sorted.len(), percent)?).copied()
}

/// The nearest-rank percentiles of `values` at each of `percents`, sorting once; `None` when
/// there are no values. A load run's score values read them (D1393).
pub fn nearest_ranks<const N: usize>(values: &[f64], percents: [u32; N]) -> Option<[f64; N]> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    let picked = percents.map(|percent| rank(sorted.len(), percent).and_then(|at| sorted.get(at).copied()));
    picked.iter().all(Option::is_some).then(|| picked.map(Option::unwrap_or_default))
}

/// The index of the nearest rank ⌈p·n⌉ among `count` sorted values; `None` when there are none.
fn rank(count: usize, percent: u32) -> Option<usize> {
    let count = u64::try_from(count).ok().filter(|&count| count > 0)?;
    let rank = (u64::from(percent.min(100)) * count).div_ceil(100).max(1);
    usize::try_from(rank - 1).ok()
}

/// The sum of `costs` in picodollars, saturating rather than wrapping.
pub fn total(costs: impl IntoIterator<Item = u64>) -> u64 {
    costs.into_iter().fold(0, u64::saturating_add)
}

#[cfg(test)]
#[path = "percentile_tests.rs"]
mod tests;
