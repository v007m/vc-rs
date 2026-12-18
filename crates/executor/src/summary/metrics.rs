//! The run metrics of a cell (D1313): the total cost and the call and token timing percentiles,
//! each an entry in a table keyed by [`SummaryMetric`].

use std::time::Duration;

use serde_json::Number;
use vc_model::{MetricSummary, SummaryMetric};

use super::job::CallSample;
use super::stats::{nearest_rank, total};
use crate::{AiStats, usd};

/// Reads one metric from a cell's calls: its value, and how many calls had one.
type MetricFn = fn(&[CallSample]) -> (Option<Number>, usize);

/// Every metric and how it is read.
const METRICS: [(SummaryMetric, MetricFn); 10] = [
    (SummaryMetric::Cost, cost),
    (SummaryMetric::P50, |calls| timing(calls, |call| Some(call.elapsed), 50)),
    (SummaryMetric::P90, |calls| timing(calls, |call| Some(call.elapsed), 90)),
    (SummaryMetric::P95, |calls| timing(calls, |call| Some(call.elapsed), 95)),
    (SummaryMetric::P99, |calls| timing(calls, |call| Some(call.elapsed), 99)),
    (SummaryMetric::Max, |calls| timing(calls, |call| Some(call.elapsed), 100)),
    (SummaryMetric::FirstTokenP50, |calls| timing(calls, first_token, 50)),
    (SummaryMetric::FirstTokenP95, |calls| timing(calls, first_token, 95)),
    (SummaryMetric::FirstTokenP99, |calls| timing(calls, first_token, 99)),
    (SummaryMetric::PerTokenP95, |calls| timing(calls, |call| call.ai.and_then(|ai| ai.per_token), 95)),
];

/// `metric` over `calls`: USD for `cost`, milliseconds for a timing; `None` when no call had a
/// value, which a gate does not judge as 0 (D1313).
pub fn metric(metric: SummaryMetric, calls: &[CallSample]) -> MetricSummary {
    let found = METRICS.iter().find(|(entry, _)| *entry == metric);
    let (value, counted) = found.map_or((None, 0), |(_, read)| read(calls));
    let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    MetricSummary { metric, value, calls: count(counted), of: count(calls.len()) }
}

fn first_token(call: &CallSample) -> Option<Duration> {
    call.ai.and_then(|ai| ai.first_token)
}

/// The nearest-rank `percent` of the timings `read` finds, in milliseconds.
fn timing(calls: &[CallSample], read: fn(&CallSample) -> Option<Duration>, percent: u32) -> (Option<Number>, usize) {
    let values: Vec<Duration> = calls.iter().filter_map(read).collect();
    let found = nearest_rank(&values, percent).and_then(|value| Number::from_f64(value.as_secs_f64() * 1000.0));
    (found, values.len())
}

/// The exact sum of the calls' costs, in USD (D1188).
fn cost(calls: &[CallSample]) -> (Option<Number>, usize) {
    let costs: Vec<u64> = calls.iter().filter_map(|call| call.ai.and_then(|ai: AiStats| ai.cost_pico)).collect();
    let value = (!costs.is_empty()).then(|| usd(total(costs.iter().copied()))).and_then(|usd| usd.as_number().cloned());
    (value, costs.len())
}

#[cfg(test)]
#[path = "metrics_tests.rs"]
mod tests;
