//! What a test's summary came to (D1318–D1320, D1323): per cell, each entry's counts and
//! statistics, each metric, and each gate's verdict. Every number is a finite [`Number`], so an
//! event that carries one stays `Eq`.

use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::{Failure, Reducer, SummaryMetric, TestId};

/// How a summary ended (D1319).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum SummaryStatus {
    /// Every gate held.
    Passed,
    /// A gate failed or could not be computed: the run fails.
    Failed,
    /// It failed under `allowFailure` (D248): the run does not.
    AllowedFailure,
    /// Not every planned instance ran, so no gate was judged (D1320).
    Partial,
}

impl SummaryStatus {
    /// The word reports show: `passed`, `failed`, `allowedFailure` or `partial`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::AllowedFailure => "allowedFailure",
            Self::Partial => "partial",
        }
    }
}

/// How one gate went (D1303, D1305).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum GateVerdict {
    /// It held.
    Pass,
    /// It did not (V5150).
    Fail,
    /// Only unknown samples were left: it holds (V5152, D1247).
    Unknown,
    /// It could not be computed (V5151): it fails.
    Error,
    /// The summary is partial, or its baseline is: not judged (D1320).
    NotJudged,
}

/// Which number a gate judged (D1305).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum Judged {
    /// The point estimate: no `ci`.
    Point,
    /// The interval's lower end: `$gt` or `$gte` with `ci`.
    Lower,
    /// The interval's upper end: `$lt` or `$lte` with `ci`.
    Upper,
}

/// How many of an entry's samples counted, and why the others did not (D1303).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct SampleCounts {
    /// Rows with at least one valid sample.
    pub rows: u32,
    /// Valid samples: passed or failed with a value.
    pub samples: u32,
    /// Samples whose scorer could not tell.
    pub unknown: u32,
    /// Samples whose scorer could not score.
    pub error: u32,
    /// Instances that ran without scoring the label.
    pub missing: u32,
    /// Rows dropped as shorter than k (pass@k, pass^k).
    pub short: u32,
    /// Rows whose human label is not `pass` or `fail` (agreement).
    pub unlabelled: u32,
    /// The clusters the rows with a valid sample fall in, when `cluster` is set (D1306, D1346).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clusters: Option<u32>,
    /// The rows with a valid sample in no group, left out of the groups, when `groupBy` is set
    /// (D1453).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ungrouped: Option<u32>,
    /// The rows in two groups or more, when `groupBy: tag:<ns>` is set (D1453).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlapping: Option<u32>,
}

/// One reducer's value, with its interval when it has one (D1304).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Stat {
    /// The reducer.
    pub reducer: Reducer,
    /// Its point estimate; `None` when no data was left.
    pub value: Option<Number>,
    /// The interval's lower end.
    pub lo: Option<Number>,
    /// The interval's upper end.
    pub hi: Option<Number>,
    /// The standard error.
    pub se: Option<Number>,
    /// The effective sample size of a share's interval.
    pub n_eff: Option<Number>,
    /// The k of pass@k and pass^k.
    pub k: Option<u32>,
    /// The degrees of freedom of a t interval.
    pub df: Option<u32>,
    /// The pairs `diff` rests on, P (D1310).
    pub pairs: Option<u32>,
    /// Pearson's r between the target's and the baseline's row means, for `diff` (D1310).
    pub r: Option<Number>,
}

/// A reducer's value within one `groupBy` group, or one category's share.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct SummaryPart {
    /// The group's column value, or the category, as text; the redactor masks it.
    pub name: String,
    /// Its value.
    pub stat: Stat,
}

/// One entry's results in one cell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct EntrySummary {
    /// The score label, or `overall`.
    pub label: String,
    /// What counted.
    pub counts: SampleCounts,
    /// Each reducer measured.
    pub stats: Vec<Stat>,
    /// Each `groupBy` group's mean.
    pub groups: Vec<SummaryPart>,
    /// Each category's share, for `distribution`.
    pub shares: Vec<SummaryPart>,
}

impl EntrySummary {
    /// The group `worstGroup` names (D1454): the one with the lowest mean, the first of equal ones.
    #[must_use]
    pub fn worst_group(&self) -> Option<&SummaryPart> {
        let mean = |part: &SummaryPart| part.stat.value.as_ref().and_then(Number::as_f64);
        let means = self.groups.iter().filter_map(|part| Some((part, mean(part)?)));
        means.min_by(|(_, a), (_, b)| a.total_cmp(b)).map(|(part, _)| part)
    }
}

/// One metric in one cell (D1313).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct MetricSummary {
    /// The metric.
    pub metric: SummaryMetric,
    /// USD for `cost`, milliseconds for a latency; `None` when no call had a value.
    pub value: Option<Number>,
    /// The calls with a value.
    pub calls: u32,
    /// Every call counted.
    pub of: u32,
}

/// One gate and how it went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Gate {
    /// Where it is written: `scores.grounded.passRate`, `overall.mean` or `p95`.
    pub target: String,
    /// The matcher as written, as JSON: `{"$gte": 0.9}`.
    pub expected: Value,
    /// Which number it judged.
    pub judged: Judged,
    /// That number; `None` when it could not be computed.
    pub actual: Option<Number>,
    /// How it went.
    pub verdict: GateVerdict,
    /// V5150, V5151 or V5152, when it did not simply pass.
    pub code: Option<String>,
}

/// One matrix cell's results; a test without a matrix has one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct CellSummary {
    /// The cell's index; `None` without a matrix.
    pub cell: Option<u32>,
    /// Its label, `model=gpt-6 · temperature=0`; empty without a matrix.
    pub label: String,
    /// Each entry, in written order, then `overall`.
    pub entries: Vec<EntrySummary>,
    /// Each metric written.
    pub metrics: Vec<MetricSummary>,
    /// Each gate.
    pub gates: Vec<Gate>,
}

/// A test's summary, reduced once every planned instance ended (D1318).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct SummaryResult {
    /// The test.
    pub test: TestId,
    /// How it ended.
    pub status: SummaryStatus,
    /// Each cell, in matrix order.
    pub cells: Vec<CellSummary>,
    /// The first failing gate's failure, or why the summary is partial.
    pub failure: Option<Failure>,
    /// The instances the test has.
    pub planned: u32,
    /// The instances that ran and sent samples.
    pub ran: u32,
    /// How the plan narrowed the test, and how many instances it has in all (D1347).
    #[serde(default)]
    pub scope: SummaryScope,
}

/// How a plan took a summarised test's instances (D1320, D1347): picked by `:n`, its matrix
/// cells narrowed by `--var`, and how many instances the test has before either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct SummaryScope {
    /// `:n` picked some of its instances.
    pub picked: bool,
    /// `--var` narrowed its matrix cells.
    pub narrowed: bool,
    /// Its instances before `:n` and `--var`: rows × cells × repeats; 0 when not known.
    pub total: u32,
}

impl SummaryScope {
    /// Whether the plan runs only some of the test's instances, so its gates are not judged.
    #[must_use]
    pub const fn picks_some(self) -> bool {
        self.picked || self.narrowed
    }
}
