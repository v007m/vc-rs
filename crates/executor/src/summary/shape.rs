//! One summary's cells (D1318): each entry's rows, statistics, groups, shares and gates, and each
//! metric with its gate.

use serde_json::Number;
use vc_model::{
    Baseline, CellSummary, CiLevel, EntrySummary, Failure, Gate, MetricSummary, Reducer, SampleCounts, Summary,
    SummaryEntry, Test,
};

use super::columns::{Columns, ReduceCx};
use super::gate::{GateCx, Numbers, Reading, gate};
use super::job::{CallSample, LabelSample, Sampled, SummaryJob, TestRuns};
use super::metrics::metric;
use super::overall::overall;
use super::reducers::{Against, EntryCx, group_parts, measure, share_parts};
use super::table::{Layout, Row, Table};
use crate::Judge;

/// The reducers every entry measures (D1301).
const ALWAYS: [Reducer; 3] = [Reducer::PassRate, Reducer::Mean, Reducer::Excluded];

/// A gate and the failure it reports.
type Judgement = (Gate, Option<Failure>);

/// One entry to reduce: a score label's, or `overall`'s.
pub struct Written {
    /// Where its gates are written: `scores.grounded` or `overall`.
    pub target: String,
    /// The entry.
    pub entry: SummaryEntry,
    /// Whose samples it reads.
    pub pick: Pick,
}

/// Whose samples an entry reads.
pub enum Pick {
    /// A score label's.
    Label(String),
    /// The weighted mean of these labels' (D1311).
    Overall(Vec<String>),
}

impl Written {
    /// The entry of score label `label`.
    pub fn label(label: &str, entry: SummaryEntry) -> Self {
        Self { target: format!("scores.{label}"), entry, pick: Pick::Label(label.to_owned()) }
    }

    /// The label it reads, or `overall`.
    pub fn name(&self) -> &str {
        match &self.pick {
            Pick::Label(label) => label,
            Pick::Overall(_) => "overall",
        }
    }

    fn sample(&self, sampled: &Sampled) -> Option<LabelSample> {
        match &self.pick {
            Pick::Label(label) => sampled.samples.labels.get(label).cloned(),
            Pick::Overall(labels) => overall(sampled, labels),
        }
    }
}

/// What every cell of a summary shares.
pub struct Shape<'a> {
    pub cx: ReduceCx<'a>,
    pub test: &'a Test,
    pub summary: &'a Summary,
    pub job: &'a SummaryJob,
    /// Whether gates are judged: not in a partial summary (D1320).
    pub judged: bool,
    pub entries: Vec<Written>,
}

impl Shape<'_> {
    /// Cell `cell`'s results, with the failures its gates report.
    pub fn cell(&self, cell: Option<u32>, judge: &Judge<'_>) -> (CellSummary, Vec<Failure>) {
        let ran = in_cell(&self.job.runs, cell);
        let label = cell.and_then(|index| self.test.matrix.as_ref()?.label(index)).unwrap_or_default();
        let (mut entries, mut judgements) = (Vec::new(), Vec::new());
        for written in &self.entries {
            let gates = GateCx { judge, ci: written.entry.ci, cell: &label, judged: self.judged };
            let (entry, found) = self.entry(written, (cell, &ran), &gates);
            entries.push(entry);
            judgements.extend(found);
        }
        let gates = GateCx { judge, ci: None, cell: &label, judged: self.judged };
        let (metrics, found) = self.metrics(&ran, &gates);
        judgements.extend(found);
        let (gates, failures): (Vec<Gate>, Vec<Option<Failure>>) = judgements.into_iter().unzip();
        (CellSummary { cell, label, entries, metrics, gates }, failures.into_iter().flatten().collect())
    }

    fn entry(
        &self,
        written: &Written,
        (cell, ran): (Option<u32>, &[&Sampled]),
        gates: &GateCx<'_>,
    ) -> (EntrySummary, Vec<Judgement>) {
        let entry = &written.entry;
        let layout = Layout::new(
            self.columns(),
            self.summary.cluster.as_deref(),
            (entry.group_by.as_deref(), entry.labels.as_deref()),
        );
        let table = Table::build(ran, &|sampled| written.sample(sampled), &layout);
        let against = self.against(written, cell, &layout);
        let k = entry.k.unwrap_or(self.job.repeat).max(1);
        let level = entry.ci.unwrap_or(CiLevel::Ci95);
        let examples = self.columns().examples();
        let cx = EntryCx { table: &table, entry, level, k, examples, against: &against };
        let stats: Vec<_> = wanted(entry, self.summary).into_iter().map(|reducer| measure(reducer, &cx)).collect();
        let counts = SampleCounts { short: short(&cx, &stats), ..table.counts };
        let groups = if entry.group_by.is_some() { group_parts(&cx) } else { Vec::new() };
        let shares = if entry.distribution.is_some() { share_parts(&cx) } else { Vec::new() };
        let summary = EntrySummary { label: written.name().to_owned(), counts, stats, groups, shares };
        let found = entry_gates(written, (&summary, &against), gates);
        (summary, found)
    }

    const fn columns(&self) -> Columns<'_> {
        Columns::new(self.cx, self.test)
    }

    /// What `diff` pairs `written`'s rows in `cell` with (D1310).
    fn against(&self, written: &Written, cell: Option<u32>, layout: &Layout<'_>) -> Against {
        let table = |runs: &TestRuns, cell: Option<u32>| {
            Table::build(&in_cell(runs, cell), &|sampled| written.sample(sampled), layout)
        };
        match &self.summary.baseline {
            None => Against::Unset,
            Some(Baseline::Cell(partial)) => {
                match cell.and_then(|index| self.test.matrix.as_ref()?.replaced(index, partial)) {
                    Some(base) if Some(base) == cell => Against::Itself,
                    Some(base) => Against::Rows(table(&self.job.runs, Some(base))),
                    None => Against::Missing,
                }
            }
            Some(Baseline::Test(other)) => {
                let complete = |runs: &&TestRuns| !runs.scope.picks_some() && count(runs.ran.len()) >= runs.planned;
                let Some(runs) = self.job.baseline.as_ref().filter(complete) else { return Against::Missing };
                let celled = self.cx.program.tests.get(other).is_some_and(|test| test.matrix.is_some());
                Against::Rows(table(runs, cell.filter(|_| celled)))
            }
        }
    }

    fn metrics(&self, ran: &[&Sampled], gates: &GateCx<'_>) -> (Vec<MetricSummary>, Vec<Judgement>) {
        let calls: Vec<CallSample> = ran.iter().flat_map(|sampled| sampled.samples.calls.iter().copied()).collect();
        let mut found = (Vec::new(), Vec::new());
        for (name, matcher) in &self.summary.metrics {
            let summary = metric(*name, &calls);
            let numbers = Numbers { value: summary.value.as_ref().and_then(Number::as_f64), ..Numbers::default() };
            let counts = SampleCounts::default();
            let reading =
                Reading { target: name.key().to_owned(), matcher, numbers, counts, skipped: false, group: None };
            found.1.push(gate(gates, &reading));
            found.0.push(summary);
        }
        found
    }
}

