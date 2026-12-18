//! What one call to an `ai` api tells a load run (D1177): its first token, the mean gap between
//! its output tokens, how many it gave and what it cost, each `None` where `response` has no
//! value for it (D1183, D1184).

use std::time::Duration;

use serde_json::Value;

use super::price::PER_USD;

/// The load numbers of one call to an `ai` api.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the executor and by load-engine test fakes; every user is in this repo (D160)"
)]
pub struct AiStats {
    /// `timing.firstToken`.
    pub first_token: Option<Duration>,
    /// `timing.perToken`.
    pub per_token: Option<Duration>,
    /// `ai.usage.outputTokens`.
    pub output_tokens: Option<u64>,
    /// `ai.cost`, in picodollars.
    pub cost_pico: Option<u64>,
}

impl AiStats {
    /// The numbers of the response `root`; `None` when it is not an `ai` api's, which always
    /// has `ai`, null when its answer could not be read.
    #[must_use]
    pub fn of(root: &Value) -> Option<Self> {
        let ai = root.get("ai")?;
        let timing = |phase: &str| root.get("timing").and_then(|timing| timing.get(phase)).and_then(duration);
        Some(Self {
            first_token: timing("firstToken"),
            per_token: timing("perToken"),
            output_tokens: ai.get("usage").and_then(|usage| usage.get("outputTokens")).and_then(Value::as_u64),
            cost_pico: ai.get("cost").and_then(Value::as_f64).and_then(picodollars),
        })
    }
}

/// A timing in milliseconds as a duration; `None` for null or a negative value.
fn duration(millis: &Value) -> Option<Duration> {
    Duration::try_from_secs_f64(millis.as_f64()? / 1000.0).ok()
}

/// A cost in USD, as `response.ai.cost` gives it, back in picodollars. Exact for any cost under
/// about 4,000 USD, where `f64` still tells each picodollar apart.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is checked to be a whole number within u64 first"
)]
pub fn picodollars(usd: f64) -> Option<u64> {
    #[expect(clippy::cast_precision_loss, reason = "a bound needs no more than f64's precision")]
    let (per_usd, most) = (PER_USD as f64, u64::MAX as f64);
    let pico = (usd * per_usd).round();
    (pico.is_finite() && (0.0..most).contains(&pico)).then_some(pico as u64)
}

#[cfg(test)]
#[path = "stats_tests.rs"]
mod tests;
