use serde_json::{Number, json};

use super::{GridRow, partial_text, summary_grid};
use crate::{
    CellSummary, EntrySummary, Failure, Gate, GateVerdict, Judged, MetricSummary, Reducer, SampleCounts, Stat,
    StringTable, SummaryMetric, SummaryPart, SummaryResult, SummaryScope, SummaryStatus, TestId,
};

fn number(value: f64) -> Option<Number> {
    Number::from_f64(value)
}

fn stat(reducer: Reducer, value: Option<f64>, interval: Option<(f64, f64)>) -> Stat {
    Stat {
        reducer,
        value: value.and_then(number),
        lo: interval.and_then(|(lo, _)| number(lo)),
        hi: interval.and_then(|(_, hi)| number(hi)),
        se: None,
        n_eff: None,
        k: (reducer == Reducer::PassAll).then_some(3),
        df: None,
        pairs: None,
        r: None,
    }
}

fn gate(target: &str, (judged, actual): (Judged, f64), verdict: GateVerdict) -> Gate {
    let code = (verdict == GateVerdict::Fail).then(|| "V5150".to_owned());
    Gate { target: target.into(), expected: json!({"$gte": 0.9}), judged, actual: number(actual), verdict, code }
}

fn cell(index: u32, label: &str, gates: Vec<Gate>) -> CellSummary {
    let counts = SampleCounts { rows: 40, samples: 119, unknown: 1, ..SampleCounts::default() };
    let groups = vec![SummaryPart { name: "billing".into(), stat: stat(Reducer::Mean, Some(0.96), None) }];
    let stats = vec![
        stat(Reducer::PassRate, Some(0.93), Some((0.85, 0.97))),
        stat(Reducer::PassAll, Some(0.78), None),
        stat(Reducer::Diff, None, None),
        stat(Reducer::Kappa, Some(-0.121), None),
    ];
    let entry = EntrySummary { label: "grounded".into(), counts, stats, groups, shares: Vec::new() };
    let metrics = vec![
        MetricSummary { metric: SummaryMetric::Cost, value: number(0.412), calls: 80, of: 80 },
        MetricSummary { metric: SummaryMetric::P95, value: number(812.4), calls: 78, of: 80 },
    ];
    CellSummary { cell: Some(index), label: label.into(), entries: vec![entry], metrics, gates }
}

fn result(status: SummaryStatus) -> SummaryResult {
    let test = TestId::new(StringTable::new().intern("a.b#c").unwrap());
    let failed = gate("scores.grounded.passRate", (Judged::Lower, 0.79), GateVerdict::Fail);
    let held = gate("scores.grounded.passRate", (Judged::Point, 0.93), GateVerdict::Pass);
    SummaryResult {
        test,
        status,
        cells: vec![cell(0, "model=gpt-6", vec![held]), cell(1, "model=claude", vec![failed])],
        failure: Some(Failure::new("summary failed")),
        planned: 240,
        ran: 240,
        scope: SummaryScope::default(),
    }
}

fn grid_of(summary: &SummaryResult) -> super::SummaryGrid {
    summary_grid(&summary.cells, summary.status, (summary.ran, summary.planned, summary.scope))
}

fn row<'a>(grid: &'a [GridRow], label: &str, measure: &str) -> &'a [String] {
    let found = grid.iter().find(|row| row.label == label && row.measure == measure);
    &found.unwrap_or_else(|| panic!("no row {label} {measure}: {grid:#?}")).values
}

#[test]
fn a_grid_has_a_column_per_cell_and_a_row_per_measure() {
    let grid = grid_of(&result(SummaryStatus::Failed));
    assert_eq!(grid.columns, ["model=gpt-6", "model=claude"]);
    assert_eq!(grid.head, "2 cells · 240 instances");
    assert_eq!(row(&grid.rows, "grounded", "n"), ["40 rows · 119 samples · 1 unknown"; 2]);
    let rates = row(&grid.rows, "", "passRate");
    assert_eq!(rates, ["0.93 [0.85, 0.97] ✓ ≥0.9", "0.93 [0.85, 0.97] ✕ ≥0.9 at lower 0.79"]);
}

#[test]
fn a_stat_shows_its_k_a_missing_value_a_dash_and_a_metric_its_unit() {
    let grid = grid_of(&result(SummaryStatus::Failed));
    let shown = [
        ("", "pass^3", "0.78"),
        ("", "diff", "—"),
        ("", "kappa", "-0.12"),
        ("", "mean · billing", "0.96"),
        ("cost", "", "0.4120 USD"),
        ("p95", "", "812 ms (78 of 80 calls)"),
    ];
    for (label, measure, value) in shown {
        assert_eq!(row(&grid.rows, label, measure), [value; 2], "{measure}");
    }
}

#[test]
fn a_partial_summary_says_how_much_ran_and_a_test_without_a_matrix_has_one_column() {
    let mut partial = result(SummaryStatus::Partial);
    partial.ran = 6;
    partial.cells.truncate(1);
    partial.cells[0].label.clear();
    let grid = grid_of(&partial);
    assert_eq!(grid.head, "partial: 6 of 240 instances ran (234 blocked or skipped); gates not judged");
    assert_eq!(grid.columns, [""]);
}

