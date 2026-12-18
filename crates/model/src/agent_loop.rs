//! A call's `loop` and its `tools` (D1350, D1357): the conversation a looped call holds with a
//! model, and how vc answers each tool the model calls.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{ActionId, ApiId, Expect, SourceSpan, Template, TemplateValue};

/// A call's `loop`, with its `tools` merged over its api's (D1350, D1357).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct AgentLoop {
    /// `max`: the most calls to the model, the first included (1–100, default 10).
    pub max: u32,
    /// `until`: checks judged on each model turn's own response; when they hold, the loop stops
    /// without running that turn's tools.
    pub until: Option<Expect>,
    /// How vc answers each tool, by name: the call's `tools` over its api's, in that order.
    pub tools: IndexMap<String, Tool>,
    /// `user`: a simulated user that answers the model's final answers (D1371).
    #[serde(default)]
    pub user: Option<SimUser>,
    /// The `loop` block.
    pub span: SourceSpan,
}

/// A loop's `user` (D1371): a second named api that plays the user, asked after each answer
/// that calls no tool, until it writes its stop word or its turns are spent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct SimUser {
    /// `api`: the api that plays the user, asked in its own isolated scope with `prompt` bound.
    pub api: ApiId,
    /// `scenario`: who the user is and what they want, rendered in the looped call's scope.
    pub scenario: Template,
    /// `turns`: the most messages it writes (1–50, default 5).
    pub turns: u32,
    /// `stop`: the word that ends the conversation (default `###STOP###`).
    pub stop: String,
    /// The `user` block.
    pub span: SourceSpan,
}

impl SimUser {
    /// Whether `reply`, trimmed, holds the stop word: the conversation ends there.
    #[must_use]
    pub fn stops(&self, reply: &str) -> bool {
        !self.stop.is_empty() && reply.trim().contains(self.stop.as_str())
    }
}

/// One `tools` entry (D1357).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Tool {
    /// What the model gets back.
    pub source: ToolSource,
    /// The entry.
    pub span: SourceSpan,
}

/// How a tool is answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum ToolSource {
    /// `result`: the same value on every call, rendered with `tool` bound.
    Result(TemplateValue),
    /// `results`: one value per call of the tool, in order; the last repeats.
    Results(Vec<TemplateValue>),
    /// `call`: a project api, run as a nested call.
    Call(ToolCall),
    /// `error`: the model gets an error result with this text.
    Error(Template),
}

impl ToolSource {
    /// The kind of entry it is.
    #[must_use]
    pub const fn kind(&self) -> ToolKind {
        match self {
            Self::Result(_) => ToolKind::Result,
            Self::Results(_) => ToolKind::Results,
            Self::Call(_) => ToolKind::Call,
            Self::Error(_) => ToolKind::Error,
        }
    }
}

/// A `call:` tool (D1359): the compiled call and what the model gets from its response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ToolCall {
    /// The call action, with the entry's `vars`, owned by the looped call's frame.
    pub action: ActionId,
    /// `result`, rendered against the tool's response; `${response.body}` when not written.
    pub result: TemplateValue,
}

/// The kinds of `tools` entry, as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum ToolKind {
    /// `result`.
    Result,
    /// `results`.
    Results,
    /// `call`.
    Call,
    /// `error`.
    Error,
}

impl ToolKind {
    /// Every kind, in the order the docs list them.
    pub const ALL: [Self; 4] = [Self::Result, Self::Results, Self::Call, Self::Error];

    /// The key it is written with.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Result => "result",
            Self::Results => "results",
            Self::Call => "call",
            Self::Error => "error",
        }
    }

    /// The kind written as `key`.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }
}

/// Why a conversation stopped (D1351): `response.ai.loop.stopped`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum Stopped {
    /// The model answered without calling a tool.
    Answered,
    /// `until` held.
    Until,
    /// `max` model calls were made with the model still calling tools (V5153).
    Max,
    /// A turn's status was not a success, or its answer did not fit the format.
    Error,
    /// The simulated user wrote its stop word (E8b).
    User,
    /// The simulated user's turns ran out (E8b).
    Turns,
}

impl Stopped {
    /// Every word, in the order the docs list them.
    pub const ALL: [Self; 6] = [Self::Answered, Self::Until, Self::Max, Self::Error, Self::User, Self::Turns];

    /// The word it is written and reported as.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Answered => "answered",
            Self::Until => "until",
            Self::Max => "max",
            Self::Error => "error",
            Self::User => "user",
            Self::Turns => "turns",
        }
    }

    /// The word written as `key`.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|stopped| stopped.key() == key)
    }
}

/// The limits of a conversation (D1366).
#[derive(Clone, Copy, Debug)]
#[expect(clippy::exhaustive_structs, reason = "a namespace for constants")]
pub struct LoopLimits;

impl LoopLimits {
    /// The most `max` may be.
    pub const MAX_TURNS: u32 = 100;
    /// `max` when not written.
    pub const DEFAULT_MAX: u32 = 10;
    /// The most tool calls one model turn may ask for.
    pub const CALLS_PER_TURN: usize = 32;
    /// The most tool calls one conversation may hold: the scorers' cap.
    pub const CALLS_PER_LOOP: usize = 256;
    /// The most `tools` entries.
    pub const TOOLS: usize = 64;
    /// The largest result a tool may give, in bytes.
    pub const RESULT_BYTES: usize = 256 * 1024;
    /// The largest arguments a model may send one tool, in bytes.
    pub const ARGS_BYTES: usize = 64 * 1024;
    /// The largest request body a later turn may send, in bytes.
    pub const BODY_BYTES: usize = 8 * 1024 * 1024;
    /// The most `user.turns` may be.
    pub const USER_TURNS: u32 = 50;
    /// `user.turns` when not written.
    pub const DEFAULT_USER_TURNS: u32 = 5;
    /// `user.stop` when not written.
    pub const DEFAULT_STOP: &'static str = "###STOP###";
}

/// Whether `name` is a tool name every provider takes: `^[A-Za-z0-9_-]{1,64}$` (D1357).
#[must_use]
pub fn is_tool_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
}

#[cfg(test)]
#[path = "agent_loop_tests.rs"]
mod tests;