/// The gates of one entry's summary; `diff` is not gated in the baseline cell itself, and not
/// judged when its baseline test is missing.
fn entry_gates(written: &Written, (summary, against): (&EntrySummary, &Against), gates: &GateCx<'_>) -> Vec<Judgement> {
    let mut found = Vec::new();
    for (&reducer, matcher) in &written.entry.gates {
        let diff = reducer == Reducer::Diff;
        if diff && matches!(against, Against::Itself) {
            continue;
        }
        let stat = summary.stats.iter().find(|stat| stat.reducer == reducer);
        let numbers = stat.map(Numbers::of).unwrap_or_default();
        let target = format!("{}.{}", written.target, path(reducer));
        let skipped = diff && matches!(against, Against::Missing);
        let group = summary.worst_group().filter(|_| reducer == Reducer::WorstGroup).map(|part| part.name.as_str());
        found.push(gate(gates, &Reading { target, matcher, numbers, counts: summary.counts, skipped, group }));
    }
    found
}

/// Where a reducer's gate is written within its entry.
fn path(reducer: Reducer) -> &'static str {
    if reducer == Reducer::Distance { "distribution.distance" } else { reducer.key() }
}

/// The reducers `entry` measures: the three always measured, those it gates or writes as a
/// whole number, and those its settings imply.
fn wanted(entry: &SummaryEntry, summary: &Summary) -> Vec<Reducer> {
    let written = |reducer: &Reducer| entry.gates.contains_key(reducer) || entry.measured.contains(reducer);
    let implied = |reducer: &Reducer| match reducer {
        Reducer::Gap => entry.group_by.is_some(),
        Reducer::Entropy => entry.distribution.is_some(),
        Reducer::Distance => entry.distribution.as_ref().is_some_and(|found| !found.reference.is_empty()),
        Reducer::Diff => summary.baseline.is_some(),
        Reducer::Tpr | Reducer::Tnr | Reducer::Kappa => entry.labels.is_some(),
        _ => false,
    };
    Reducer::ALL
        .into_iter()
        .filter(|reducer| ALWAYS.contains(reducer) || written(reducer) || implied(reducer))
        .collect()
}

/// The rows dropped as shorter than k, when pass@k or pass^k was measured (D1307).
fn short(cx: &EntryCx<'_>, stats: &[vc_model::Stat]) -> u32 {
    if !stats.iter().any(|stat| matches!(stat.reducer, Reducer::PassAny | Reducer::PassAll)) {
        return 0;
    }
    let merged = if cx.examples { None } else { cx.table.merged() };
    let rows: Vec<u32> = merged.map_or_else(|| cx.table.rows.iter().map(Row::valid).collect(), |row| vec![row.valid()]);
    count(rows.into_iter().filter(|&valid| valid > 0 && valid < cx.k).count())
}

/// The instances of `runs` in `cell`, in slot order, so the sums run in a fixed order.
pub fn in_cell(runs: &TestRuns, cell: Option<u32>) -> Vec<&Sampled> {
    let mut ran: Vec<&Sampled> = runs.ran.iter().filter(|sampled| sampled.slot.cell == cell).collect();
    ran.sort_by_key(|sampled| sampled.slot);
    ran
}

pub fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}
