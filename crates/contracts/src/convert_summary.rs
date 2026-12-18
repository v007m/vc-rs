//! A test's summary in its wire form (D1323): each cell's entries, statistics, metrics and gates.
//! The test's ID and the summary's failure need the run's names, so the server adds them. A
//! group named for a known tag carries its title, and the run's rollup by tag converts too (D1452).

use serde_json::Number;
use vc_model::{CellSummary, EntrySummary, Gate, GateVerdict, Judged, MetricSummary, SampleCounts, Stat, SummaryPart};

use crate::results::v1 as wire;

impl From<vc_model::SummaryStatus> for wire::SummaryStatus {
    fn from(status: vc_model::SummaryStatus) -> Self {
        match status {
            vc_model::SummaryStatus::Passed => Self::Passed,
            vc_model::SummaryStatus::Failed => Self::Failed,
            vc_model::SummaryStatus::AllowedFailure => Self::AllowedFailure,
            vc_model::SummaryStatus::Partial => Self::Partial,
        }
    }
}

impl From<GateVerdict> for wire::GateVerdict {
    fn from(verdict: GateVerdict) -> Self {
        match verdict {
            GateVerdict::Pass => Self::Pass,
            GateVerdict::Fail => Self::Fail,
            GateVerdict::Unknown => Self::Unknown,
            GateVerdict::Error => Self::Error,
            GateVerdict::NotJudged => Self::NotJudged,
        }
    }
}

impl From<Judged> for wire::GateJudged {
    fn from(judged: Judged) -> Self {
        match judged {
            Judged::Point => Self::Point,
            Judged::Lower => Self::Lower,
            Judged::Upper => Self::Upper,
        }
    }
}

impl From<&CellSummary> for wire::CellSummary {
    fn from(cell: &CellSummary) -> Self {
        Self {
            cell: cell.cell,
            label: cell.label.clone(),
            entries: cell.entries.iter().map(entry).collect(),
            metrics: cell.metrics.iter().map(metric).collect(),
            gates: cell.gates.iter().map(gate).collect(),
        }
    }
}

fn entry(entry: &EntrySummary) -> wire::EntrySummary {
    wire::EntrySummary {
        label: entry.label.clone(),
        counts: Some(counts(entry.counts)),
        stats: entry.stats.iter().map(stat).collect(),
        groups: entry.groups.iter().map(part).collect(),
        shares: entry.shares.iter().map(part).collect(),
    }
}

const fn counts(counts: SampleCounts) -> wire::SampleCounts {
    let SampleCounts { rows, samples, unknown, error, missing, short, unlabelled, clusters, ungrouped, overlapping } =
        counts;
    wire::SampleCounts { rows, samples, unknown, error, missing, short, unlabelled, clusters, ungrouped, overlapping }
}

fn stat(stat: &Stat) -> wire::Stat {
    wire::Stat {
        reducer: stat.reducer.key().to_owned(),
        value: float(stat.value.as_ref()),
        lo: float(stat.lo.as_ref()),
        hi: float(stat.hi.as_ref()),
        se: float(stat.se.as_ref()),
        n_eff: float(stat.n_eff.as_ref()),
        k: stat.k,
        df: stat.df,
        pairs: stat.pairs,
        r: float(stat.r.as_ref()),
    }
}

fn part(part: &SummaryPart) -> wire::SummaryPart {
    let title = vc_model::tag_title(&part.name).map(str::to_owned);
    wire::SummaryPart { name: part.name.clone(), stat: Some(stat(&part.stat)), title }
}

impl From<&vc_model::TagRollup> for wire::TagRollup {
    fn from(rollup: &vc_model::TagRollup) -> Self {
        let row = |row: &vc_model::TagRow| wire::TagRow {
            tag: row.tag.clone(),
            title: row.title.clone(),
            tests: crate::count(row.tests),
            totals: Some(row.totals.into()),
        };
        Self { namespace: rollup.namespace.clone(), rows: rollup.rows.iter().map(row).collect() }
    }
}

fn metric(metric: &MetricSummary) -> wire::MetricSummary {
    let value = float(metric.value.as_ref());
    wire::MetricSummary { metric: metric.metric.key().to_owned(), value, calls: metric.calls, of: metric.of }
}

fn gate(gate: &Gate) -> wire::SummaryGate {
    wire::SummaryGate {
        target: gate.target.clone(),
        expected: gate.expected.to_string(),
        judged: wire::GateJudged::from(gate.judged).into(),
        actual: float(gate.actual.as_ref()),
        verdict: wire::GateVerdict::from(gate.verdict).into(),
        code: gate.code.clone(),
    }
}

fn float(number: Option<&Number>) -> Option<f64> {
    number.and_then(Number::as_f64)
}

#[cfg(test)]
#[path = "convert_summary_tests.rs"]
mod tests;
