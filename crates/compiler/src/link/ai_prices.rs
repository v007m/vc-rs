//! The config's `ai.prices` (D1176): each model's prices, in USD per 1M tokens, over the built-in
//! table's. A price is a plain number of at least 0, read exactly into micro-USD; any other value
//! is V2302.

use std::collections::BTreeMap;

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{Price, micros};
use vc_parser::{Node, ScalarKind};

use super::project::Project;

/// V2302 at each price in the config's `ai.prices` that is not a number of at least 0.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let Some(config) = project.config() else { return Diagnostics::default() };
    let mut diagnostics = Diagnostics::new();
    for model in rows(config.root) {
        let numbers = Price::KEYS.iter().filter_map(|key| model.value.get(key).map(|node| (*key, node)));
        for (key, node) in numbers.filter(|(_, node)| usd(node).is_none()) {
            diagnostics.push(not_a_price(&model.key, key, node));
        }
    }
    diagnostics
}

/// The prices the config's `root` writes, by model; a model with a price that does not read is
/// left out, as [`check`] reports it.
pub fn read(root: &Node) -> BTreeMap<String, Price> {
    rows(root).filter_map(|model| Some((model.key.clone(), price(&model.value)?))).collect()
}

fn rows(root: &Node) -> impl Iterator<Item = &vc_parser::Entry> {
    let prices = root.get("ai").and_then(|ai| ai.get("prices"));
    prices.map(Node::entries).unwrap_or_default().iter()
}

fn price(row: &Node) -> Option<Price> {
    let optional = |key: &str| row.get(key).map_or(Some(None), |node| usd(node).map(Some));
    Some(Price {
        input: usd(row.get("input")?)?,
        output: usd(row.get("output")?)?,
        cached_input: optional("cachedInput")?,
        cache_write: optional("cacheWrite")?,
    })
}

/// `node`, a written number of USD, in micro-USD.
fn usd(node: &Node) -> Option<u64> {
    let scalar = node.as_scalar().filter(|scalar| matches!(scalar.kind, ScalarKind::Int | ScalarKind::Float))?;
    micros(&scalar.text)
}

fn not_a_price(model: &str, key: &str, node: &Node) -> Diagnostic {
    let message = format!("`ai.prices.{model}.{key}` takes a number of USD per 1M tokens");
    Diagnostic::new(Code::V2302, node.span, message)
        .label("not a price")
        .help(format!("write a number of at least 0, such as `{key}: 2.5` for $2.50 per 1M tokens"))
}

#[cfg(test)]
#[path = "ai_prices_tests.rs"]
mod tests;
