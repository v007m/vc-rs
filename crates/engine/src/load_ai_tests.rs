use std::time::Duration;

use serde_json::json;
use vc_executor::AiStats;
use vc_loadtest::AiTally;

use super::LoadAi;

fn tally(calls: &[AiStats]) -> AiTally {
    let mut tally = AiTally::new().unwrap();
    for call in calls {
        tally.record(call);
    }
    tally
}

const READ: AiStats = AiStats {
    first_token: Some(Duration::from_millis(120)),
    per_token: Some(Duration::from_millis(4)),
    output_tokens: Some(30),
    cost_pico: Some(15_000_000),
};

#[test]
fn a_run_without_ai_calls_has_no_ai_numbers() {
    assert_eq!(LoadAi::of(&tally(&[]), 10), None);
}

#[test]
fn each_number_says_how_many_calls_had_it() {
    let unstreamed = AiStats { first_token: None, per_token: None, ..READ };
    let ai = LoadAi::of(&tally(&[READ, unstreamed, AiStats::default()]), 2).unwrap();
    assert_eq!(
        ai.line(),
        "ai 3 calls · first token p50 120.1 ms · p95 120.1 ms · p99 120.1 ms (1 of them) · \
         per token p95 4.0 ms (1 of them) · 60 output tokens (30.0/s, 2 of them) · cost 0.00003 USD (2 of them)"
    );
    let json = ai.json();
    assert_eq!(json["calls"], 3);
    assert_eq!((json["firstTokenCalls"].clone(), json["outputTokens"].clone()), (json!(1), json!(60)));
    assert_eq!(json["cost"], json!(0.000_03), "the exact sum of the picodollars, in USD");
    assert_eq!(json["pricedCalls"], 2);
}

#[test]
fn a_number_no_call_had_is_null_not_zero() {
    let ai = LoadAi::of(&tally(&[AiStats::default()]), 1).unwrap();
    assert_eq!(ai.line(), "ai 1 call");
    let json = ai.json();
    for key in ["firstTokenP50Ms", "firstTokenP99Ms", "perTokenP95Ms", "outputTokens", "outputTokensPerSecond", "cost"]
    {
        assert_eq!(json[key], json!(null), "{key}");
    }
    assert_eq!(json["outputTokenCalls"], 0);
}

#[test]
fn the_cost_in_usd_is_exact_and_absent_when_no_call_was_priced() {
    let mut ai = LoadAi::default();
    (ai.cost_pico, ai.priced_calls) = (1_120_000_000, 32);
    assert_eq!(ai.cost_usd(), Some(0.00112));
    ai.priced_calls = 0;
    assert_eq!(ai.cost_usd(), None);
}
