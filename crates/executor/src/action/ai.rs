//! The `ai` decorator (D1173): an api with an `ai` block is served by its type's runtime, and its
//! `response` root gains `ai`, the answer its format reads from the body or the stream's
//! messages, with what it cost (D1176). A 2xx response that does not fit the format fails the
//! call (V5143).

use std::sync::Arc;

use serde_json::Value;
use vc_diagnostics::Code;
use vc_model::{Action, ActionId, Api, Exchange, Failure, Protocol, RenderedRequest};

use super::descriptors::DescriptorsAt;
use super::protocol::{Bound, ProtocolRuntime};
use super::stream::StreamRuntime;
use crate::Render;
use crate::ai::{AiAnswer, AiFormat, AiFormats, AiMismatch, AiStreamed, Pricing, add_speed, history, usd, with_ids};

/// A runtime whose responses are read as an `ai` api's answers too.
#[derive(Debug)]
pub struct AiRuntime {
    inner: Bound,
    format: Arc<dyn AiFormat>,
    pricing: Option<Pricing>,
}

impl AiRuntime {
    /// `inner`, wrapped when `api` has an `ai` block whose format `formats` has; its answers
    /// are priced by `pricing`, and their `cost` is null without it.
    pub fn wrapped(inner: Bound, api: &Api, (formats, pricing): (&AiFormats, Option<Pricing>)) -> Bound {
        match api.ai.as_ref().and_then(|spec| formats.format(spec)) {
            Some(format) => Arc::new(Self { inner, format, pricing }),
            None => inner,
        }
    }

    /// `response.ai` for `answer`, read from `root` after `sent` went: its `cost`, null without
    /// pricing, and `messages`, the conversation so far (D1353).
    fn ai(&self, root: &Value, (sent, answer): (&[u8], &AiAnswer)) -> Value {
        let cost = self.pricing.as_ref().and_then(|pricing| pricing.cost(answer));
        ai_value(answer, (cost, self.messages(root, (sent, answer))))
    }

    /// The request's conversation and the model's turn, in the provider's shape; null when the
    /// format does not converse or the request or the response does not fit it.
    fn messages(&self, root: &Value, (sent, answer): (&[u8], &AiAnswer)) -> Value {
        let Some(turns) = self.format.turns() else { return Value::Null };
        let Ok(sent) = serde_json::from_slice::<Value>(sent) else { return Value::Null };
        history(turns, (&sent, root, &with_ids(answer.clone(), 1))).unwrap_or(Value::Null)
    }

    /// The answer in `root`.
    fn read(&self, root: &Value) -> Result<AiStreamed, AiMismatch> {
        read(&*self.format, root)
    }
}

/// `response.ai` for `answer`: its JSON, with `cost` in USD (null when unpriced) and
/// `messages`.
pub fn ai_value(answer: &AiAnswer, (cost, messages): (Option<u64>, Value)) -> Value {
    let mut ai = answer.to_json();
    if let Some(object) = ai.as_object_mut() {
        drop(object.insert("cost".to_owned(), cost.map_or(Value::Null, usd)));
        drop(object.insert("messages".to_owned(), messages));
    }
    ai
}

/// The answer `format` reads in `root`, a response root: its stream's messages, marked, when it
/// has them, else its body.
///
/// # Errors
///
/// The format's mismatch.
pub fn read(format: &dyn AiFormat, root: &Value) -> Result<AiStreamed, AiMismatch> {
    root.get("messages").and_then(Value::as_array).map_or_else(
        || {
            let answer = format.whole(root.get("body").unwrap_or(&Value::Null))?;
            Ok(AiStreamed { answer, marks: Vec::new() })
        },
        |messages| {
            let fields: Vec<_> = messages.iter().filter_map(Value::as_object).collect();
            format.stream(&fields)
        },
    )
}

impl ProtocolRuntime for AiRuntime {
    fn protocol(&self) -> Protocol {
        self.inner.protocol()
    }

    fn request(&self, render: &Render<'_>, api: &Api, call: (ActionId, &Action)) -> Result<RenderedRequest, Failure> {
        self.inner.request(render, api, call)
    }

    /// The inner runtime's root with `ai`, the answer and its `cost` or null when the response
    /// does not fit, and `rate` and a stream's token timings (D1175).
    fn response(&self, exchange: &Exchange) -> Value {
        let mut root = self.inner.response(exchange);
        let read = self.read(&root).ok();
        add_speed(&mut root, exchange, read.as_ref());
        let ai = read.map_or(Value::Null, |read| self.ai(&root, (&exchange.request.body, &read.answer)));
        if let Some(object) = root.as_object_mut() {
            drop(object.insert("ai".to_owned(), ai));
        }
        root
    }

    /// The inner runtime's errors; a 2xx response that does not fit the format is V5143. Any
    /// other status is left to the status check: an error body is not meant to fit.
    fn errors(&self, response: &Value) -> Result<Vec<Value>, Failure> {
        let errors = self.inner.errors(response)?;
        let status = response.get("status").and_then(Value::as_u64).unwrap_or_default();
        if !(200..300).contains(&status) || response.get("ai").is_some_and(|ai| !ai.is_null()) {
            return Ok(errors);
        }
        match self.read(response) {
            Ok(_) => Ok(errors),
            Err(mismatch) => {
                Err(Failure::new(format!("The response does not fit `ai.format: {}`: {mismatch}", self.format.name()))
                    .with_code(Code::V5143.to_string()))
            }
        }
    }

    fn stream(&self) -> Option<&dyn StreamRuntime> {
        self.inner.stream()
    }

    fn status(&self, exchange: &Exchange) -> u16 {
        self.inner.status(exchange)
    }

    /// The inner runtime bound to `api`, still read as an `ai` api's.
    fn bind(&self, descriptors: DescriptorsAt<'_>, api: &Api) -> Result<Option<Bound>, Failure> {
        let bound = self.inner.bind(descriptors, api)?;
        let rewrapped =
            |inner| Arc::new(Self { inner, format: Arc::clone(&self.format), pricing: self.pricing.clone() });
        Ok(bound.map(|inner| rewrapped(inner) as Bound))
    }
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
