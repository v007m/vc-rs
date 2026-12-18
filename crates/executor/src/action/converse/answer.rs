//! What a conversation kept as it went (D1355, D1362, D1363): its exchanges with a note each,
//! each model turn for the transcript, and the last turn, from which the next request is built.
//! At its end it gives the transcript and the whole conversation's `response.ai`.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use serde_json::{Map, Number, Value};
use tokio::time::Instant;
use vc_model::{
    CheckResult, Exchange, Failure, Stopped, Tool, ToolRecord, Transcript, TranscriptTurn, UserLine, UserSpend,
};

use super::super::flight::Conversed;
use crate::machine::{Called, ToolOutcome};
use crate::{AiAnswer, ExchangeNote, PendingCleanup, usd};

/// The token counts `response.ai.usage` holds.
const USAGE: [&str; 5] = ["inputTokens", "outputTokens", "cachedTokens", "cacheWriteTokens", "reasoningTokens"];

/// The conversation so far.
#[derive(Default)]
pub struct Log {
    /// When the first request went.
    pub started: Option<Instant>,
    /// When the last answer came.
    pub ended: Option<Instant>,
    /// The last user text of the first request.
    pub opening: Option<String>,
    /// Every exchange, in order: model turns and `call:` tools.
    pub exchanges: Vec<Exchange>,
    /// One per exchange.
    pub notes: Vec<ExchangeNote>,
    /// One per model turn.
    pub turns: Vec<TranscriptTurn>,
    /// Each turn's cost in picodollars; `None` for a turn that could not be priced.
    pub costs: Vec<Option<u64>>,
    /// Every turn's `contexts`, in order.
    pub contexts: Vec<Value>,
    /// The last model turn.
    pub last: Option<Last>,
    /// Whether the last turn's tool calls got their results.
    pub answered: bool,
    /// The warnings so far (V5154, V5155).
    pub warnings: Vec<Failure>,
    /// The cleanups `call:` tools registered that no sink took.
    pub cleanups: Vec<PendingCleanup>,
    /// The last exchange of each `call:` tool of the turn, by the call's index in the turn.
    pub called: BTreeMap<u32, u32>,
    /// What the simulated user booked, was asked and spent; `None` without `loop.user`.
    pub user: Option<UserLog>,
}

/// The simulated user's side of the conversation (D1372).
#[derive(Default)]
pub struct UserLog {
    /// The turns booked on the run's budget.
    pub booked: u32,
    /// How many times it was asked.
    pub asked: u32,
    /// Each reply's cost in picodollars; `None` for one that could not be priced.
    pub costs: Vec<Option<u64>>,
}

/// The last model turn: what carries the conversation on, and what the call's answer keeps.
pub struct Last {
    /// The request body it sent; `None` when it was not JSON.
    pub sent: Option<Value>,
    /// Its response root, as the api's runtime read it, with the turn's own `ai`.
    pub root: Value,
    /// Its answer, each call with an id.
    pub answer: AiAnswer,
    /// A stream turn's `response.exchange` items.
    pub items: Option<Vec<Value>>,
    /// The checks a stream turn's exchange made.
    pub checks: Vec<CheckResult>,
}

impl Log {
    /// Keeps `exchange`, noted as `note`.
    pub fn exchanged(&mut self, exchange: Exchange, note: ExchangeNote) {
        self.exchanges.push(exchange);
        self.notes.push(note);
    }

    /// The position the next exchange takes.
    pub fn next_exchange(&self) -> u32 {
        u32::try_from(self.exchanges.len()).unwrap_or(u32::MAX)
    }

    /// The last turn's records, from the results its calls got, in call order.
    pub fn answer_tools(&mut self, outcomes: &[ToolOutcome], tools: &IndexMap<String, Tool>) {
        if let Some(turn) = self.turns.last_mut() {
            turn.tools = outcomes.iter().map(|outcome| recorded(outcome, tools)).collect();
            for (record, outcome) in turn.tools.iter_mut().zip(outcomes) {
                record.exchange = self.called.get(&outcome.ask.index).copied();
            }
        }
        self.called.clear();
        self.answered = true;
    }

    /// Marks the last turn's calls as not run, when the conversation stopped before they were.
    pub fn close(&mut self, stopped: Stopped) {
        let Some(turn) = self.turns.last_mut().filter(|_| !self.answered) else { return };
        for tool in &mut turn.tools {
            tool.error = Some(format!("not run: the conversation stopped ({})", stopped.key()));
        }
        self.answered = true;
    }

    /// Keeps the simulated user's reply `line`, which cost `cost`, on the turn it answers.
    pub fn heard(&mut self, line: UserLine, cost: Option<u64>) {
        if let Some(user) = self.user.as_mut() {
            user.costs.push(cost);
        }
        if let Some(turn) = self.turns.last_mut() {
            turn.user = Some(line);
        }
    }

