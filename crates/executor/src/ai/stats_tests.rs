use std::time::Duration;

use serde_json::json;

use super::AiStats;
use crate::ai::usd;

#[test]
fn a_streamed_answer_gives_its_first_token_gap_output_and_cost() {
    let root = json!({
        "timing": {"total": 90.0, "firstToken": 12.5, "perToken": 0.25},
        "ai": {"usage": {"outputTokens": 7}, "cost": usd(15_000_000)},
    });
    let stats = AiStats::of(&root).unwrap();
    assert_eq!(stats.first_token, Some(Duration::from_micros(12_500)));
    assert_eq!(stats.per_token, Some(Duration::from_micros(250)));
    assert_eq!(stats.output_tokens, Some(7));
    assert_eq!(stats.cost_pico, Some(15_000_000), "the USD cost is turned back into exact picodollars");
}

#[test]
fn each_null_stays_none_and_never_counts_as_zero() {
    let root = json!({
        "timing": {"total": 9.0, "firstToken": null, "perToken": null},
        "ai": {"usage": {"outputTokens": null}, "cost": null},
    });
    assert_eq!(AiStats::of(&root), Some(AiStats::default()));
}

#[test]
fn an_answer_that_could_not_be_read_is_still_an_ai_call() {
    let root = json!({"timing": {"total": 9.0}, "ai": null});
    assert_eq!(AiStats::of(&root), Some(AiStats::default()));
}

#[test]
fn a_response_without_ai_is_not_an_ai_call() {
    assert_eq!(AiStats::of(&json!({"status": 200, "timing": {"total": 4.0}})), None);
}

#[test]
fn costs_round_trip_exactly_over_a_wide_range() {
    for pico in [0, 1, 999, 1_234_567_891, 2_500_000_000_000, 3_999_999_999_999_999] {
        let root = json!({"ai": {"cost": usd(pico)}});
        assert_eq!(AiStats::of(&root).unwrap().cost_pico, Some(pico), "{pico} picodollars");
    }
}

#[test]
fn a_negative_cost_or_timing_is_dropped() {
    let root = json!({"timing": {"firstToken": -1.0}, "ai": {"cost": -0.5}});
    assert_eq!(AiStats::of(&root), Some(AiStats::default()));
}
