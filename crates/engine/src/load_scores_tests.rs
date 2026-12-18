use std::collections::BTreeMap;

use serde_json::{Number, json};
use vc_executor::LabelSample;
use vc_loadtest::{ScoreTallies, record_scores};
use vc_model::Verdict;

use super::LoadScore;

/// `brief` over ten iterations: values 0.1 to 1.0, the first three failing; `graded` unknown in
/// each.
fn tallies() -> ScoreTallies {
    let mut tallies = ScoreTallies::new();
    for tenth in 1..=10_u32 {
        let value = f64::from(tenth) / 10.0;
        let verdict = if tenth <= 3 { Verdict::Fail } else { Verdict::Pass };
        let scores = BTreeMap::from([
            ("brief".to_owned(), LabelSample::new(verdict, Number::from_f64(value))),
            ("graded".to_owned(), LabelSample::new(Verdict::Unknown, None)),
        ]);
        record_scores(&mut tallies, &scores);
    }
    tallies
}

#[test]
fn a_measured_label_gets_its_mean_percentiles_and_pass_rate() {
    let scores = LoadScore::all(&tallies());
    let brief = &scores[0];
    assert_eq!((brief.label.as_str(), brief.samples, brief.unknown), ("brief", 10, 0));
    assert!(brief.mean.is_some_and(|mean| (mean - 0.55).abs() < 1e-9), "{:?}", brief.mean);
    assert_eq!(brief.percentiles, Some([0.5, 1.0, 1.0]));
    assert_eq!(brief.pass_rate, Some(0.7));
    assert_eq!(brief.line(), "score brief · 10 samples · mean 0.55 · p50 0.50 · p95 1.00 · p99 1.00 · pass 70.0%");
}

#[test]
fn a_label_no_iteration_could_score_shows_only_unknown() {
    let scores = LoadScore::all(&tallies());
    let graded = &scores[1];
    assert_eq!((graded.mean, graded.percentiles, graded.pass_rate, graded.unknown), (None, None, None, 10));
    assert_eq!(graded.line(), "score graded · 10 samples · 10 unknown");
    assert_eq!(
        graded.json(),
        json!({"label": "graded", "samples": 10, "mean": null, "p50": null, "p95": null, "p99": null,
               "passRate": null, "unknown": 10})
    );
}
