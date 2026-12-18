//! Sample summaries of the sample project's `users.crud#listsUsers` (D1318): a failed one over
//! two matrix cells, as the run sends it.

use serde_json::{Number, json};

use crate::RunSnapshot;
use crate::testing::{self, Capture};
use vc_model::{
    CellSummary, EntrySummary, Event, Failure, Gate, GateVerdict, Judged, MetricSummary, Program, Reducer,
    SampleCounts, Stat, SummaryMetric, SummaryPart, SummaryResult, SummaryScope, SummaryStatus, TestId,
};

/// The ID of the sample project's test `id`.
pub fn test_id(program: &Program, id: &str) -> TestId {
    let found = program.tests.values().find(|test| program.str(test.id.sym()) == Some(id));
    found.map_or_else(|| panic!("no test {id}"), |test| test.id)
}

/// `listsUsers`' summary finished as `status`.
pub fn finished(program: &Program, status: SummaryStatus) -> Event {
    Event::SummaryFinished {
        summary: Box::new(SummaryResult { status, ..failed(test_id(program, "users.crud#listsUsers")) }),
    }
}

fn number(value: f64) -> Option<Number> {
    Number::from_f64(value)
}

/// `reducer` at `value` with the interval `[lo, hi]`.
pub fn stat(reducer: Reducer, value: f64, (lo, hi): (f64, f64)) -> Stat {
    Stat {
        reducer,
        value: number(value),
        lo: number(lo),
        hi: number(hi),
        se: number(0.03),
        n_eff: None,
        k: None,
        df: None,
        pairs: None,
        r: None,
    }
}

/// A gate on `target` judged at the 95% lower bound.
fn gate(target: &str, actual: f64, verdict: GateVerdict) -> Gate {
    let code = (verdict == GateVerdict::Fail).then(|| "V5150".to_owned());
    Gate {
        target: target.into(),
        expected: json!({"$gte": 0.9}),
        judged: Judged::Lower,
        actual: number(actual),
        verdict,
        code,
    }
}

/// One cell: `grounded` with a pass rate, a mean and two groups, and a p95.
fn cell(index: u32, (rate, lower): (f64, f64), verdict: GateVerdict) -> CellSummary {
    let counts = SampleCounts { rows: 40, samples: 119, unknown: 1, ..SampleCounts::default() };
    let groups = vec![
        SummaryPart { name: "billing".into(), stat: stat(Reducer::Mean, rate + 0.03, (0.8, 0.99)) },
        SummaryPart { name: "shipping".into(), stat: stat(Reducer::Mean, rate - 0.03, (0.7, 0.95)) },
    ];
    let stats = vec![stat(Reducer::PassRate, rate, (lower, 0.97)), stat(Reducer::Mean, rate, (lower, 0.97))];
    let entry = EntrySummary { label: "grounded".into(), counts, stats, groups, shares: Vec::new() };
    let p95 = MetricSummary { metric: SummaryMetric::P95, value: number(812.0), calls: 80, of: 80 };
    let label = ["model=gpt-6", "model=claude-sonnet-5-5"][usize::try_from(index).unwrap_or(0)];
    let gates = vec![gate("scores.grounded.passRate", lower, verdict)];
    CellSummary { cell: Some(index), label: label.into(), entries: vec![entry], metrics: vec![p95], gates }
}

/// A summary of `test` whose second cell fails its pass-rate gate at the lower bound.
pub fn failed(test: TestId) -> SummaryResult {
    let message = "summary.scores.grounded.passRate (model=claude-sonnet-5-5): expected {\"$gte\":0.9} at the 95% lower bound, got 0.79 (V5150)";
    SummaryResult {
        test,
        status: SummaryStatus::Failed,
        cells: vec![cell(0, (0.93, 0.85), GateVerdict::Pass), cell(1, (0.88, 0.79), GateVerdict::Fail)],
        failure: Some(Failure::new(message).with_code("V5150")),
        planned: 240,
        ran: 240,
        scope: SummaryScope::default(),
    }
}

/// The scripted run's snapshot with `listsUsers`' summary ended each of `statuses`, the failed
/// ones counted in its totals.
pub fn snapshot(statuses: &[SummaryStatus]) -> RunSnapshot {
    let context = testing::context(Capture::new().0);
    let program = context.program();
    let mut events = testing::script(&program, context.plan());
    let last = events.len().saturating_sub(1);
    for status in statuses.iter().rev() {
        events.insert(last, finished(&program, *status));
    }
    let mut snapshot = testing::record(&context, &events).1;
    snapshot.run.totals.summaries_failed = statuses.iter().filter(|status| **status == SummaryStatus::Failed).count();
    snapshot
}
