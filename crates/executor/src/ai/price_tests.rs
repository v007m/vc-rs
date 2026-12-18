use std::sync::Arc;

use serde_json::{Value, json};
use vc_diagnostics::Code;
use vc_model::{Price, PriceTable, Program};

use super::{Pricing, picodollars, usd};
use crate::ai::{AiAnswer, AiUsage};

fn usage(input: u64, cached: Option<u64>, written: Option<u64>, output: u64) -> AiUsage {
    AiUsage {
        input_tokens: Some(input),
        output_tokens: Some(output),
        cached_tokens: cached,
        cache_write_tokens: written,
        reasoning_tokens: None,
    }
}

fn answer(model: &str, usage: AiUsage) -> AiAnswer {
    AiAnswer { model: Some(model.to_owned()), usage, ..AiAnswer::default() }
}

fn pricing(key: Option<&str>, config: &[(&str, Price)]) -> Pricing {
    let mut program = Program::default();
    program.config.ai_prices = config.iter().map(|(model, price)| ((*model).to_owned(), *price)).collect();
    let table = Arc::new(PriceTable::vendored().unwrap());
    Pricing::new(table, Arc::new(program), key.map(str::to_owned))
}

#[test]
fn cached_and_cache_written_tokens_are_billed_once_at_their_own_rates() {
    let haiku =
        Price { input: 1_000_000, output: 5_000_000, cached_input: Some(100_000), cache_write: Some(1_250_000) };
    let cost = picodollars(&haiku, &usage(1_000, Some(600), Some(300), 50));
    assert_eq!(cost, Some(100 * 1_000_000 + 600 * 100_000 + 300 * 1_250_000 + 50 * 5_000_000));
    let plain = Price { cached_input: None, cache_write: None, ..haiku };
    let at_input = picodollars(&plain, &usage(1_000, Some(600), Some(300), 50));
    assert_eq!(at_input, Some(1_000 * 1_000_000 + 50 * 5_000_000), "unset rates bill cache tokens as input");
    let over = picodollars(&haiku, &usage(10, Some(600), None, 0));
    assert_eq!(over, Some(600 * 100_000), "a cached count over the input count bills no fresh tokens");
}

#[test]
fn a_usage_without_input_or_output_counts_has_no_cost() {
    let price = Price { input: 1, output: 1, cached_input: None, cache_write: None };
    let no_output = AiUsage { output_tokens: None, ..usage(1, None, None, 1) };
    let no_input = AiUsage { input_tokens: None, ..usage(1, None, None, 1) };
    assert_eq!((picodollars(&price, &no_output), picodollars(&price, &no_input)), (None, None));
    let huge = Price { input: u64::MAX, ..price };
    assert_eq!(picodollars(&huge, &usage(2, None, None, 0)), None, "an overflow is no cost, not a wrong one");
}

#[test]
fn usd_is_exact_to_the_picodollar() {
    assert_eq!(usd(15_000_000), json!(0.000_015));
    assert_eq!(usd(1), json!(1e-12));
    assert_eq!(usd(2_500_000_000_000), json!(2.5));
    assert_eq!(usd(0), json!(0.0));
}

#[test]
fn the_rendered_price_key_then_the_model_finds_the_price_and_the_config_wins() {
    let mini = answer("gpt-4o-mini-2024-07-18", usage(1_000, Some(200), None, 100));
    let vendored = 800 * 150_000 + 200 * 75_000 + 100 * 600_000;
    assert_eq!(pricing(None, &[]).cost(&mini), Some(vendored));
    let own = Price { input: 1_000_000, output: 1_000_000, cached_input: None, cache_write: None };
    assert_eq!(pricing(None, &[("gpt-4o-mini-2024-07-18", own)]).cost(&mini), Some(1_100 * 1_000_000));
    assert_eq!(pricing(Some("in-house"), &[("in-house", own)]).cost(&mini), Some(1_100 * 1_000_000));
    assert_eq!(pricing(Some("in-house"), &[]).cost(&mini), None, "the key wins over the model");
    assert_eq!(pricing(None, &[]).cost(&answer("mock", mini.usage)), None);
}

#[test]
fn an_unpriced_answer_with_counts_is_v5144_naming_the_key_or_model() {
    let response = |cost: Value, input: Value| json!({"ai": {"model": "mock", "cost": cost, "usage": {"inputTokens": input, "outputTokens": 3}}});
    let warning = pricing(None, &[]).unpriced(&response(Value::Null, json!(5))).unwrap();
    assert_eq!(warning.code, Some(Code::V5144.to_string()));
    assert!(warning.message.starts_with("`response.ai.cost` is null: no price for `mock` in the config's `ai.prices`"));
    let snapshot = PriceTable::vendored().unwrap().snapshot;
    assert!(warning.message.contains(&format!("built-in table of {snapshot}")), "{}", warning.message);
    let keyed = pricing(Some("in-house"), &[]).unpriced(&response(Value::Null, json!(5))).unwrap();
    assert!(keyed.message.contains("no price for `in-house`"));
    assert_eq!(pricing(None, &[]).unpriced(&response(json!(0.1), json!(5))), None, "priced");
    assert_eq!(pricing(None, &[]).unpriced(&response(Value::Null, Value::Null)), None, "nothing to price");
    assert_eq!(pricing(None, &[]).unpriced(&json!({"ai": null})), None, "no answer");
}
