//! One mix test's numbers in a load run's report.

use serde_json::{Map, Value, json};
use vc_loadtest::{Tally, Unit};

use crate::load_ai::LoadAi;
use crate::load_report::{counted, quantiles, rate};
use crate::load_scores::LoadScore;

/// One mix test's iterations over the whole run.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct LoadTestReport {
    /// The test's full ID: `checkout.flow#buysOneItem`.
    pub test: String,
    /// Its iterations.
    pub iterations: u64,
    /// Those that failed.
    pub errors: u64,
    /// Its requests per second.
    pub rps: f64,
    /// Its iterations per second.
    pub iterations_per_second: f64,
    /// Its median latency, in ms.
    pub p50_ms: f64,
    /// Its 90th percentile latency, in ms.
    pub p90_ms: f64,
    /// Its 95th percentile latency, in ms.
    pub p95_ms: f64,
    /// Its 99th percentile latency, in ms.
    pub p99_ms: f64,
    /// Its slowest iteration, in ms.
    pub max_ms: f64,
    /// Its calls to `ai` apis, when it made any.
    pub ai: Option<LoadAi>,
    /// Its score labels, by label, when its checks ran with `expect: all` (D1393).
    pub scores: Vec<LoadScore>,
}

impl LoadTestReport {
    pub(crate) fn new(test: String, tally: &Tally, seconds: u64) -> Self {
        let [p50_ms, p90_ms, p95_ms, p99_ms, max_ms] = quantiles(tally.latencies());
        let (iterations, errors, rps) = (tally.count(), tally.errors(), rate(tally.requests(), seconds));
        let (iterations_per_second, ai) = (rate(tally.count(), seconds), LoadAi::of(tally.ai(), seconds));
        let scores = LoadScore::all(tally.scores());
        Self {
            test,
            iterations,
            errors,
            rps,
            iterations_per_second,
            p50_ms,
            p90_ms,
            p95_ms,
            p99_ms,
            max_ms,
            ai,
            scores,
        }
    }

    /// `test users.crud#getsUser · 120 iterations · 40.0 rps · 2 errors · p50 … · max 9.1 ms`.
    pub(crate) fn line(&self) -> String {
        let (test, iterations, rps, errors) = (&self.test, self.iterations, self.rps, self.errors);
        let ips = self.iterations_per_second;
        let (p50, p90, p95, p99, max) = (self.p50_ms, self.p90_ms, self.p95_ms, self.p99_ms, self.max_ms);
        format!(
            "test {test} · {} ({ips:.1}/s) · {rps:.1} rps · {} · p50 {p50:.1} ms · \
             p90 {p90:.1} ms · p95 {p95:.1} ms · p99 {p99:.1} ms · max {max:.1} ms",
            counted(iterations, "iteration"),
            counted(errors, "error"),
        )
    }

    pub(crate) fn json(&self) -> Value {
        let mut test = Map::from_iter([("test".to_owned(), json!(self.test))]);
        let latencies = [self.p50_ms, self.p90_ms, self.p95_ms, self.p99_ms, self.max_ms];
        test.extend(figures((self.iterations, self.errors), (self.rps, self.iterations_per_second), latencies));
        test.insert("ai".to_owned(), self.ai.as_ref().map_or(Value::Null, LoadAi::json));
        test.insert("scores".to_owned(), self.scores.iter().map(LoadScore::json).collect());
        Value::Object(test)
    }
}

/// The figures a whole run and a mix test share, as `vc load --json` gives them: the iterations
/// and errors, the requests and iterations a second, and the p50, p90, p95, p99 and max in ms.
pub fn figures((iterations, errors): (u64, u64), (rps, ips): (f64, f64), latencies: [f64; 5]) -> Map<String, Value> {
    let [p50, p90, p95, p99, max] = latencies.map(|value| Unit::MS.round(value));
    let figures = json!({"iterations": iterations, "errors": errors, "rps": Unit::PER_SECOND.round(rps),
        "iterationsPerSecond": Unit::PER_SECOND.round(ips), "p50Ms": p50, "p90Ms": p90, "p95Ms": p95,
        "p99Ms": p99, "maxMs": max});
    match figures {
        Value::Object(figures) => figures,
        _ => Map::new(),
    }
}
