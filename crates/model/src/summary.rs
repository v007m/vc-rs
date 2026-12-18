//! A test's `summary` (D1153, D1300): run-level reducers per score label, the cost and latency
//! metrics, and the settings they share. Everything is measured; a key written as an ordering
//! matcher gates (D1301).

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::{Matcher, SourceSpan, TestId};

/// What a gate's number is, for its unit checks: a share takes `0.9` or `90%`, a plain number
/// no unit, a latency a duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum GateUnit {
    /// From 0 to 1, or a percentage.
    Share,
    /// A number without a unit.
    Plain,
    /// A duration.
    Duration,
}

/// A reducer of one score label's samples (D1301–D1312).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum Reducer {
    /// `passRate`: the share of passing samples, rows weighted equally.
    PassRate,
    /// `mean`: the mean score value.
    Mean,
    /// `passAny`: pass@k (D1307).
    PassAny,
    /// `passAll`: pass^k (D1307).
    PassAll,
    /// `gap`: the largest difference between `groupBy` groups (D1308).
    Gap,
    /// `entropy`: the mean within-unit entropy of the categories, in bits (D1309).
    Entropy,
    /// `distribution.distance`: the total variation to the reference shares (D1309).
    Distance,
    /// `diff`: the paired difference against the baseline (D1310).
    Diff,
    /// `excluded`: the share of unknown, error and missing samples (D1303).
    Excluded,
    /// `tpr`: the judge's agreement on human-pass rows (D1312).
    Tpr,
    /// `tnr`: the judge's agreement on human-fail rows (D1312).
    Tnr,
    /// `kappa`: Cohen's κ against the human labels (D1312).
    Kappa,
    /// `worstGroup`: the lowest `groupBy` group mean, with that group's interval (D1454).
    WorstGroup,
}

impl Reducer {
    /// Every reducer, in the order the tables list them.
    pub const ALL: [Self; 13] = [
        Self::PassRate,
        Self::Mean,
        Self::PassAny,
        Self::PassAll,
        Self::Gap,
        Self::Entropy,
        Self::Distance,
        Self::Diff,
        Self::Excluded,
        Self::Tpr,
        Self::Tnr,
        Self::Kappa,
        Self::WorstGroup,
    ];

    /// The key it is written as: `passRate`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::PassRate => "passRate",
            Self::Mean => "mean",
            Self::PassAny => "passAny",
            Self::PassAll => "passAll",
            Self::Gap => "gap",
            Self::Entropy => "entropy",
            Self::Distance => "distance",
            Self::Diff => "diff",
            Self::Excluded => "excluded",
            Self::Tpr => "tpr",
            Self::Tnr => "tnr",
            Self::Kappa => "kappa",
            Self::WorstGroup => "worstGroup",
        }
    }

    /// The reducer written as `key`.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reducer| reducer.key() == key)
    }

    /// What its gate's number is: a share for the rates, else a plain number.
    #[must_use]
    pub const fn unit(self) -> GateUnit {
        match self {
            Self::PassRate | Self::PassAny | Self::PassAll | Self::Excluded | Self::Tpr | Self::Tnr => GateUnit::Share,
            _ => GateUnit::Plain,
        }
    }
}

/// A run-level metric over a test's calls (D1313).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum SummaryMetric {
    /// `cost`: the total `response.ai.cost`, in USD.
    Cost,
    /// `p50` call latency.
    P50,
    /// `p90` call latency.
    P90,
    /// `p95` call latency.
    P95,
    /// `p99` call latency.
    P99,
    /// `max` call latency.
    Max,
    /// `firstTokenP50`.
    FirstTokenP50,
    /// `firstTokenP95`.
    FirstTokenP95,
    /// `firstTokenP99`.
    FirstTokenP99,
    /// `perTokenP95`.
    PerTokenP95,
}

impl SummaryMetric {
    /// Every metric, in the order the tables list them.
    pub const ALL: [Self; 10] = [
        Self::Cost,
        Self::P50,
        Self::P90,
        Self::P95,
        Self::P99,
        Self::Max,
        Self::FirstTokenP50,
        Self::FirstTokenP95,
        Self::FirstTokenP99,
        Self::PerTokenP95,
    ];

