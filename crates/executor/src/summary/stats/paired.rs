//! The paired difference against a baseline (D1310): per row the target's mean less the
//! baseline's, with a t interval (clustered when set) and Pearson's r between the two sides.

use vc_model::CiLevel;

use super::interval::Estimate;
use super::rows::{RowValue, Spread};

/// One row in both the target and the baseline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    /// The target's row mean.
    pub target: f64,
    /// The baseline's row mean.
    pub baseline: f64,
    /// The row's cluster.
    pub cluster: u32,
}

/// The mean paired difference, the pairs it rests on, and how the two sides correlate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paired {
    /// d̄ with its t interval within [−1, 1].
    pub diff: Estimate,
    /// The pairs, P.
    pub pairs: u32,
    /// Pearson's r between the target's and the baseline's row means; `None` when either side
    /// does not vary.
    pub r: Option<f64>,
}

/// The paired difference over `pairs` at `level` (Miller 2024: the SE of the paired differences);
/// `None` with no pairs.
pub fn paired(pairs: &[Pair], level: CiLevel) -> Option<Paired> {
    let rows: Vec<RowValue> = pairs
        .iter()
        .map(|pair| RowValue { value: pair.target - pair.baseline, cluster: pair.cluster, samples: 1 })
        .collect();
    let spread = Spread::of(&rows)?;
    Some(Paired { diff: spread.t_interval(level, (-1.0, 1.0)), pairs: spread.rows, r: pearson(pairs) })
}

/// Pearson's r of the pairs' two sides.
fn pearson(pairs: &[Pair]) -> Option<f64> {
    let count = f64::from(u32::try_from(pairs.len()).ok()?);
    let mean = |side: fn(&Pair) -> f64| pairs.iter().map(side).sum::<f64>() / count;
    let (target, baseline) = (mean(|pair| pair.target), mean(|pair| pair.baseline));
    let (mut cross, mut target_sq, mut baseline_sq) = (0.0, 0.0, 0.0);
    for pair in pairs {
        let (dt, db) = (pair.target - target, pair.baseline - baseline);
        cross = dt.mul_add(db, cross);
        target_sq = dt.mul_add(dt, target_sq);
        baseline_sq = db.mul_add(db, baseline_sq);
    }
    let scale = (target_sq * baseline_sq).sqrt();
    (scale > 0.0).then(|| cross / scale)
}

#[cfg(test)]
#[path = "paired_tests.rs"]
mod tests;
