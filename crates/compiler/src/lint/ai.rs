//! The `ai` block's conventions (D1176). V4022: a literal `ai.price` that neither the built-in
//! price table nor the config's `ai.prices` has, so the api's `response.ai.cost` stays null; a
//! close model name is offered as a fix. A `price` with `${…}` is priced at run time (V5144).
//! V4023: an `http` api with an `ai` block that asks for a stream (`stream: true` in its body,
//! or a path ending in `:streamGenerateContent`), whose answer its format cannot read whole; the
//! fix makes it `type: sse` (D1173). A plugin's format is skipped: it may read a streamed array
//! whole (D1431).

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_model::{AiFormatName, FileKind, PriceTable, Protocol};
use vc_parser::{Node, ScalarKind};

use super::{Lint, LintCx};
use crate::link::{self, Source};
use crate::suggest;

/// Where Gemini's streaming method sits at the end of a path.
const GEMINI_STREAM: &str = ":streamGenerateContent";

/// Reports each literal `ai.price` that names no known model.
pub struct UnknownPrices;

impl Lint for UnknownPrices {
    fn code(&self) -> Code {
        Code::V4022
    }

    /// The built-in table is read only when a literal price is written.
    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let literal = written_prices(cx).filter_map(|node| Some((node, node.as_str()?)));
        let written: Vec<(&Node, &str)> = literal.filter(|(_, price)| !price.contains("${")).collect();
        if written.is_empty() {
            return Vec::new();
        }
        let table = PriceTable::vendored().unwrap_or_default();
        let config = &cx.program.config.ai_prices;
        let known: Vec<&str> = table.models.keys().chain(config.keys()).map(String::as_str).collect();
        let unknown_prices = written.into_iter().filter(|(_, price)| !known.contains(price));
        unknown_prices.map(|(node, price)| unknown(node, price, &known)).collect()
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

/// Reports each `http` api with an `ai` block that asks for a streamed answer.
pub struct StreamsOverHttp;

impl Lint for StreamsOverHttp {
    fn code(&self) -> Code {
        Code::V4023
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for source in cx.project.sources.iter().filter(|source| source.kind == FileKind::Api) {
            for api in link::list(source.root, "apis") {
                let Some(asked) = streamed(api) else { continue };
                if cx.project.protocol(source.root, api) == Protocol::Http && built_in(cx, source, api) {
                    found.push(over_http(source, api, asked));
                }
            }
        }
        found
    }
}

/// Whether `api` reads an `ai` block whose format is not a plugin's, which may read a streamed
/// array whole.
fn built_in(cx: &LintCx<'_, '_>, source: &Source<'_>, api: &Node) -> bool {
    let blocks = link::ai_blocks(cx.project, source, api);
    let ai = blocks.is_some_and(|blocks| blocks.iter().any(Option::is_some));
    ai && link::ai_spec(cx.project, source, api).is_none_or(|spec| spec.format != AiFormatName::Plugin)
}

/// Where `api` asks for a stream: `stream: true` in its body, or a path ending in
/// `:streamGenerateContent`, before any query.
fn streamed(api: &Node) -> Option<&Node> {
    let on = |node: &&Node| node.as_scalar().is_some_and(|flag| flag.kind == ScalarKind::Bool && flag.text == "true");
    let flag = api.get("body").and_then(|body| body.get("stream")).filter(on);
    let gemini = |node: &&Node| {
        node.as_str().and_then(|path| path.split('?').next()).is_some_and(|path| path.ends_with(GEMINI_STREAM))
    };
    flag.or_else(|| api.get("path").filter(gemini))
}

/// V4023 at `asked`, with the fix that makes `api` an `sse` one.
fn over_http(source: &Source<'_>, api: &Node, asked: &Node) -> Diagnostic {
    let message = "an `http` api with an `ai` block asks for a streamed answer".to_owned();
    let diagnostic = Diagnostic::new(Code::V4023, asked.span, message)
        .label("asks for a stream")
        .help("an `http` api reads the body whole, so its `ai.format` cannot read the stream; make the api `type: sse`, or stop asking for a stream");
    match to_sse(source, api) {
        Some(edit) => diagnostic.fix(Fix::certain("Make the api `type: sse`", vec![edit])),
        None => diagnostic,
    }
}

/// The edit that writes `type: sse` on `api`: over its own `type`, else as its first key. An api
/// written as a flow map gets none.
fn to_sse(source: &Source<'_>, api: &Node) -> Option<TextEdit> {
    if let Some(typed) = api.entry("type") {
        return Some(TextEdit::replace(typed.value.span, "sse"));
    }
    link::first_key(source, api, "type: sse")
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
