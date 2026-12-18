//! What a looped call's conversation held (D1355, D1368): each model turn, the tools it called
//! and what they gave back, and the totals. It is the one source of `response.ai.turns`,
//! `response.ai.toolCalls` and `response.ai.loop`, and of the transcript reports show. Usage is
//! the `response.ai.usage` object and every number a [`Number`], so an event that carries one
//! stays `Eq`.

use serde::{Deserialize, Serialize};
use serde_json::{Number, Value, json};

use crate::{Stopped, ToolKind};

/// A whole conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Transcript {
    /// Why it stopped.
    pub stopped: Stopped,
    /// The wall time from the first send to the last answer, tools included, in ms.
    pub elapsed_ms: u64,
    /// The last user text of the first request, as the format reads it.
    pub opening: Option<String>,
    /// One per model call, in order.
    pub turns: Vec<TranscriptTurn>,
    /// Each token count summed over the turns, as `response.ai.usage` holds it; a count is null
    /// when no turn sent it.
    pub usage: Value,
    /// The turns' cost summed; null when any turn's is (D1355).
    pub cost: Option<Number>,
    /// What the simulated user spent (E8b); never added to the totals above.
    pub user: Option<UserSpend>,
}

/// One model turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct TranscriptTurn {
    /// Its exchange's position among the action's exchanges.
    pub exchange: u32,
    /// The answer's text.
    pub text: String,
    /// `finishReason`.
    pub finish_reason: Option<String>,
    /// The model that answered.
    pub model: Option<String>,
    /// The exchange's total time, in ms.
    pub elapsed_ms: u64,
    /// The time to the first answer token of a streamed turn, in ms.
    pub first_token_ms: Option<u64>,
    /// The turn's `response.ai.usage`.
    pub usage: Value,
    /// The turn's cost; null when it could not be priced.
    pub cost: Option<Number>,
    /// The tools it called, in call order, with what each gave back.
    pub tools: Vec<ToolRecord>,
    /// The simulated user's reply to this answer (E8b).
    pub user: Option<UserLine>,
}

/// One tool call and its result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ToolRecord {
    /// The provider's call id, or `vc_<turn>_<n>` when it sent none.
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// Its arguments: an object, or the text when they are not JSON.
    pub args: Value,
    /// What the model was sent.
    pub result: Value,
    /// Why the model got an error result; `None` when it got a result.
    pub error: Option<String>,
    /// The entry that answered it; `None` for a tool no entry answers (D1360).
    pub kind: Option<ToolKind>,
    /// The exchange of a `call:` tool's request, among the action's exchanges.
    pub exchange: Option<u32>,
}

/// A simulated user's reply (E8b).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct UserLine {
    /// What it wrote.
    pub text: String,
    /// Its `usage`.
    pub usage: Value,
    /// Its cost.
    pub cost: Option<Number>,
}

/// What the simulated user spent over a conversation (E8b).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct UserSpend {
    /// The replies it wrote.
    pub turns: u32,
    /// Its token counts summed.
    pub usage: Value,
    /// Its cost summed; null when any reply's is.
    pub cost: Option<Number>,
}

impl Transcript {
    /// The parts of `response.ai` a looped call adds (D1355): `turns`, `toolCalls` (every call
    /// of every turn, with its `turn`, `result` and `error`) and `loop`.
    #[must_use]
    pub fn to_ai_json(&self) -> Value {
        let calls = self.turns.iter().zip(1_u32..).flat_map(|(turn, at)| turn.tools.iter().map(move |t| t.to_json(at)));
        let spent = self.user.as_ref().map(|user| json!({"turns": user.turns, "usage": user.usage, "cost": user.cost}));
        json!({
            "turns": self.turns.iter().map(TranscriptTurn::to_json).collect::<Vec<_>>(),
            "toolCalls": calls.collect::<Vec<_>>(),
            "loop": {"stopped": self.stopped.key(), "elapsed": self.elapsed_ms, "user": spent},
        })
    }

    /// How many tool calls it held.
    #[must_use]
    pub fn tool_calls(&self) -> usize {
        self.turns.iter().map(|turn| turn.tools.len()).sum()
    }

    /// The conversation as a run that keeps no bodies keeps it (D1367): its opening, texts,
    /// arguments, results and user lines left out, and each error's reason emptied, so a call
    /// that failed still reads as failed. The stop word, names, ids, counts, timing, usage and
    /// cost stay.
    #[must_use]
    pub fn without_texts(mut self) -> Self {
        self.opening = None;
        for turn in &mut self.turns {
            turn.text = String::new();
            if let Some(user) = turn.user.as_mut() {
                user.text = String::new();
            }
            for tool in &mut turn.tools {
                (tool.args, tool.result) = (Value::Null, Value::Null);
                tool.error = tool.error.as_ref().map(|_| String::new());
            }
        }
        self
    }
}

impl TranscriptTurn {
    /// The turn as `response.ai.turns[i]` reads it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let calls: Vec<_> =
            self.tools.iter().map(|tool| json!({"id": tool.id, "name": tool.name, "args": tool.args})).collect();
        let user = self.user.as_ref().map(|line| json!({"text": line.text, "usage": line.usage, "cost": line.cost}));
        json!({
            "text": self.text,
            "toolCalls": calls,
            "finishReason": self.finish_reason,
            "model": self.model,
            "usage": self.usage,
            "cost": self.cost,
            "timing": {"total": self.elapsed_ms, "firstToken": self.first_token_ms},
            "user": user,
        })
    }
}

impl ToolRecord {
    /// The call as `response.ai.toolCalls[i]` reads it, asked for in model turn `turn`.
    #[must_use]
    pub fn to_json(&self, turn: u32) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "args": self.args,
            "turn": turn,
            "result": self.result,
            "error": self.error,
        })
    }
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod tests;
