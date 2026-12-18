//! The reducer registry (D1330): each [`Reducer`] word maps to the function that measures it over
//! one entry's rows in one cell, as a [`Stat`].

use std::collections::BTreeMap;

use serde_json::Number;
use vc_model::{CiLevel, Reducer, Stat, SummaryEntry, SummaryPart, scalar_text};

use super::parts::{group_means, labelled, units};
use super::stats::{self, Estimate, Pair, RowValue, Spread};
use super::table::{Row, Table};

/// A mean of scores lies in [0, 1].
const UNIT: (f64, f64) = (0.0, 1.0);

/// What `diff` pairs the rows with (D1310).
#[derive(Clone, Debug, PartialEq)]
pub enum Against {
    /// The summary has no `baseline`.
    Unset,
    /// This cell is the baseline cell: it shows `baseline` and is never gated.
    Itself,
    /// The baseline test did not run, or ran partially: `diff` is not judged (D1320).
    Missing,
    /// The baseline's rows of the same label.
    Rows(Table),
}

/// One entry's rows in one cell, with what its reducers need.
pub struct EntryCx<'a> {
    /// The rows.
    pub table: &'a Table,
    /// The entry as written.
    pub entry: &'a SummaryEntry,
    /// The level intervals are shown at: `ci`, or 95.
    pub level: CiLevel,
    /// The k of pass@k and pass^k.
    pub k: u32,
    /// Whether the test has example rows.
    pub examples: bool,
    /// What `diff` pairs with.
    pub against: &'a Against,
}

/// What a reducer measured.
#[derive(Clone, Copy, Debug, Default)]
struct Measured {
    estimate: Option<Estimate>,
    k: Option<u32>,
    pairs: Option<u32>,
    r: Option<f64>,
}

impl From<Option<Estimate>> for Measured {
    fn from(estimate: Option<Estimate>) -> Self {
        Self { estimate, ..Self::default() }
    }
}

