//! A summary as a measure × cell text grid (D1325): the rows the console, the TUI and the MCP
//! tools all show, so a summary is worded in one place. Each cell is a column; each entry has a
//! counts row, a row per reducer, group and category share, then each metric has one. A value
//! carries its interval and its gate's mark: `0.93 [0.85, 0.97] ✕ ≥0.9 at lower 0.79`.

use serde_json::{Number, Value};

use crate::{CellSummary, EntrySummary, Gate, GateVerdict, Judged, MetricSummary, Reducer, SampleCounts, Stat};
use crate::{SummaryMetric, SummaryScope, SummaryStatus, titled};

/// A summary's grid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SummaryGrid {
    /// `2 cells · 240 instances`, or `partial: 6 of 240 instances ran (picked with :n); gates not
    /// judged`.
    pub head: String,
    /// Each cell's label, in matrix order; one empty label for a test without a matrix.
    pub columns: Vec<String>,
    /// The rows, each with a value per column (empty where a cell has none).
    pub rows: Vec<GridRow>,
}

/// One row: the entry's label on its first row (empty after it), what it measures, and the
/// values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct GridRow {
    /// The score label, `overall` or the metric, on the first row of its group only.
    pub label: String,
    /// `n`, `passRate`, `pass^3`, `mean · billing`, `share · refuse`; empty for a metric.
    pub measure: String,
    /// One value per column.
    pub values: Vec<String>,
}

/// The rows built so far, keyed by group and measure.
struct Rows {
    keys: Vec<(String, String)>,
    built: Vec<GridRow>,
    width: usize,
}

/// How many instances of a summarised test ran, out of how many it has.
type Reach = (u32, u32, SummaryScope);

/// A summary's `cells` as its grid, headed by how it ended and how many of its instances ran:
/// `(ran, planned, scope)`, `planned` being the instances the plan took.
#[must_use]
pub fn summary_grid(cells: &[CellSummary], status: SummaryStatus, reach: Reach) -> SummaryGrid {
    let mut rows = Rows { keys: Vec::new(), built: Vec::new(), width: cells.len() };
    for (column, cell) in cells.iter().enumerate() {
        for entry in &cell.entries {
            rows.entry(column, cell, entry);
        }
        for metric in &cell.metrics {
            let value = with_mark(metric_value(metric), find(&cell.gates, metric.metric.key()));
            rows.put((metric.metric.key(), String::new()), column, value);
        }
    }
    let columns = cells.iter().map(|cell| cell.label.clone()).collect();
    SummaryGrid { head: head(cells, status, reach), columns, rows: rows.built }
}

impl Rows {
    fn entry(&mut self, column: usize, cell: &CellSummary, entry: &EntrySummary) {
        let label = entry.label.as_str();
        let prefix = if label == "overall" { "overall".to_owned() } else { format!("scores.{label}") };
        self.put((label, "n".to_owned()), column, counts(entry.counts));
        for stat in &entry.stats {
            let gate = find(&cell.gates, &format!("{prefix}.{}", path(stat.reducer)));
            self.put((label, measure(stat)), column, with_mark(named_value(entry, stat), gate));
        }
        let parts =
            entry.groups.iter().map(|part| ("mean", part)).chain(entry.shares.iter().map(|part| ("share", part)));
        for (kind, part) in parts {
            self.put((label, format!("{kind} · {}", titled(&part.name))), column, stat_value(&part.stat));
        }
    }

    /// Sets `column` of the row of `group` and `measure`, adding the row when it is new.
    fn put(&mut self, (group, measure): (&str, String), column: usize, value: String) {
        let key = (group.to_owned(), measure);
        let at = self.keys.iter().position(|found| *found == key).unwrap_or_else(|| {
            let first = !self.keys.iter().any(|(found, _)| found == group);
            let label = if first { group.to_owned() } else { String::new() };
            self.built.push(GridRow { label, measure: key.1.clone(), values: vec![String::new(); self.width] });
            self.keys.push(key);
            self.built.len() - 1
        });
        if let Some(slot) = self.built.get_mut(at).and_then(|row| row.values.get_mut(column)) {
            *slot = value;
        }
    }
}

fn head(cells: &[CellSummary], status: SummaryStatus, reach: Reach) -> String {
    let (_, planned, _) = reach;
    if status == SummaryStatus::Partial {
        return format!("partial: {}; gates not judged", partial_text(reach));
    }
    let instances = counted(planned, "instance");
    let matrix = cells.len() > 1 || cells.iter().any(|cell| !cell.label.is_empty());
    if matrix {
        format!("{} · {instances}", counted(u32::try_from(cells.len()).unwrap_or(u32::MAX), "cell"))
    } else {
        instances
    }
}

/// How much of a partial summary ran, and why not all of it (D1347).
///
/// `1 of 12 instances ran (picked with :n)`, `6 of 12 instances ran (cells narrowed by --var)`,
/// `10 of 12 instances ran (2 blocked or skipped)`: out of the test's total when known, else of
/// the instances planned.
#[must_use]
pub fn partial_text((ran, planned, scope): Reach) -> String {
    let of = if scope.total > 0 { scope.total } else { planned };
    let missed = planned.saturating_sub(ran);
    let why = [
        scope.picked.then(|| "picked with :n".to_owned()),
        scope.narrowed.then(|| "cells narrowed by --var".to_owned()),
        (missed > 0).then(|| format!("{missed} blocked or skipped")),
    ];
    let why: Vec<String> = why.into_iter().flatten().collect();
    let ran = format!("{ran} of {of} instances ran");
    if why.is_empty() { ran } else { format!("{ran} ({})", why.join(", ")) }
}

/// `1 cell`, `2 cells`.
fn counted(count: u32, word: &str) -> String {
    if count == 1 { format!("1 {word}") } else { format!("{count} {word}s") }
}

