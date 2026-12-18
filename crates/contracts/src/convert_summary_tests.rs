use serde_json::{Number, json};
use vc_model::{
    CellSummary, EntrySummary, Gate, GateVerdict, Judged, MetricSummary, Reducer, SampleCounts, Stat, SummaryMetric,
    SummaryPart, SummaryStatus,
};

use crate::results::v1 as wire;

fn number(value: f64) -> Option<Number> {
    Number::from_f64(value)
}

fn stat(reducer: Reducer, value: f64) -> Stat {
    Stat {
        reducer,
        value: number(value),
        lo: number(0.5),
        hi: number(0.97),
        se: None,
        n_eff: number(18.5),
        k: Some(3),
        df: None,
        pairs: Some(20),
        r: number(0.4),
    }
}

fn cell() -> CellSummary {
    let counts = SampleCounts {
        rows: 20,
        samples: 60,
        unknown: 1,
        error: 2,
        missing: 3,
        short: 4,
        unlabelled: 5,
        clusters: Some(6),
        ungrouped: Some(7),
        overlapping: Some(8),
    };
    let groups = vec![SummaryPart { name: "billing".into(), stat: stat(Reducer::Mean, 0.8) }];
    let entry = EntrySummary {
        label: "grounded".into(),
        counts,
        stats: vec![stat(Reducer::PassRate, 0.9)],
        groups,
        shares: Vec::new(),
    };
    let metric = MetricSummary { metric: SummaryMetric::P95, value: number(812.0), calls: 78, of: 80 };
    let gate = Gate {
        target: "scores.grounded.passRate".into(),
        expected: json!({"$gte": 0.9}),
        judged: Judged::Lower,
        actual: number(0.5),
        verdict: GateVerdict::Fail,
        code: Some("V5150".into()),
    };
    CellSummary {
        cell: Some(1),
        label: "model=gpt-6".into(),
        entries: vec![entry],
        metrics: vec![metric],
        gates: vec![gate],
    }
}

#[test]
fn a_cell_keeps_every_count_statistic_metric_and_gate() {
    let sent = wire::CellSummary::from(&cell());
    assert_eq!((sent.cell, sent.label.as_str()), (Some(1), "model=gpt-6"));
    let entry = &sent.entries[0];
    let counts = entry.counts.unwrap();
    assert_eq!((counts.rows, counts.samples, counts.short, counts.unlabelled), (20, 60, 4, 5));
    assert_eq!((counts.clusters, counts.ungrouped, counts.overlapping), (Some(6), Some(7), Some(8)));
    let stat = &entry.stats[0];
    assert_eq!((stat.reducer.as_str(), stat.value, stat.lo, stat.se), ("passRate", Some(0.9), Some(0.5), None));
    assert_eq!((stat.k, stat.pairs, stat.r, stat.n_eff), (Some(3), Some(20), Some(0.4), Some(18.5)));
    let group = &entry.groups[0];
    assert_eq!((group.name.as_str(), group.stat.as_ref().map(|s| s.reducer.as_str())), ("billing", Some("mean")));
    let metric = &sent.metrics[0];
    assert_eq!((metric.metric.as_str(), metric.value, metric.calls, metric.of), ("p95", Some(812.0), 78, 80));
    let gate = &sent.gates[0];
    assert_eq!((gate.expected.as_str(), gate.code.as_deref()), (r#"{"$gte":0.9}"#, Some("V5150")));
    assert_eq!((gate.judged(), gate.verdict()), (wire::GateJudged::Lower, wire::GateVerdict::Fail));
}

#[test]
fn statuses_and_verdicts_take_their_wire_form() {
    let statuses = [
        (SummaryStatus::Passed, wire::SummaryStatus::Passed),
        (SummaryStatus::Failed, wire::SummaryStatus::Failed),
        (SummaryStatus::AllowedFailure, wire::SummaryStatus::AllowedFailure),
        (SummaryStatus::Partial, wire::SummaryStatus::Partial),
    ];
    for (status, sent) in statuses {
        assert_eq!(wire::SummaryStatus::from(status), sent);
    }
    let verdicts = [
        (GateVerdict::Pass, wire::GateVerdict::Pass),
        (GateVerdict::Unknown, wire::GateVerdict::Unknown),
        (GateVerdict::Error, wire::GateVerdict::Error),
        (GateVerdict::NotJudged, wire::GateVerdict::NotJudged),
    ];
    for (verdict, sent) in verdicts {
        assert_eq!(wire::GateVerdict::from(verdict), sent);
    }
    assert_eq!(wire::GateJudged::from(Judged::Point), wire::GateJudged::Point);
    assert_eq!(wire::GateJudged::from(Judged::Upper), wire::GateJudged::Upper);
}
