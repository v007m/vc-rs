//! What a model's tokens cost (D1176): the vendored price table, drawn from `LiteLLM`'s (MIT, see
//! `NOTICE`), and the prices `ai.prices` in the config writes over it. A price is USD per 1M
//! tokens, held as whole micro-USD so that a cost, micro-USD per 1M tokens times tokens, is an
//! exact count of picodollars.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ModelError;

/// One model's prices, each in micro-USD per 1M tokens (`0.15` USD is `150_000`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Price {
    /// `input`: a fresh input token.
    pub input: u64,
    /// `output`: an output token, reasoning tokens included (D1174).
    pub output: u64,
    /// `cachedInput`: an input token read from the cache; `None` bills it as `input`.
    pub cached_input: Option<u64>,
    /// `cacheWrite`: an input token written to the cache; `None` bills it as `input`.
    pub cache_write: Option<u64>,
}

impl Price {
    /// The keys a price is written with, in the order the docs list them.
    pub const KEYS: [&'static str; 4] = ["input", "output", "cachedInput", "cacheWrite"];

    /// The price `object` writes, its numbers in USD per 1M tokens; `None` when `input` or
    /// `output` is missing or a number is not one [`micros`] reads.
    fn from_json(object: &Value) -> Option<Self> {
        let read = |key: &str| object.get(key).map(|number| micros(&number.to_string()));
        let optional = |key: &str| read(key).map_or(Some(None), |found| found.map(Some));
        Some(Self {
            input: read("input")??,
            output: read("output")??,
            cached_input: optional("cachedInput")?,
            cache_write: optional("cacheWrite")?,
        })
    }
}

/// The vendored price table (D1176): where its rows come from and when they were taken.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PriceTable {
    /// The day the rows were taken: `2026-12-16`.
    pub snapshot: String,
    /// The file the rows were taken from, at one commit.
    pub source: String,
    /// Each model's prices, by the name its api answers with.
    pub models: BTreeMap<String, Price>,
}

impl PriceTable {
    /// The table built into Vibranium.
    ///
    /// # Errors
    ///
    /// [`ModelError::BadPriceTable`] when the built-in file does not read; a test keeps it readable.
    pub fn vendored() -> Result<Self, ModelError> {
        Self::parse(include_str!("../data/ai-prices.json"))
    }

    /// The table `text` holds, in the vendored file's shape.
    ///
    /// # Errors
    ///
    /// [`ModelError::BadPriceTable`] when `text` is not that shape.
    pub fn parse(text: &str) -> Result<Self, ModelError> {
        let bad = |why: &str| ModelError::BadPriceTable(why.to_owned());
        let file: Value = serde_json::from_str(text).map_err(|error| bad(&error.to_string()))?;
        let field = |key: &str| file.get(key).and_then(Value::as_str).map(str::to_owned);
        let snapshot = field("snapshot").ok_or_else(|| bad("no `snapshot` date"))?;
        let source = field("source").ok_or_else(|| bad("no `source`"))?;
        let rows = file.get("models").and_then(Value::as_object).ok_or_else(|| bad("no `models` map"))?;
        let price = |(model, row): (&String, &Value)| {
            let price = Price::from_json(row).ok_or_else(|| bad(&format!("`{model}` is not a price")))?;
            Ok((model.clone(), price))
        };
        let models = rows.iter().map(price).collect::<Result<_, ModelError>>()?;
        Ok(Self { snapshot, source, models })
    }

    /// The prices of `model`, written exactly as the table has it.
    #[must_use]
    pub fn get(&self, model: &str) -> Option<&Price> {
        self.models.get(model)
    }
}

/// `text`, a number of USD such as `0.075`, `2` or `7.5e-2`, in micro-USD, rounded half up to a
/// whole one; `None` when it is not a plain decimal number of at least 0, or is too large.
#[must_use]
pub fn micros(text: &str) -> Option<u64> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i32>().ok()?),
        None => (text, 0),
    };
    let mantissa = mantissa.strip_prefix('+').unwrap_or(mantissa);
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}");
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let scale = exponent.checked_add(6)?.checked_sub(i32::try_from(fraction.len()).ok()?)?;
    shifted(digits.trim_start_matches('0'), scale)
}

/// The whole number `digits` (no leading zeros) times ten to `scale`, rounded half up.
fn shifted(digits: &str, scale: i32) -> Option<u64> {
    let number = |digits: &str| if digits.is_empty() { Some(0) } else { digits.parse::<u64>().ok() };
    if let Ok(up) = u32::try_from(scale) {
        return number(digits)?.checked_mul(10_u64.checked_pow(up)?);
    }
    let cut = usize::try_from(scale.unsigned_abs()).ok()?;
    let Some(kept) = digits.len().checked_sub(cut) else { return Some(0) };
    let rounds_up = digits.as_bytes().get(kept).is_some_and(|first| *first >= b'5');
    number(digits.get(..kept)?)?.checked_add(u64::from(rounds_up))
}

#[cfg(test)]
#[path = "ai_price_tests.rs"]
mod tests;