/// The web UI words a partial head the same (web/src/lib/api/summary.test.ts).
#[test]
fn a_partial_summary_says_why_and_counts_out_of_the_test_s_total_when_known() {
    let scope = |picked, narrowed, total| SummaryScope { picked, narrowed, total };
    let cases = [
        ((1, 1, scope(true, false, 12)), "1 of 12 instances ran (picked with :n)"),
        ((6, 6, scope(false, true, 12)), "6 of 12 instances ran (cells narrowed by --var)"),
        ((10, 12, scope(false, false, 12)), "10 of 12 instances ran (2 blocked or skipped)"),
        ((0, 1, scope(true, false, 12)), "0 of 12 instances ran (picked with :n, 1 blocked or skipped)"),
        ((2, 2, scope(true, true, 0)), "2 of 2 instances ran (picked with :n, cells narrowed by --var)"),
    ];
    for (reach, said) in cases {
        assert_eq!(partial_text(reach), said);
    }
}

#[test]
fn the_counts_row_states_the_clusters_when_cluster_is_set() {
    let mut clustered = result(SummaryStatus::Passed);
    clustered.cells[0].entries[0].counts.clusters = Some(12);
    clustered.cells[1].entries[0].counts.clusters = Some(1);
    let grid = grid_of(&clustered);
    let counts = row(&grid.rows, "grounded", "n");
    assert_eq!(
        counts,
        ["40 rows · 12 clusters · 119 samples · 1 unknown", "40 rows · 1 cluster · 119 samples · 1 unknown"]
    );
}

#[test]
fn every_gate_verdict_has_its_mark() {
    let marks = [
        (GateVerdict::Unknown, "? ≥0.9 unknown"),
        (GateVerdict::Error, "! ≥0.9 not computed"),
        (GateVerdict::NotJudged, "– ≥0.9 not judged"),
    ];
    for (verdict, mark) in marks {
        let mut found = result(SummaryStatus::Failed);
        found.cells[0].gates = vec![gate("scores.grounded.passRate", (Judged::Point, 0.5), verdict)];
        let grid = grid_of(&found);
        assert_eq!(row(&grid.rows, "", "passRate")[0], format!("0.93 [0.85, 0.97] {mark}"));
    }
}

/// The web UI words the wire summary with the same text (web/src/lib/api/summary.test.ts).
#[test]
fn a_tie_rounds_to_even_and_a_matcher_keeps_its_number_as_written() {
    let mut tied = result(SummaryStatus::Passed);
    tied.cells.truncate(1);
    let cell = &mut tied.cells[0];
    cell.entries[0].stats = vec![stat(Reducer::PassRate, Some(0.625), Some((0.125, 0.875)))];
    cell.metrics = vec![MetricSummary { metric: SummaryMetric::P95, value: number(2.5), calls: 1, of: 1 }];
    let written = Gate {
        expected: json!({"$gte": 1.0, "$lt": 2}),
        ..gate("scores.grounded.passRate", (Judged::Point, 1.0), GateVerdict::Pass)
    };
    cell.gates = vec![written];
    let grid = grid_of(&tied);
    assert_eq!(row(&grid.rows, "", "passRate"), ["0.62 [0.12, 0.88] ✓ ≥1.0 <2"]);
    assert_eq!(row(&grid.rows, "p95", ""), ["2 ms"]);
}

#[test]
fn tag_groups_show_the_rows_left_out_the_overlap_and_the_worst_group() {
    let mut summary = result(SummaryStatus::Failed);
    summary.cells.truncate(1);
    let entry = &mut summary.cells[0].entries[0];
    entry.counts = SampleCounts { rows: 8, samples: 8, ungrouped: Some(2), overlapping: Some(3), ..entry.counts };
    entry.groups = vec![
        SummaryPart { name: "nist600-cbrn".into(), stat: stat(Reducer::Mean, Some(0.5), None) },
        SummaryPart { name: "nist600-privacy".into(), stat: stat(Reducer::Mean, Some(0.5), None) },
        SummaryPart { name: "nist600-violent".into(), stat: stat(Reducer::Mean, Some(1.0), None) },
    ];
    entry.stats = vec![stat(Reducer::WorstGroup, Some(0.5), Some((0.2, 0.8)))];
    let grid = grid_of(&summary);
    let counts = "8 rows · 8 samples · 1 unknown · 2 ungrouped · groups overlap: 3 rows in two or more";
    assert_eq!(row(&grid.rows, "grounded", "n"), [counts]);
    assert_eq!(row(&grid.rows, "", "worstGroup"), ["0.50 [0.20, 0.80] · nist600-cbrn"], "the first of equal means");
    assert_eq!(row(&grid.rows, "", "mean · nist600-cbrn CBRN Information or Capabilities"), ["0.50"], "titled");
    assert_eq!(row(&grid.rows, "", "mean · nist600-violent"), ["1.00"], "no title for an id the registry lacks");
}

#[test]
fn no_row_is_ungrouped_or_overlapping_says_nothing() {
    let mut summary = result(SummaryStatus::Failed);
    summary.cells.truncate(1);
    let entry = &mut summary.cells[0].entries[0];
    entry.counts = SampleCounts { ungrouped: Some(0), overlapping: Some(0), ..entry.counts };
    assert_eq!(row(&grid_of(&summary).rows, "grounded", "n"), ["40 rows · 119 samples · 1 unknown"]);
}
