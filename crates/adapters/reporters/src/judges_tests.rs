use serde_json::{Number, Value, json};
use vc_model::{Score, Verdict};

use super::JudgeTally;
use crate::score_view::ScoreView;

pub fn score(scorer: &str, verdict: Verdict, raw: Value) -> ScoreView {
    ScoreView::of(&score_of(scorer, verdict, raw))
}

/// A gating score by `scorer`, 1 unless it is `unknown`.
pub fn score_of(scorer: &str, verdict: Verdict, raw: Value) -> Score {
    Score {
        scorer: scorer.to_owned(),
        value: (verdict != Verdict::Unknown).then(|| Number::from(1)),
        verdict,
        reason: String::new(),
        raw,
        threshold: None,
        weight: Number::from(1),
        gates: true,
    }
}

fn judged(calls: u64, cost: f64, cached: bool) -> ScoreView {
    score("judge", Verdict::Pass, json!({"judge": {"calls": calls, "cost": cost, "cached": cached}}))
}

#[test]
fn a_run_sums_its_calls_and_cost_and_counts_cached_unknown_and_refused_scores() {
    let scores = [
        judged(3, 0.1, false),
        judged(1, 0.2, false),
        judged(5, 9.0, true),
        score("embedding", Verdict::Pass, json!({"embedding": {"calls": 1, "cost": null, "cached": false}})),
        score(
            "judge",
            Verdict::Unknown,
            json!({"judge": {"calls": 0, "cost": null, "cached": false, "budgetSpent": true}}),
        ),
        score("judge", Verdict::Unknown, json!({"judge": {"calls": 1, "cost": null, "cached": false}})),
        score("match", Verdict::Unknown, json!({"matched": true})),
    ];
    let tally = JudgeTally::of(scores.iter());
    assert_eq!(
        tally.to_json(),
        Some(json!({"calls": 6, "cached": 1, "cost": 0.3, "unknown": 2, "refused": 1, "budgetSpent": true})),
        "a cached verdict's kept calls and cost are not this run's, and a deterministic score is not a judge's"
    );
    assert_eq!(tally.line().as_deref(), Some("judges: 6 calls · 1 cached · $0.3000 · 2 unknown · 1 refused"));
}

#[test]
fn a_run_without_a_model_score_shows_no_totals_and_an_unpriced_one_no_cost() {
    let none = JudgeTally::of([score("match", Verdict::Pass, Value::Null)].iter());
    assert_eq!((none.to_json(), none.line()), (None, None));
    let unpriced = JudgeTally::of(
        [score("judge", Verdict::Pass, json!({"judge": {"calls": 1, "cost": null, "cached": false}}))].iter(),
    );
    assert_eq!(unpriced.line().as_deref(), Some("judges: 1 call · 0 cached"));
    assert_eq!(unpriced.to_json().map(|json| json["cost"].clone()), Some(Value::Null));
    let tiny = JudgeTally::of([judged(2, 0.000_002, false)].iter());
    assert_eq!(tiny.line().as_deref(), Some("judges: 2 calls · 0 cached · <$0.0001"));
}
