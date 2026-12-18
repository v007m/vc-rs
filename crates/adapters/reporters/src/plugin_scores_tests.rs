use serde_json::{Value, json};
use vc_model::Verdict;

use super::PluginTally;
use crate::judges::tests::score;
use crate::score_view::ScoreView;

fn plugin(verdict: Verdict, cost: Option<f64>, cached: bool) -> ScoreView {
    score("toxicity", verdict, json!({"plugin": {"id": "toxicity", "cost": cost, "cached": cached}}))
}

#[test]
fn a_run_counts_its_plugin_scores_and_sums_what_they_cost_this_run() {
    let scores = [
        plugin(Verdict::Pass, Some(0.001), false),
        plugin(Verdict::Fail, Some(0.0002), false),
        plugin(Verdict::Pass, Some(9.0), true),
        plugin(Verdict::Unknown, None, false),
        score("toxicity", Verdict::Error, Value::Null),
        score("judge", Verdict::Pass, json!({"judge": {"calls": 1, "cost": 1.0, "cached": false}})),
        score("match", Verdict::Pass, json!({"matched": true})),
    ];
    let tally = PluginTally::of(scores.iter());
    assert_eq!(
        tally.to_json(),
        Some(json!({"scores": 5, "cached": 1, "cost": 0.0012, "unknown": 1, "errors": 1})),
        "a cached verdict cost nothing this run, and a built-in or model score is no plugin's"
    );
    assert_eq!(tally.line().as_deref(), Some("plugin scores: 5 · 1 cached · $0.0012 · 1 unknown · 1 error"));
}

#[test]
fn a_run_without_a_plugin_score_shows_no_totals_and_one_with_no_cost_shows_none() {
    let none = PluginTally::of([score("match", Verdict::Pass, Value::Null)].iter());
    assert_eq!((none.to_json(), none.line()), (None, None));
    let free = PluginTally::of([plugin(Verdict::Pass, None, false), plugin(Verdict::Pass, None, true)].iter());
    assert_eq!(free.line().as_deref(), Some("plugin scores: 2 · 1 cached"));
}
