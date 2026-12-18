//! Rows and their spread (D1302, D1306): each row weighs equally; the variance of their mean is
//! clustered (CR1), and rows that are each their own cluster give the plain formula.

use std::collections::BTreeMap;

use vc_model::CiLevel;

use super::interval::{Estimate, n_eff, wilson};
use super::quantile;

/// One row's value: the mean of its samples, its pass share, or a pair's difference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowValue {
    /// The value.
    pub value: f64,
    /// The cluster it belongs to; a row alone in its cluster is an independent unit.
    pub cluster: u32,
    /// The samples it rests on.
    pub samples: u32,
}

/// The rows' mean and the clustered sum of squares around it, S: over each cluster, the square
/// of the sum of its rows' deviations from the mean, summed in cluster order, so the same rows
/// give the same bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// The mean of the rows, each weighing equally.
    pub mean: f64,
    /// The rows, N′.
    pub rows: u32,
    /// The clusters, C: the independent units.
    pub clusters: u32,
    /// The samples under every row, M.
    pub samples: u32,
    sum_sq: f64,
}

impl Spread {
    /// The spread of `rows`; `None` when there are none.
    pub fn of(rows: &[RowValue]) -> Option<Self> {
        let count = u32::try_from(rows.len()).ok().filter(|&count| count > 0)?;
        let mean = rows.iter().map(|row| row.value).sum::<f64>() / f64::from(count);
        let mut deviations: BTreeMap<u32, f64> = BTreeMap::new();
        for row in rows {
            *deviations.entry(row.cluster).or_default() += row.value - mean;
        }
        let sum_sq = deviations.values().map(|sum| sum * sum).sum();
        let clusters = u32::try_from(deviations.len()).unwrap_or(u32::MAX);
        let samples = rows.iter().map(|row| row.samples).fold(0, u32::saturating_add);
        Some(Self { mean, rows: count, clusters, samples, sum_sq })
    }

    /// The mean with its Student t interval at `level` within `range`: the CR1 standard error
    /// √((C/(C−1)) · S/N′²) with df = C − 1 (Cameron and Miller 2015). Fewer than 2 clusters
    /// give no interval.
    pub fn t_interval(&self, level: CiLevel, (low, high): (f64, f64)) -> Estimate {
        let point = Estimate::point(self.mean);
        let df = self.clusters.saturating_sub(1);
        let Some(t) = quantile::t(level, df) else { return point };
        let (clusters, rows) = (f64::from(self.clusters), f64::from(self.rows));
        let se = (clusters / (clusters - 1.0) * self.sum_sq / (rows * rows)).sqrt();
        let lo = t.mul_add(-se, self.mean).max(low).min(high);
        let hi = t.mul_add(se, self.mean).max(low).min(high);
        Estimate { lo: Some(lo), hi: Some(hi), se: Some(se), df: Some(df), ..point }
    }

    /// The mean of shares with its Wilson interval at `level`, at the effective sample size of
    /// the clustered variance S/N′², between C and M. Fewer than 2 clusters give no interval.
    pub fn share_interval(&self, level: CiLevel) -> Estimate {
        let point = Estimate::point(self.mean);
        if self.clusters < 2 {
            return point;
        }
        let rows = f64::from(self.rows);
        let bounds = (f64::from(self.clusters), f64::from(self.samples));
        let n = n_eff(self.mean, self.sum_sq / (rows * rows), bounds);
        let (lo, hi) = wilson(self.mean, n, quantile::z(level));
        let se = (self.mean * (1.0 - self.mean) / n).sqrt();
        Estimate { lo: Some(lo), hi: Some(hi), se: Some(se), n_eff: Some(n), ..point }
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