    /// The key it is written as: `firstTokenP95`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Cost => "cost",
            Self::P50 => "p50",
            Self::P90 => "p90",
            Self::P95 => "p95",
            Self::P99 => "p99",
            Self::Max => "max",
            Self::FirstTokenP50 => "firstTokenP50",
            Self::FirstTokenP95 => "firstTokenP95",
            Self::FirstTokenP99 => "firstTokenP99",
            Self::PerTokenP95 => "perTokenP95",
        }
    }

    /// The metric written as `key`.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|metric| metric.key() == key)
    }

    /// What its gate's number is: USD for `cost`, else a duration.
    #[must_use]
    pub const fn unit(self) -> GateUnit {
        if matches!(self, Self::Cost) { GateUnit::Plain } else { GateUnit::Duration }
    }
}

/// `ci`: the confidence level a gate judges the interval's bound at (D1305).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum CiLevel {
    /// 80%.
    Ci80,
    /// 90%.
    Ci90,
    /// 95%, the level intervals are shown at when `ci` is not written.
    Ci95,
    /// 99%.
    Ci99,
}

impl CiLevel {
    /// Every level.
    pub const ALL: [Self; 4] = [Self::Ci80, Self::Ci90, Self::Ci95, Self::Ci99];

    /// The level as written: `95`.
    #[must_use]
    pub const fn percent(self) -> u32 {
        match self {
            Self::Ci80 => 80,
            Self::Ci90 => 90,
            Self::Ci95 => 95,
            Self::Ci99 => 99,
        }
    }

    /// The level written as `percent`.
    #[must_use]
    pub fn from_percent(percent: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.percent() == percent)
    }
}

/// `distribution`: the category shares, and their reference (D1309). Its `distance` gate is in
/// the entry's gates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Distribution {
    /// `reference`: each category's expected share, summing to 1; empty when not written.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub reference: IndexMap<String, Number>,
}

/// One entry under `summary.scores.<label>`, or `summary.overall` (D1301).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct SummaryEntry {
    /// The reducers written as ordering matchers: each gates.
    pub gates: IndexMap<Reducer, Matcher>,
    /// `passAny` and `passAll` written as a whole number: measured with that k.
    pub measured: Vec<Reducer>,
    /// `ci`: gates judge the interval's bound at this level; the point when `None`.
    pub ci: Option<CiLevel>,
    /// `k` of pass@k and pass^k; the samples per row when `None`.
    pub k: Option<u32>,
    /// `groupBy`: the example column whose values group the rows.
    pub group_by: Option<String>,
    /// `groupBaseline`: the group `gap` is measured against.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub group_baseline: Option<Value>,
    /// `distribution`.
    pub distribution: Option<Distribution>,
    /// `labels`: the example column of human `pass`/`fail` labels.
    pub labels: Option<String>,
    /// The whole entry.
    pub span: SourceSpan,
}

impl SummaryEntry {
    /// An entry written at `span` that only measures.
    #[must_use]
    pub fn measured(span: SourceSpan) -> Self {
        Self {
            gates: IndexMap::new(),
            measured: Vec::new(),
            ci: None,
            k: None,
            group_by: None,
            group_baseline: None,
            distribution: None,
            labels: None,
            span,
        }
    }
}

/// `baseline`: what `diff` compares against (D1310).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Baseline {
    /// `cell`: the target cell with these matrix vars set to these values.
    Cell(
        #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
        IndexMap<String, Value>,
    ),
    /// `test`: another test with the same examples, paired by row (and cell).
    Test(TestId),
}

/// `summary:` on a test (D1300).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Summary {
    /// `scores`: an entry per `expect.scores` label of the test.
    pub scores: IndexMap<String, SummaryEntry>,
    /// `overall`: the weighted mean of the entries, per instance (D1311).
    pub overall: Option<SummaryEntry>,
    /// The metrics written, each an ordering matcher.
    pub metrics: IndexMap<SummaryMetric, Matcher>,
    /// `cluster`: the example column whose equal values make one cluster (D1306).
    pub cluster: Option<String>,
    /// `baseline`.
    pub baseline: Option<Baseline>,
    /// The whole `summary`, or the test's `matrix` for the summary a matrix implies (D1317).
    pub span: SourceSpan,
}

impl Summary {
    /// A summary written at `span` with nothing in it: it measures every score label (D1317).
    #[must_use]
    pub fn measured(span: SourceSpan) -> Self {
        Self { scores: IndexMap::new(), overall: None, metrics: IndexMap::new(), cluster: None, baseline: None, span }
    }

    /// The test `baseline` names, if it names one.
    #[must_use]
    pub const fn baseline_test(&self) -> Option<TestId> {
        if let Some(Baseline::Test(test)) = self.baseline { Some(test) } else { None }
    }
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
