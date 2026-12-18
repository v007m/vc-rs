//! What a load run's calls to `ai` apis gave (D1177): token timings, output tokens and cost,
//! each with how many calls had a value for it, since a call without one is left out (D1183).

use serde_json::{Value, json};
use vc_executor::{usd, usd_text};
use vc_loadtest::{AiTally, Latencies, Unit};

use crate::load_report::{counted, rate};

/// The `ai` calls of a run, or of one mix test.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct LoadAi {
    /// Calls to `ai` apis, read or not.
    pub calls: u64,
    /// The p50, p95 and p99 of `timing.firstToken`, in ms; `None` when no call had one.
    pub first_token_ms: Option<[f64; 3]>,
    /// How many calls had a first token.
    pub first_token_calls: u64,
    /// The p95 of `timing.perToken`, in ms; `None` when no call had one.
    pub per_token_p95_ms: Option<f64>,
    /// How many calls had a per-token time.
    pub per_token_calls: u64,
    /// The output tokens of the calls that told them.
    pub output_tokens: u64,
    /// Those per second over the run.
    pub output_tokens_per_second: f64,
    /// How many calls told their output tokens.
    pub output_token_calls: u64,
    /// What the priced calls cost, in picodollars.
    pub cost_pico: u64,
    /// How many calls had a cost.
    pub priced_calls: u64,
}

impl LoadAi {
    /// The numbers of `tally` over `seconds`; `None` when it made no `ai` call.
    pub(crate) fn of(tally: &AiTally, seconds: u64) -> Option<Self> {
        let calls = tally.calls();
        let (output, cost) = (tally.output_tokens(), tally.cost_pico());
        (calls > 0).then(|| Self {
            calls,
            first_token_ms: given(tally.first_token()).map(|times| [0.5, 0.95, 0.99].map(|at| times.quantile_ms(at))),
            first_token_calls: tally.first_token().count(),
            per_token_p95_ms: given(tally.per_token()).map(|times| times.quantile_ms(0.95)),
            per_token_calls: tally.per_token().count(),
            output_tokens: output.sum,
            output_tokens_per_second: rate(output.sum, seconds),
            output_token_calls: output.calls,
            cost_pico: cost.sum,
            priced_calls: cost.calls,
        })
    }

    /// The cost in USD, exact to the picodollar; `None` when no call was priced.
    #[must_use]
    pub fn cost_usd(&self) -> Option<f64> {
        (self.priced_calls > 0).then(|| usd(self.cost_pico).as_f64()).flatten()
    }

    /// `ai 40 calls · first token p50 120.0 ms · … (38 calls) · 1200 output tokens (30.0/s, 40
    /// calls) · cost 0.0012 USD (40 calls)`, each part only when some call had a value for it.
    pub(crate) fn line(&self) -> String {
        let mut parts = vec![format!("ai {}", counted(self.calls, "call"))];
        if let Some([p50, p95, p99]) = self.first_token_ms {
            let calls = self.first_token_calls;
            parts.push(format!("first token p50 {p50:.1} ms · p95 {p95:.1} ms · p99 {p99:.1} ms ({calls} of them)"));
        }
        if let Some(p95) = self.per_token_p95_ms {
            parts.push(format!("per token p95 {p95:.1} ms ({} of them)", self.per_token_calls));
        }
        if self.output_token_calls > 0 {
            let (tokens, per_second) = (self.output_tokens, self.output_tokens_per_second);
            parts.push(format!("{tokens} output tokens ({per_second:.1}/s, {} of them)", self.output_token_calls));
        }
        if self.priced_calls > 0 {
            parts.push(format!("cost {} USD ({} of them)", usd_text(self.cost_pico), self.priced_calls));
        }
        parts.join(" · ")
    }

    /// The numbers as `vc load --json` gives them; a number no call had is null.
    pub(crate) fn json(&self) -> Value {
        let ms = |value: f64| Unit::MS.round(value);
        let first = |at: usize| self.first_token_ms.map(|times| ms(times[at]));
        let counted = |calls: u64, value: Value| if calls == 0 { Value::Null } else { value };
        json!({
            "calls": self.calls,
            "firstTokenP50Ms": first(0), "firstTokenP95Ms": first(1), "firstTokenP99Ms": first(2),
            "firstTokenCalls": self.first_token_calls,
            "perTokenP95Ms": self.per_token_p95_ms.map(ms),
            "perTokenCalls": self.per_token_calls,
            "outputTokens": counted(self.output_token_calls, json!(self.output_tokens)),
            "outputTokensPerSecond": counted(self.output_token_calls, json!(Unit::PER_SECOND.round(self.output_tokens_per_second))),
            "outputTokenCalls": self.output_token_calls,
            "cost": counted(self.priced_calls, usd(self.cost_pico)),
            "pricedCalls": self.priced_calls,
        })
    }
}

/// `times`, when it holds any.
fn given(times: &Latencies) -> Option<&Latencies> {
    (times.count() > 0).then_some(times)
}

#[cfg(test)]
#[path = "load_ai_tests.rs"]
mod tests;
