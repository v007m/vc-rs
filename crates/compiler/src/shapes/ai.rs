//! The `ai` block of an api or api file (D1150, D1173): how a model's answer is read.

use vc_diagnostics::Code;
use vc_model::AiFormatName;

use super::types;
use super::types::{Naming, Shape, Ty};

/// The values of `ai.format`, in [`AiFormatName::ALL`] order.
const FORMATS: &[&str] = &[
    AiFormatName::OpenaiChat.key(),
    AiFormatName::OpenaiResponses.key(),
    AiFormatName::Anthropic.key(),
    AiFormatName::Gemini.key(),
    AiFormatName::Custom.key(),
    AiFormatName::OpenaiEmbeddings.key(),
];

/// An api's `ai`: a block, or `false` to read no answer where its file's block would apply.
pub const API_AI: Ty = Ty::Either(&[Ty::False, Ty::Obj(ai)]);

shape! {
    /// `ai`: on an api, or on its file as every api's default (D1173).
    ai = Shape::new("aiBlock", "How a model's answer is read from the response, into `response.ai`", &[
        types::key("format", Ty::Pluggable(FORMATS, Naming::FORMAT)).default("the file's; required on one of the two")
            .doc("The provider's answer shape: a whole body, or an `sse` api's stream; `custom` reads whole bodies by `paths`; `openai-embeddings` reads an embeddings api's vectors; a format plugin's format reads whole bodies through the plugin").example("openai-chat"),
        types::key("price", Ty::Template).default("the answer's model")
            .doc("The price table's key the call's cost is worked out with").example("gpt-4o-mini"),
        types::key("paths", Ty::Obj(paths)).doc("Where a `custom` body holds each part; only with `format: custom`"),
    ])
}

shape! {
    /// `ai.paths`: a `custom` body's parts, written as `body.match` paths without `$` (D860).
    paths = Shape::new("aiPaths", "Where a `custom` answer's parts sit in the body, as `body.match` paths", &[
        types::key("text", Ty::Text).missing(Code::V2211).doc("The answer's text").example("answer"),
        types::key("finishReason", Ty::Text).doc("Why the model stopped").example("status"),
        types::key("contexts", Ty::Text).doc("The documents the answer drew on").example("sources[*].text"),
        types::key("model", Ty::Text).doc("The model that answered: the default price key").example("meta.model"),
        types::key("vectors", Ty::Text).doc("An embeddings answer's vectors, one list of numbers per text, which an `embedding` score compares").example("data[*].embedding"),
        types::key("toolCalls", Ty::Obj(tool_calls)).doc("The tool calls the answer asks for"),
        types::key("usage", Ty::Obj(usage)).doc("Where each token count sits"),
    ])
}

shape! {
    /// `ai.paths.toolCalls`: `each` finds the calls; the rest is read inside one.
    tool_calls = Shape::new("aiToolCalls", "Where a `custom` answer's tool calls sit: `each` finds them, the rest is read in each", &[
        types::key("each", Ty::Text).required().doc("The calls, usually ending in `[*]`").example("steps[*]"),
        types::key("name", Ty::Text).required().doc("The tool's name, in one call").example("tool"),
        types::key("args", Ty::Text).required().doc("Its arguments, in one call; JSON text is parsed").example("input"),
        types::key("id", Ty::Text).doc("The call's ID, in one call, that a tool result answers").example("callId"),
    ])
}

shape! {
    /// `ai.paths.usage`: the token counts; one with no path is null.
    usage = Shape::new("aiUsage", "Where a `custom` answer's token counts sit; a count with no path is null", &[
        types::key("inputTokens", Ty::Text).doc("Input tokens, cached and cache-write ones included").example("meta.in"),
        types::key("outputTokens", Ty::Text).doc("Output tokens, reasoning ones included").example("meta.out"),
        types::key("cachedTokens", Ty::Text).doc("Input tokens read from the cache").example("meta.cached"),
        types::key("cacheWriteTokens", Ty::Text).doc("Input tokens written to the cache").example("meta.cacheWrite"),
        types::key("reasoningTokens", Ty::Text).doc("Reasoning tokens").example("meta.reasoning"),
    ])
}
