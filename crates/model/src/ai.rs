//! An api's `ai` block (D1150, D1173): how a model's answer is read out of its response.

use serde::{Deserialize, Serialize};

use crate::{Path, Template};

/// How an `ai` api's answer is read: one entry of the executor's format registry, written as
/// `ai.format` (D1173).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum AiFormatName {
    /// `openai-chat`: the Chat Completions api, and the many servers that copy it.
    OpenaiChat,
    /// `openai-responses`: the Responses api.
    OpenaiResponses,
    /// `anthropic`: the Anthropic Messages api.
    Anthropic,
    /// `gemini`: Gemini `generateContent` and `streamGenerateContent?alt=sse`.
    Gemini,
    /// `custom`: a whole JSON body read through the block's `paths`; never a stream.
    Custom,
}

impl AiFormatName {
    /// Every format, in the order the docs list them.
    pub const ALL: [Self; 5] = [Self::OpenaiChat, Self::OpenaiResponses, Self::Anthropic, Self::Gemini, Self::Custom];

    /// The `ai.format` value it is written as: `openai-chat`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::OpenaiChat => "openai-chat",
            Self::OpenaiResponses => "openai-responses",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::Custom => "custom",
        }
    }

    /// The format written as `key`, as [`AiFormatName::key`] gives it.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.key() == key)
    }
}

/// An api's `ai` block, its file's keys under its own (D1173).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct AiSpec {
    /// `format`: how the answer is read.
    pub format: AiFormatName,
    /// `price`: the price table's key; `None` prices by `response.ai.model` (D1176).
    pub price: Option<Template>,
    /// `paths`: where a `custom` body holds each part; `None` on every other format.
    pub paths: Option<AiPaths>,
}

/// A `custom` format's `paths`, written as `body.match` keys are, without `$` (D860).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct AiPaths {
    /// `text`: the answer's text.
    pub text: Path,
    /// `finishReason`.
    pub finish_reason: Option<Path>,
    /// `contexts`: the documents the answer drew on, a list or one value per `[*]` match.
    pub contexts: Option<Path>,
    /// `model`: the model that answered (D1171).
    pub model: Option<Path>,
    /// `toolCalls`: the tool calls the answer asks for.
    pub tool_calls: Option<ToolCallPaths>,
    /// `usage`: where each token count sits.
    pub usage: UsagePaths,
}

/// Where a `custom` body holds its tool calls: `each` finds them, and the rest is read in each.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ToolCallPaths {
    /// `each`: the tool calls, usually ending in `[*]`.
    pub each: Path,
    /// `name`: the tool's name, in one call.
    pub name: Path,
    /// `args`: its arguments, in one call; JSON text is parsed.
    pub args: Path,
    /// `id`: the call's ID, in one call, that a tool result answers (D1171).
    pub id: Option<Path>,
}

/// Where a `custom` body holds its token counts; a count with no path is null.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct UsagePaths {
    /// `inputTokens`, cached and cache-write tokens included (D1174).
    pub input_tokens: Option<Path>,
    /// `outputTokens`, reasoning tokens included (D1174).
    pub output_tokens: Option<Path>,
    /// `cachedTokens`: input tokens read from the cache.
    pub cached_tokens: Option<Path>,
    /// `cacheWriteTokens`: input tokens written to the cache (D1171).
    pub cache_write_tokens: Option<Path>,
    /// `reasoningTokens`.
    pub reasoning_tokens: Option<Path>,
}

#[cfg(test)]
mod tests {
    use super::AiFormatName;

    #[test]
    fn each_format_reads_back_from_its_key() {
        for format in AiFormatName::ALL {
            assert_eq!(AiFormatName::from_key(format.key()), Some(format));
        }
        assert_eq!(AiFormatName::from_key("openai"), None);
    }
}
