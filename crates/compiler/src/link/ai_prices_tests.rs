use vc_diagnostics::Code;
use vc_model::Price;

use crate::testing::{feed_config, spots};

const APIS: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: chat\n    path: /chat\n";

#[test]
fn the_config_prices_read_exactly_into_micro_usd() {
    let config = "ai:\n  prices:\n    acme-large: {input: 2, output: 8.5, cachedInput: 0.25}\n    acme-tiny: {input: 1e-1, output: 0.4, cacheWrite: 0.125}\n";
    let compiled = feed_config(config, APIS);
    assert_eq!(spots(&compiled), []);
    let prices = &compiled.program.unwrap().config.ai_prices;
    let large = Price { input: 2_000_000, output: 8_500_000, cached_input: Some(250_000), cache_write: None };
    let tiny = Price { input: 100_000, output: 400_000, cached_input: None, cache_write: Some(125_000) };
    assert_eq!(prices.get("acme-large"), Some(&large));
    assert_eq!(prices.get("acme-tiny"), Some(&tiny));
}

#[test]
fn a_price_that_is_not_a_number_of_at_least_0_is_v2302() {
    let config = "ai:\n  prices:\n    acme: {input: cheap, output: -1, cachedInput: '0.5', cacheWrite: [1]}\n";
    let compiled = feed_config(config, APIS);
    let found: Vec<_> =
        compiled.diagnostics.iter().map(|found| (found.code, found.primary.span.start.column)).collect();
    assert_eq!(found, [(Code::V2302, 19), (Code::V2302, 34), (Code::V2302, 51), (Code::V2302, 70)]);
    let first = compiled.diagnostics.iter().next().unwrap();
    assert_eq!(first.message, "`ai.prices.acme.input` takes a number of USD per 1M tokens");
}

#[test]
fn a_price_without_input_or_output_is_v1005() {
    let compiled = feed_config("ai:\n  prices:\n    acme: {input: 1}\n", APIS);
    let codes: Vec<_> = compiled.diagnostics.iter().map(|found| found.code).collect();
    assert_eq!(codes, [Code::V1005]);
}