type ReduceFn = fn(&EntryCx<'_>) -> Measured;

/// pass@k or pass^k of a row with n samples, c passing.
type Estimator = fn(u32, u32, u32) -> Option<f64>;

/// Every reducer and the function that measures it.
const REDUCERS: [(Reducer, ReduceFn); 13] = [
    (Reducer::PassRate, |cx| share(cx, Row::pass_share)),
    (Reducer::Mean, mean),
    (Reducer::PassAny, |cx| pass_k(cx, stats::pass_any)),
    (Reducer::PassAll, |cx| pass_k(cx, stats::pass_all)),
    (Reducer::Gap, gap),
    (Reducer::Entropy, |cx| Measured::from(stats::entropy(&units(cx)).0.map(Estimate::point))),
    (Reducer::Distance, distance),
    (Reducer::Diff, diff),
    (Reducer::Excluded, excluded),
    (Reducer::Tpr, |cx| Measured::from(stats::tpr(&labelled(cx), cx.level))),
    (Reducer::Tnr, |cx| Measured::from(stats::tnr(&labelled(cx), cx.level))),
    (Reducer::Kappa, |cx| Measured::from(stats::kappa(&labelled(cx)).map(Estimate::point))),
    (Reducer::WorstGroup, worst_group),
];

/// `reducer` measured over `cx`; its value is `None` when no data was left.
pub fn measure(reducer: Reducer, cx: &EntryCx<'_>) -> Stat {
    let found = REDUCERS.iter().find(|(entry, _)| *entry == reducer);
    stat(reducer, found.map(|(_, reduce)| reduce(cx)).unwrap_or_default())
}

/// Each `groupBy` group's mean, as reports list them.
pub fn group_parts(cx: &EntryCx<'_>) -> Vec<SummaryPart> {
    let part =
        |group: stats::Group| SummaryPart { name: group.name, stat: stat(Reducer::Mean, Some(group.mean).into()) };
    group_means(cx).into_iter().map(part).collect()
}

/// Each category's share, as reports list them under `distribution`.
pub fn share_parts(cx: &EntryCx<'_>) -> Vec<SummaryPart> {
    let part =
        |(name, share): (String, Estimate)| SummaryPart { name, stat: stat(Reducer::Distance, Some(share).into()) };
    stats::shares(&units(cx), cx.level).into_iter().map(part).collect()
}

/// A mean of rows' shares read by `read`, with a Wilson interval at the effective n.
fn share(cx: &EntryCx<'_>, read: fn(&Row) -> Option<f64>) -> Measured {
    let value = |row: &Row| Some(RowValue { value: read(row)?, cluster: row.cluster, samples: row.valid() });
    let rows: Vec<RowValue> = cx.table.rows.iter().filter_map(value).collect();
    Spread::of(&rows).map(|spread| spread.share_interval(cx.level)).into()
}

fn mean(cx: &EntryCx<'_>) -> Measured {
    let value = |row: &Row| Some(RowValue { value: row.mean()?, cluster: row.cluster, samples: row.valid() });
    let rows: Vec<RowValue> = cx.table.rows.iter().filter_map(value).collect();
    Spread::of(&rows).map(|spread| spread.t_interval(cx.level, UNIT)).into()
}

/// The share of each row's samples left out, over every sample (D1303).
fn excluded(cx: &EntryCx<'_>) -> Measured {
    let value = |row: &Row| {
        let all = row.valid().saturating_add(row.left_out);
        RowValue { value: f64::from(row.left_out) / f64::from(all), cluster: row.cluster, samples: all }
    };
    let rows: Vec<RowValue> = cx.table.rows.iter().map(value).collect();
    Spread::of(&rows).map(|spread| spread.share_interval(cx.level)).into()
}

/// pass@k or pass^k per row with at least k samples, averaged with a Wilson interval whose
/// effective n lies between the clusters and the rows (D1307, D1336).
fn pass_k(cx: &EntryCx<'_>, estimator: Estimator) -> Measured {
    let merged = if cx.examples { None } else { cx.table.merged() };
    let rows: Vec<&Row> = merged.as_ref().map_or_else(|| cx.table.rows.iter().collect(), |row| vec![row]);
    let value = |row: &&Row| {
        Some(RowValue { value: estimator(row.valid(), row.passes, cx.k)?, cluster: row.cluster, samples: 1 })
    };
    let rows: Vec<RowValue> = rows.iter().filter_map(value).collect();
    let estimate = Spread::of(&rows).map(|spread| spread.share_interval(cx.level));
    Measured { k: Some(cx.k), ..estimate.into() }
}

fn gap(cx: &EntryCx<'_>) -> Measured {
    let baseline = cx.entry.group_baseline.as_ref().map(scalar_text);
    stats::gap(&group_means(cx), baseline.as_deref(), cx.level).into()
}

/// The lowest group mean, with that group's t interval (D1454).
fn worst_group(cx: &EntryCx<'_>) -> Measured {
    let lowest = group_means(cx).into_iter().min_by(|a, b| a.mean.value.total_cmp(&b.mean.value));
    lowest.map(|group| group.mean).into()
}

/// The total-variation distance of the category shares to the reference (D1309).
fn distance(cx: &EntryCx<'_>) -> Measured {
    let Some(distribution) = cx.entry.distribution.as_ref().filter(|found| !found.reference.is_empty()) else {
        return Measured::default();
    };
    let reference = distribution.reference.iter().filter_map(|(name, share)| Some((name.clone(), share.as_f64()?)));
    let shares = stats::shares(&units(cx), cx.level).into_iter().map(|(name, share)| (name, share.value));
    let shares: BTreeMap<String, f64> = shares.collect();
    (!shares.is_empty()).then(|| Estimate::point(stats::distance(&shares, &reference.collect()))).into()
}

/// The paired difference of row means against the baseline's same rows (D1310).
fn diff(cx: &EntryCx<'_>) -> Measured {
    let Against::Rows(baseline) = cx.against else { return Measured::default() };
    let means: BTreeMap<u32, f64> = baseline.rows.iter().filter_map(|row| Some((row.key, row.mean()?))).collect();
    let pair = |row: &Row| Some(Pair { target: row.mean()?, baseline: *means.get(&row.key)?, cluster: row.cluster });
    let pairs: Vec<Pair> = cx.table.rows.iter().filter_map(pair).collect();
    let Some(found) = stats::paired(&pairs, cx.level) else { return Measured::default() };
    Measured { estimate: Some(found.diff), k: None, pairs: Some(found.pairs), r: found.r }
}

/// `measured` as a [`Stat`] of `reducer`, each number finite or left out.
fn stat(reducer: Reducer, measured: Measured) -> Stat {
    let estimate = measured.estimate;
    let number = |read: fn(&Estimate) -> Option<f64>| estimate.as_ref().and_then(read).and_then(Number::from_f64);
    Stat {
        reducer,
        value: number(|estimate| Some(estimate.value)),
        lo: number(|estimate| estimate.lo),
        hi: number(|estimate| estimate.hi),
        se: number(|estimate| estimate.se),
        n_eff: number(|estimate| estimate.n_eff),
        k: measured.k,
        df: estimate.and_then(|estimate| estimate.df),
        pairs: measured.pairs,
        r: measured.r.and_then(Number::from_f64),
    }
}
