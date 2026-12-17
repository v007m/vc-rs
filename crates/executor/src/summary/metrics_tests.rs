use std::time::Duration;

use serde_json::Number;
use vc_model::SummaryMetric;

use super::metric;
use crate::AiStats;
use crate::summary::job::CallSample;

fn call(millis: u64, cost_pico: Option<u64>, first_token: Option<u64>) -> CallSample {
    let ai = AiStats { first_token: first_token.map(Duration::from_millis), cost_pico, ..AiStats::default() };
    CallSample::new(Duration::from_millis(millis), Some(ai))
}

#[test]
fn cost_is_the_exact_sum_in_usd_and_counts_calls_with_a_value() {
    let calls = [call(10, Some(15_000_000), None), call(20, None, None), call(30, Some(2_000_000_000_000), None)];
    let found = metric(SummaryMetric::Cost, &calls);
    assert_eq!(found.value.unwrap().to_string(), "2.000015");
    assert_eq!((found.calls, found.of), (2, 3));
}

#[test]
fn latencies_are_nearest_rank_in_milliseconds() {
    let calls: Vec<CallSample> = (1..=20).map(|n| call(n * 10, None, Some(n))).collect();
    assert_eq!(metric(SummaryMetric::P95, &calls).value, Number::from_f64(190.0));
    assert_eq!(metric(SummaryMetric::Max, &calls).value, Number::from_f64(200.0));
    assert_eq!(metric(SummaryMetric::P50, &calls).value, Number::from_f64(100.0));
    assert_eq!(metric(SummaryMetric::FirstTokenP50, &calls).value, Number::from_f64(10.0));
}

#[test]
fn no_value_is_none_not_zero() {
    let calls = [CallSample::new(Duration::from_millis(5), None)];
    let found = metric(SummaryMetric::PerTokenP95, &calls);
    assert_eq!((found.value, found.calls, found.of), (None, 0, 1));
    assert_eq!(metric(SummaryMetric::Cost, &calls).value, None);
}
