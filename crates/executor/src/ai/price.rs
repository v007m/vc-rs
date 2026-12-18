//! What an `ai` api's answer cost (D1176): its token usage at the prices of its model, looked up
//! by the api's rendered `ai.price`, else the model the answer names, first in the config's
//! `ai.prices` and then in the built-in table. Prices are micro-USD per 1M tokens, so a cost is
//! an exact count of picodollars; `response.ai.cost` is that in USD.

use std::sync::Arc;

use serde_json::{Number, Value};
use vc_diagnostics::Code;
use vc_model::{Failure, Price, PriceTable, Program};

use super::{AiAnswer, AiUsage};

/// Picodollars in a USD.
pub const PER_USD: u64 = 1_000_000_000_000;

/// How one call's answers are priced: the tables, and the key its api's `ai.price` rendered to.
#[derive(Clone, Debug)]
pub struct Pricing {
    table: Arc<PriceTable>,
    program: Arc<Program>,
    key: Option<String>,
}

impl Pricing {
    /// Prices by `key`, else the answer's model, in `program`'s `ai.prices` over `table`.
    #[must_use]
    pub const fn new(table: Arc<PriceTable>, program: Arc<Program>, key: Option<String>) -> Self {
        Self { table, program, key }
    }

    /// What `answer` cost, in picodollars; `None` without a price or a usage to price.
    #[must_use]
    pub fn cost(&self, answer: &AiAnswer) -> Option<u64> {
        let key = self.key.as_deref().or(answer.model.as_deref())?;
        picodollars(self.price(key)?, &answer.usage)
    }

    /// V5144 when `response`'s answer has a usage but no cost: no price fits it.
    #[must_use]
    pub fn unpriced(&self, response: &Value) -> Option<Failure> {
        let ai = response.get("ai").filter(|ai| ai.is_object())?;
        let usage = &ai["usage"];
        let counted = usage["inputTokens"].is_u64() && usage["outputTokens"].is_u64();
        if !counted || !ai["cost"].is_null() {
            return None;
        }
        let key = self.key.as_deref().or_else(|| ai["model"].as_str());
        let missing = key.map_or_else(|| "the answer names no model".to_owned(), |key| format!("no price for `{key}`"));
        let message = format!(
            "`response.ai.cost` is null: {missing} in the config's `ai.prices` or the built-in table of {}; \
             add the model to `ai.prices`, with its `input` and `output` prices in USD per 1M tokens",
            self.table.snapshot
        );
        Some(Failure::new(message).with_code(Code::V5144.to_string()))
    }

    fn price(&self, key: &str) -> Option<&Price> {
        self.program.config.ai_prices.get(key).or_else(|| self.table.get(key))
    }
}

/// `usage` at `price`, in picodollars (D1176): the fresh input tokens at `input`, the cached
/// ones at `cachedInput` and the cache-written ones at `cacheWrite` (each `input` when unset),
/// and the output tokens, reasoning included, at `output`. Input counts hold the cached and
/// cache-written tokens (D1174), so each is billed once. `None` without input and output
/// counts.
#[must_use]
pub fn picodollars(price: &Price, usage: &AiUsage) -> Option<u64> {
    let cached = usage.cached_tokens.unwrap_or_default();
    let written = usage.cache_write_tokens.unwrap_or_default();
    let fresh = usage.input_tokens?.saturating_sub(cached).saturating_sub(written);
    let parts = [
        (fresh, price.input),
        (cached, price.cached_input.unwrap_or(price.input)),
        (written, price.cache_write.unwrap_or(price.input)),
        (usage.output_tokens?, price.output),
    ];
    parts.iter().try_fold(0_u64, |sum, (tokens, rate)| sum.checked_add(tokens.checked_mul(*rate)?))
}

/// `picodollars` in USD, as a JSON number: `1.5e-5` for `15_000_000`.
#[must_use]
pub fn usd(picodollars: u64) -> Value {
    usd_text(picodollars).parse::<f64>().ok().and_then(Number::from_f64).map_or(Value::Null, Value::Number)
}

/// `picodollars` in USD as an exact decimal, with no trailing zeros: `0.000015` for
/// `15_000_000`, `2` for `2_000_000_000_000`.
#[must_use]
pub fn usd_text(picodollars: u64) -> String {
    let text = format!("{}.{:012}", picodollars / PER_USD, picodollars % PER_USD);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
#[path = "price_tests.rs"]
mod tests;
