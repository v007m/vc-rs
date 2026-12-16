//! The `ai` block's conventions (D1176). V4022: a literal `ai.price` that neither the built-in
//! price table nor the config's `ai.prices` has, so the api's `response.ai.cost` stays null; a
//! close model name is offered as a fix. A `price` with `${…}` is priced at run time (V5144).

use vc_diagnostics::{Code, Diagnostic, TextEdit};
use vc_model::{FileKind, PriceTable};
use vc_parser::Node;

use super::{Lint, LintCx};
use crate::link;
use crate::suggest;

/// Reports each literal `ai.price` that names no known model.
pub struct UnknownPrices;

impl Lint for UnknownPrices {
    fn code(&self) -> Code {
        Code::V4022
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let table = PriceTable::vendored().unwrap_or_default();
        let config = &cx.program.config.ai_prices;
        let known: Vec<&str> = table.models.keys().chain(config.keys()).map(String::as_str).collect();
        written_prices(cx)
            .filter_map(|node| Some((node, node.as_str()?)))
            .filter(|(_, price)| !price.contains("${") && !known.contains(price))
            .map(|(node, price)| unknown(node, price, &known))
            .collect()
    }
}

/// Every `price` written in an api file's `ai` block or an api's.
fn written_prices<'a>(cx: &'a LintCx<'_, '_>) -> impl Iterator<Item = &'a Node> {
    let files = cx.project.sources.iter().filter(|source| source.kind == FileKind::Api);
    files.flat_map(|source| {
        let apis = link::list(source.root, "apis").iter();
        std::iter::once(source.root).chain(apis).filter_map(|node| node.get("ai")?.get("price"))
    })
}

/// V4022 at `node`, the price `price`, with a fix when one known model is close.
fn unknown(node: &Node, price: &str, known: &[&str]) -> Diagnostic {
    let message = format!("`ai.price: {price}` names a model with no price");
    let diagnostic = Diagnostic::new(Code::V4022, node.span, message)
        .label("not in the built-in table or `ai.prices`")
        .help(format!("the api's `response.ai.cost` is null; add `{price}` to the config's `ai.prices`"));
    match nearest(price, known).as_slice() {
        [one] if node.span.byte_range().len() == price.len() => {
            let edit = TextEdit::replace(node.span, *one);
            diagnostic.help(format!("did you mean `{one}`?")).fix(suggest::fix(
                format!("Write `{one}`"),
                vec![edit],
                false,
            ))
        }
        [one] => diagnostic.help(format!("did you mean `{one}`?")),
        [] => diagnostic,
        several => diagnostic.help(format!("did you mean one of {}?", suggest::quoted(several))),
    }
}

/// The known models nearest to `price`, of those close to it: many model names are a few edits
/// apart (`gpt-4o-mini`, `gpt-5-mini`), so only the nearest are offered.
fn nearest<'a>(price: &str, known: &[&'a str]) -> Vec<&'a str> {
    let distance = |model: &str| strsim::damerau_levenshtein(&price.to_lowercase(), &model.to_lowercase());
    let close = suggest::close(price, known.iter().copied());
    let best = close.first().map(|model| distance(model));
    close.into_iter().filter(|model| Some(distance(model)) == best).collect()
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
