//! How an `ai` api's answer is read (D1173, D1174): one [`AiFormat`] per provider, each a pure
//! parse of a whole body or a stream's messages into one normalised [`AiAnswer`], found by name
//! in the [`AiFormats`] registry.

mod anthropic;
mod custom;
#[cfg(test)]
mod fixtures;
mod gemini;
mod logprobs;
mod normalise;
mod openai_chat;
mod openai_embeddings;
mod openai_responses;
mod plugin;
mod price;
mod registry;
mod speed;
mod stats;
mod turns;

use std::fmt;

use serde_json::{Map, Value, json};

pub use logprobs::{TokenLogprob, weighted};
pub use plugin::{
    FormatPlugin, METHOD as FORMAT_READ, PluginFormats, answer as format_answer, response as format_response,
    sent as format_params,
};
pub use price::{Pricing, usd, usd_text};
pub use registry::{AiFormatFactory, AiFormats};
pub use speed::add_speed;
pub use stats::AiStats;
pub use stats::picodollars as usd_picodollars;
pub use turns::{AiTurns, Line, ToolReply, TurnReply, generic_lines, history, line_text, next_body, with_ids};

/// Reads one provider's answer. Pure: it never sees time, I/O or the network.
pub trait AiFormat: fmt::Debug + Send + Sync {
    /// The `ai.format` this reads: `openai-chat`.
    fn name(&self) -> &'static str;
    /// The answer in a whole (not streamed) JSON body.
    ///
    /// # Errors
    ///
    /// A mismatch when `body` is not one this format answers with.
    fn whole(&self, body: &Value) -> Result<AiAnswer, AiMismatch>;
    /// The answer rebuilt from a stream's messages, in order, each its `fields` as on
    /// `response.messages`.
    ///
    /// # Errors
    ///
    /// A mismatch when the messages are not a stream this format answers with, or one reports an
    /// error.
    fn stream(&self, messages: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch>;
    /// How this format carries a conversation on (D1350); `None` when it cannot, so `loop` does
    /// not fit it and `response.ai.messages` is null.
    fn turns(&self) -> Option<&dyn AiTurns> {
        None
    }
}

/// The normalised answer, as `response.ai` reads it (D1174).
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct AiAnswer {
    /// Every piece of answer text in order; reasoning is left out.
    pub text: String,
    /// The tools the model called, in order.
    pub tool_calls: Vec<AiToolCall>,
    /// The retrieved contexts; empty for the built-in formats.
    pub contexts: Vec<Value>,
    /// The embeddings, one per text sent, in order (D1243); empty but for an embeddings format.
    /// An `embedding` score reads them; `response.ai` does not show them.
    pub vectors: Vec<Vec<f64>>,
    /// Each answer token's log probability and top alternatives, when the provider sent them
    /// (D1242); a judge's `logprobs: true` weighs them. `response.ai` does not show them.
    pub logprobs: Option<Vec<TokenLogprob>>,
    /// `stop`, `length`, `tool_calls` or `content_filter`; any other value as the provider sent it.
    pub finish_reason: Option<String>,
    /// The token counts.
    pub usage: AiUsage,
    /// The model that answered.
    pub model: Option<String>,
}

impl AiAnswer {
    /// The answer as `response.ai` reads it (D1171): `text`, `toolCalls`, `contexts`,
    /// `finishReason`, `model` and `usage`, each count null where the provider sent none.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let calls: Vec<_> =
            self.tool_calls.iter().map(|call| json!({"id": call.id, "name": call.name, "args": call.args})).collect();
        let usage = &self.usage;
        json!({
            "text": self.text,
            "toolCalls": calls,
            "contexts": self.contexts,
            "finishReason": self.finish_reason,
            "model": self.model,
            "usage": {
                "inputTokens": usage.input_tokens,
                "outputTokens": usage.output_tokens,
                "cachedTokens": usage.cached_tokens,
                "cacheWriteTokens": usage.cache_write_tokens,
                "reasoningTokens": usage.reasoning_tokens,
            },
        })
    }
}

/// One tool the model called.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct AiToolCall {
    /// The provider's id for the call, which a tool result names.
    pub id: Option<String>,
    /// The tool's name.
    pub name: String,
    /// Its arguments: an object, or the text sent when it is not JSON.
    pub args: Value,
}

/// The token counts; `None` where the provider sent none (D1174).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct AiUsage {
    /// Every token the model read, cached and cache-written ones included.
    pub input_tokens: Option<u64>,
    /// Every token it wrote, reasoning included.
    pub output_tokens: Option<u64>,
    /// The input tokens read from the cache.
    pub cached_tokens: Option<u64>,
    /// The input tokens written to the cache.
    pub cache_write_tokens: Option<u64>,
    /// The output tokens spent reasoning.
    pub reasoning_tokens: Option<u64>,
}

/// A stream's answer, and what each of its messages carried, in the order they came.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct AiStreamed {
    /// The answer rebuilt from the messages.
    pub answer: AiAnswer,
    /// One mark per message.
    pub marks: Vec<AiMark>,
}

/// What one streamed message carried, which the token timings read (D1175).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AiMark {
    /// No token: a role, the usage, a ping or `[DONE]`.
    Nothing,
    /// Reasoning or thinking text.
    Reasoning,
    /// Answer text or a piece of a tool call.
    Answer,
}

/// Where a response stops fitting its format.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AiMismatch {
    /// The place in the `response` root: `body.choices` or `messages[2].data`.
    pub path: String,
    /// What the format expected there.
    pub expected: &'static str,
    /// The provider's own error message, when it sent one.
    pub message: Option<String>,
}

impl AiMismatch {
    /// `expected` was not found at `path`.
    #[must_use]
    pub fn new(path: impl Into<String>, expected: &'static str) -> Self {
        Self { path: path.into(), expected, message: None }
    }

    /// The error the provider sent at `path`, in `error.message` of `error`'s value.
    #[must_use]
    pub fn reported(path: impl Into<String>, error: &Value) -> Self {
        let message = error["message"].as_str().map_or_else(|| error.to_string(), str::to_owned);
        Self { path: path.into(), expected: "an answer, not an error", message: Some(message) }
    }
}

impl fmt::Display for AiMismatch {
    /// `` `body.choices`: expected a list of choices ``, and the provider's message after it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`: expected {}", self.path, self.expected)?;
        self.message.as_ref().map_or(Ok(()), |message| write!(f, "; the provider said: {message}"))
    }
}