    /// The booked user turns not asked, which go back to the budget when the conversation
    /// stops on a failed send.
    pub fn unasked(&self) -> u32 {
        self.user.as_ref().map_or(0, |user| user.booked.saturating_sub(user.asked))
    }

    /// The transcript of the conversation, stopped as `stopped`.
    pub fn transcript(&self, stopped: Stopped) -> Transcript {
        let elapsed = self.started.zip(self.ended).map(|(start, end)| end.saturating_duration_since(start));
        Transcript {
            stopped,
            elapsed_ms: elapsed.map_or(0, |elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)),
            opening: self.opening.clone(),
            turns: self.turns.clone(),
            usage: summed_usage(&self.turns.iter().map(|turn| &turn.usage).collect::<Vec<_>>()),
            cost: summed_cost(&self.costs),
            user: self.user_spend(),
        }
    }

    /// What the simulated user spent: its replies, their usage and their cost.
    fn user_spend(&self) -> Option<UserSpend> {
        let user = self.user.as_ref()?;
        let lines = self.turns.iter().filter_map(|turn| turn.user.as_ref());
        Some(UserSpend {
            turns: u32::try_from(user.costs.len()).unwrap_or(u32::MAX),
            usage: summed_usage(&lines.map(|line| &line.usage).collect::<Vec<_>>()),
            cost: summed_cost(&user.costs),
        })
    }

    /// Everything but the last exchange, with the whole conversation's `ai`, and the last
    /// exchange; `None` when no exchange was made.
    pub fn conversed(mut self, (transcript, ai): (Transcript, Value)) -> (Conversed, Option<Exchange>) {
        let last = self.exchanges.pop();
        let (warnings, cleanups) = (self.warnings, self.cleanups);
        (Conversed { earlier: self.exchanges, notes: self.notes, ai, transcript, warnings, cleanups }, last)
    }
}

/// The record of one tool call; a call no entry answers has no kind (D1360).
pub fn recorded(outcome: &ToolOutcome, tools: &IndexMap<String, Tool>) -> ToolRecord {
    let call = &outcome.ask.call;
    let mut record = unrun(call, tools);
    record.result = outcome.result.clone();
    record.error.clone_from(&outcome.error);
    record
}

/// The record of a call the model made, before it runs.
pub fn unrun(call: &Called, tools: &IndexMap<String, Tool>) -> ToolRecord {
    ToolRecord {
        id: call.id.clone(),
        name: call.name.clone(),
        args: call.args.clone(),
        result: Value::Null,
        error: None,
        kind: tools.get(&call.name).map(|tool| tool.source.kind()),
        exchange: None,
    }
}

/// The whole conversation's `response.ai` (D1355): the last turn's `text`, `finishReason` and
/// `model`, the summed `usage` and `cost`, every turn's `contexts`, the history `messages`, and
/// the transcript's `turns`, `toolCalls` and `loop`.
pub fn looped_ai(last: &Value, (contexts, transcript): (&[Value], &Transcript), messages: Value) -> Value {
    let mut ai = last.as_object().cloned().unwrap_or_default();
    ai.insert("usage".to_owned(), transcript.usage.clone());
    ai.insert("cost".to_owned(), transcript.cost.clone().map_or(Value::Null, Value::Number));
    ai.insert("contexts".to_owned(), Value::Array(contexts.to_vec()));
    ai.insert("messages".to_owned(), messages);
    if let Value::Object(parts) = transcript.to_ai_json() {
        ai.extend(parts);
    }
    Value::Object(ai)
}

/// Each count summed over `usages`; null where none sent it.
fn summed_usage(usages: &[&Value]) -> Value {
    let mut usage = Map::new();
    for key in USAGE {
        let counts: Vec<u64> = usages.iter().filter_map(|usage| usage.get(key).and_then(Value::as_u64)).collect();
        let sum = (!counts.is_empty()).then(|| counts.iter().fold(0_u64, |sum, count| sum.saturating_add(*count)));
        usage.insert(key.to_owned(), sum.map_or(Value::Null, Value::from));
    }
    Value::Object(usage)
}

/// The costs summed; `None` when any turn's is: an incomplete sum is not a total (D1355).
fn summed_cost(costs: &[Option<u64>]) -> Option<Number> {
    let total = costs.iter().try_fold(0_u64, |sum, cost| cost.map(|cost| sum.saturating_add(cost)))?;
    match usd(total) {
        Value::Number(number) => Some(number),
        _ => None,
    }
}

#[cfg(test)]
#[path = "answer_tests.rs"]
mod tests;