/// `40 rows · 12 clusters · 119 samples · 1 unknown`: the clusters when `cluster` is set, and
/// each exclusion there was; `groups overlap: 3 rows in two or more` when tag groups overlap.
fn counts(counts: SampleCounts) -> String {
    let excluded = [
        (counts.unknown, "unknown"),
        (counts.error, "error"),
        (counts.missing, "missing"),
        (counts.short, "short"),
        (counts.unlabelled, "unlabelled"),
        (counts.ungrouped.unwrap_or_default(), "ungrouped"),
    ];
    let mut words = vec![counted(counts.rows, "row")];
    words.extend(counts.clusters.map(|clusters| counted(clusters, "cluster")));
    words.push(counted(counts.samples, "sample"));
    words.extend(excluded.iter().filter(|(count, _)| *count > 0).map(|(count, word)| format!("{count} {word}")));
    let overlapping = counts.overlapping.filter(|rows| *rows > 0);
    words.extend(overlapping.map(|rows| format!("groups overlap: {} in two or more", counted(rows, "row"))));
    words.join(" · ")
}

/// A stat's value, with the group `worstGroup` names: `0.50 [0.21, 0.79] · nist600-cbrn`.
fn named_value(entry: &EntrySummary, stat: &Stat) -> String {
    let value = stat_value(stat);
    let group = entry.worst_group().filter(|_| stat.reducer == Reducer::WorstGroup && stat.value.is_some());
    match group {
        Some(part) => format!("{value} · {}", part.name),
        None => value,
    }
}

/// What a stat's row says it measures: its key, or `pass@3` and `pass^3` with their k.
fn measure(stat: &Stat) -> String {
    let k = stat.k.map_or_else(|| "k".to_owned(), |k| k.to_string());
    match stat.reducer {
        Reducer::PassAny => format!("pass@{k}"),
        Reducer::PassAll => format!("pass^{k}"),
        other => other.key().to_owned(),
    }
}

/// Where a reducer's gate is written within its entry.
fn path(reducer: Reducer) -> &'static str {
    if reducer == Reducer::Distance { "distribution.distance" } else { reducer.key() }
}

fn find<'a>(gates: &'a [Gate], target: &str) -> Option<&'a Gate> {
    gates.iter().find(|gate| gate.target == target)
}

/// `0.93 [0.85, 0.97]`, `0.93` without an interval, `—` with no value: a statistic as every
/// report shows it.
#[must_use]
pub fn stat_value(stat: &Stat) -> String {
    let Some(value) = float(stat.value.as_ref()) else { return "—".to_owned() };
    match (float(stat.lo.as_ref()), float(stat.hi.as_ref())) {
        (Some(lo), Some(hi)) => format!("{value:.2} [{lo:.2}, {hi:.2}]"),
        _ => format!("{value:.2}"),
    }
}

/// `0.4120 USD`, `812 ms`, with `(78 of 80 calls)` when some calls had no value.
fn metric_value(metric: &MetricSummary) -> String {
    let value = float(metric.value.as_ref()).map_or_else(
        || "—".to_owned(),
        |value| if metric.metric == SummaryMetric::Cost { format!("{value:.4} USD") } else { format!("{value:.0} ms") },
    );
    if metric.calls < metric.of { format!("{value} ({} of {} calls)", metric.calls, metric.of) } else { value }
}

/// `value` followed by its gate's mark, when it has a gate.
fn with_mark(value: String, gate: Option<&Gate>) -> String {
    match gate {
        Some(gate) => format!("{value} {}", mark(gate)),
        None => value,
    }
}

/// `✓ ≥0.9`, `✕ ≥0.9 at lower 0.79`, `? ≥0.9 unknown`, `! ≥0.9 not computed`, `– ≥0.9 not judged`.
fn mark(gate: &Gate) -> String {
    let expected = expected(&gate.expected);
    match gate.verdict {
        GateVerdict::Pass => format!("✓ {expected}"),
        GateVerdict::Fail => format!("✕ {expected}{}", bound(gate)),
        GateVerdict::Unknown => format!("? {expected} unknown"),
        GateVerdict::Error => format!("! {expected} not computed"),
        GateVerdict::NotJudged => format!("– {expected} not judged"),
    }
}

/// ` at lower 0.79` for a gate judged at an interval's bound; empty at the point.
fn bound(gate: &Gate) -> String {
    let actual = float(gate.actual.as_ref()).map(|actual| format!("{actual:.2}")).unwrap_or_default();
    match gate.judged {
        Judged::Point => String::new(),
        Judged::Lower => format!(" at lower {actual}"),
        Judged::Upper => format!(" at upper {actual}"),
    }
}

/// The bound matchers a gate is written with, and how a grid shows them.
const BOUNDS: [(&str, &str); 4] = [("$gte", "≥"), ("$gt", ">"), ("$lte", "≤"), ("$lt", "<")];

/// A matcher as a gate is written, compactly: `{"$gte": 0.9, "$lt": 1}` as `≥0.9 <1`.
fn expected(matcher: &Value) -> String {
    let Value::Object(calls) = matcher else { return matcher.to_string() };
    let symbol = |name: &str| BOUNDS.iter().find(|(written, _)| *written == name).map_or("", |(_, shown)| *shown);
    let shown = |value: &Value| if let Value::String(text) = value { text.clone() } else { value.to_string() };
    calls.iter().map(|(name, value)| format!("{}{}", symbol(name), shown(value))).collect::<Vec<_>>().join(" ")
}

fn float(number: Option<&Number>) -> Option<f64> {
    number.and_then(Number::as_f64)
}

#[cfg(test)]
#[path = "summary_grid_tests.rs"]
mod tests;
