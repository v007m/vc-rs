//! An api's `ai` block (D1150, D1173): how a model's answer is read out of its response.

use serde::{Deserialize, Serialize};

use crate::{Path, PluginFormatRef, Template};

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
    /// `openai-embeddings`: the Embeddings api, read for its vectors (D1243).
    OpenaiEmbeddings,
    /// A format a format plugin adds (D1430): a facet, as [`crate::ScorerName::Plugin`] is, whose
    /// block names the format in [`AiSpec::plugin`]. Its key is never written:
    /// [`AiFormatName::from_key`] never gives it, it is not in [`AiFormatName::ALL`], and it reads
    /// no logprobs or vectors and does not converse.
    Plugin,
}

/// What each format reads and does besides an answer's text (D1242, D1243, D1354): logprobs,
/// vectors, whether it converses (a `loop` can call it again with the history), and the pointer
/// at which a literal body declares its tools, `*` standing for every element. `custom` reads
/// vectors only where its `paths.vectors` says, so it is not listed as reading them.
const READS: [Reads; 6] = [
    Reads {
        format: AiFormatName::OpenaiChat,
        logprobs: true,
        vectors: false,
        declares: Some("/tools/*/function/name"),
    },
    Reads { format: AiFormatName::OpenaiResponses, logprobs: true, vectors: false, declares: Some("/tools/*/name") },
    Reads { format: AiFormatName::Anthropic, logprobs: false, vectors: false, declares: Some("/tools/*/name") },
    Reads {
        format: AiFormatName::Gemini,
        logprobs: true,
        vectors: false,
        declares: Some("/tools/*/functionDeclarations/*/name"),
    },
    Reads { format: AiFormatName::Custom, logprobs: false, vectors: false, declares: None },
    Reads { format: AiFormatName::OpenaiEmbeddings, logprobs: false, vectors: true, declares: None },
];

/// One row of [`READS`]; a format converses exactly when it declares tools.
struct Reads {
    format: AiFormatName,
    logprobs: bool,
    vectors: bool,
    declares: Option<&'static str>,
}

impl AiFormatName {
    /// Every format, in the order the docs list them.
    pub const ALL: [Self; 6] =
        [Self::OpenaiChat, Self::OpenaiResponses, Self::Anthropic, Self::Gemini, Self::Custom, Self::OpenaiEmbeddings];

    /// The `ai.format` value it is written as: `openai-chat`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::OpenaiChat => "openai-chat",
            Self::OpenaiResponses => "openai-responses",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::Custom => "custom",
            Self::OpenaiEmbeddings => "openai-embeddings",
            Self::Plugin => "plugin",
        }
    }

    /// The format written as `key`, as [`AiFormatName::key`] gives it.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.key() == key)
    }

    /// Whether its answers carry the verdict token's top logprobs, which `logprobs: true` weighs.
    #[must_use]
    pub fn reads_logprobs(self) -> bool {
        self.reads().is_some_and(|reads| reads.logprobs)
    }

    /// Whether its answers carry embedding vectors, which an `embedding` score compares.
    #[must_use]
    pub fn reads_vectors(self) -> bool {
        self.reads().is_some_and(|reads| reads.vectors)
    }

    /// Whether a `loop` can converse with it: append the model's turn and the replies to the
    /// request and ask again (D1354).
    #[must_use]
    pub fn converses(self) -> bool {
        self.declares().is_some()
    }

    /// The pointer at which a literal request body names the tools the model may call, `*`
    /// standing for every element: `/tools/*/function/name`; `None` on a format that does not
    /// converse.
    #[must_use]
    pub fn declares(self) -> Option<&'static str> {
        self.reads().and_then(|reads| reads.declares)
    }

    fn reads(self) -> Option<&'static Reads> {
        READS.iter().find(|reads| reads.format == self)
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
    /// The format plugin and format an [`AiFormatName::Plugin`] block names; `None` for the
    /// built-in formats (D1430).
    #[serde(default)]
    pub plugin: Option<PluginFormatRef>,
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
    /// `vectors`: an embeddings answer's vectors, a list of lists of numbers, one per text
    /// (D1243).
    pub vectors: Option<Path>,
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

    #[test]
    fn only_the_chat_formats_read_logprobs_and_only_embeddings_read_vectors() {
        let reading = |reads: fn(AiFormatName) -> bool| {
            AiFormatName::ALL.into_iter().filter(|format| reads(*format)).collect::<Vec<_>>()
        };
        let logprobs = [AiFormatName::OpenaiChat, AiFormatName::OpenaiResponses, AiFormatName::Gemini];
        assert_eq!(reading(AiFormatName::reads_logprobs), logprobs);
        assert_eq!(reading(AiFormatName::reads_vectors), [AiFormatName::OpenaiEmbeddings]);
        assert!(super::READS.iter().map(|reads| reads.format).eq(AiFormatName::ALL), "one row per format, in order");
    }

    #[test]
    fn the_four_chat_formats_converse_and_name_where_their_tools_are_declared() {
        let conversing: Vec<_> = AiFormatName::ALL.into_iter().filter(|format| format.converses()).collect();
        let chat =
            [AiFormatName::OpenaiChat, AiFormatName::OpenaiResponses, AiFormatName::Anthropic, AiFormatName::Gemini];
        assert_eq!(conversing, chat);
        assert_eq!(AiFormatName::OpenaiChat.declares(), Some("/tools/*/function/name"));
        assert_eq!(AiFormatName::Gemini.declares(), Some("/tools/*/functionDeclarations/*/name"));
        assert_eq!(AiFormatName::Custom.declares(), None);
    }

    #[test]
    fn the_plugin_facet_is_never_written_reads_nothing_more_and_does_not_converse() {
        let plugin = AiFormatName::Plugin;
        assert!(!AiFormatName::ALL.contains(&plugin));
        assert_eq!(plugin.key(), "plugin");
        assert_eq!(AiFormatName::from_key("plugin"), None);
        assert!(!plugin.reads_logprobs() && !plugin.reads_vectors() && !plugin.converses());
        assert_eq!(plugin.declares(), None);
    }

    #[test]
    fn a_block_written_before_format_plugins_reads_with_no_plugin() {
        let spec: super::AiSpec = serde_json::from_str(r#"{"format":"Gemini","price":null,"paths":null}"#).unwrap();
        assert_eq!((spec.format, spec.plugin), (AiFormatName::Gemini, None));
        let named = super::AiSpec {
            plugin: Some(crate::PluginFormatRef { plugin: "geminiArray".into(), name: "gemini-array".into() }),
            format: AiFormatName::Plugin,
            ..spec
        };
        let back: super::AiSpec = serde_json::from_value(serde_json::to_value(&named).unwrap()).unwrap();
        assert_eq!(back, named);
    }
}
