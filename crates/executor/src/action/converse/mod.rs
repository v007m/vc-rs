//! A looped call (D1349, D1353): its turns, decided by a `ConversationWorkflow` in the call's own
//! task. The shell sends each model turn through the call's flight, runs the tools the machine
//! asks for through the [`ToolRunners`](tools::ToolRunners) registry, and gives the call one
//! answer: the last turn's exchange, the conversation before it and the whole conversation's
//! `response.ai`. With `loop.user`, a simulated user answers each plain reply (E8b, D1371). The
//! call's checks, saves and cleanup then run once, on that answer.

mod answer;
mod hear;
mod shell;
mod stopped;
mod tool_call;
mod tools;
mod turn;
mod user;

use std::sync::Arc;

use vc_diagnostics::Code;
use vc_model::{AgentLoop, Failure};

use super::ActionRequest;
use super::stream_call::Asked;
use crate::AiFormat;

pub use shell::run;
pub use stopped::{defaulted, worded};
pub use tool_call::tool_actions;

/// A looped call: the request that runs it, what it asks, its `loop`, and the format its api's
/// answers are read and carried on in.
#[derive(Clone)]
pub struct Looped<'a> {
    /// The request running the looped call.
    pub request: &'a ActionRequest,
    /// The step and the api it calls.
    pub asked: Asked<'a>,
    /// Its `loop`, with the merged `tools`.
    pub spec: &'a AgentLoop,
    /// The api's `ai.format`.
    pub format: Arc<dyn AiFormat>,
}

/// The conversation cannot go on: `why` (V5156).
pub fn broke(why: &str) -> Failure {
    Failure::new(format!("the conversation could not go on: {why}")).with_code(Code::V5156.to_string())
}

/// The failure of a looped call whose api's format cannot converse, which `vc check` refuses
/// (V2224) and so only a program built by hand reaches.
pub fn unfit() -> Failure {
    broke("the api's `ai.format` cannot carry a conversation on")
}

#[cfg(test)]
#[path = "converse_tests.rs"]
mod tests;
