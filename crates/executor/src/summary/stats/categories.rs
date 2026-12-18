//! Categories (D1309): `entropy`, the mean within-unit Shannon entropy, and `distribution`, the
//! mean per-unit share of each category with its total-variation distance to a reference. A unit
//! is a `groupBy` group, else an example row, else the whole test.

use std::collections::{BTreeMap, BTreeSet};

use vc_model::CiLevel;

use super::interval::Estimate;
use super::rows::{RowValue, Spread};

/// One unit's categories, counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unit {
    /// The unit's cluster, for the shares' intervals.
    pub cluster: u32,
    /// How often each category was observed.
    pub counts: BTreeMap<String, u32>,
}

impl Unit {
    fn observed(&self) -> u32 {
        self.counts.values().copied().fold(0, u32::saturating_add)
    }
}

/// The mean over units of the plug-in entropy −Σ p log₂ p, in bits, and how many units were
/// dropped for having fewer than 2 observations. `None` when every unit was dropped.
pub fn entropy(units: &[Unit]) -> (Option<f64>, u32) {
    let kept: Vec<f64> = units.iter().filter(|unit| unit.observed() >= 2).map(bits).collect();
    let dropped = u32::try_from(units.len() - kept.len()).unwrap_or(u32::MAX);
    let count = u32::try_from(kept.len()).ok().filter(|&count| count > 0);
    (count.map(|count| kept.iter().sum::<f64>() / f64::from(count)), dropped)
}

fn bits(unit: &Unit) -> f64 {
    let observed = f64::from(unit.observed());
    let term = |&count: &u32| {
        let share = f64::from(count) / observed;
        if share > 0.0 { share * share.log2() } else { 0.0 }
    };
    0.0 - unit.counts.values().map(term).sum::<f64>()
}

/// Each category's share, the mean over units of its share in the unit (Scherrer et al. 2023),
/// with a Wilson interval at the effective n; in category order.
pub fn shares(units: &[Unit], level: CiLevel) -> Vec<(String, Estimate)> {
    let units: Vec<&Unit> = units.iter().filter(|unit| unit.observed() > 0).collect();
    let categories: BTreeSet<&String> = units.iter().flat_map(|unit| unit.counts.keys()).collect();
    let share = |category: &String| {
        let rows: Vec<RowValue> = units.iter().map(|unit| share_in(unit, category)).collect();
        Some((category.clone(), Spread::of(&rows)?.share_interval(level)))
    };
    categories.into_iter().filter_map(share).collect()
}

fn share_in(unit: &Unit, category: &str) -> RowValue {
    let (count, observed) = (unit.counts.get(category).copied().unwrap_or(0), unit.observed());
    RowValue { value: f64::from(count) / f64::from(observed), cluster: unit.cluster, samples: observed }
}

/// The total-variation distance ½ Σ |share − reference| over the categories of either.
pub fn distance(shares: &BTreeMap<String, f64>, reference: &BTreeMap<String, f64>) -> f64 {
    let categories: BTreeSet<&String> = shares.keys().chain(reference.keys()).collect();
    let side = |map: &BTreeMap<String, f64>, category: &String| map.get(category).copied().unwrap_or(0.0);
    categories.into_iter().map(|category| (side(shares, category) - side(reference, category)).abs()).sum::<f64>() / 2.0
}

#[cfg(test)]
#[path = "categories_tests.rs"]
mod tests;
