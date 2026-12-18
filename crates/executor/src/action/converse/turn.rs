//! One model turn of a conversation (D1351, D1353): the request (the call's own first, then the
//! last one with the model's turn and the replies appended by the format's `AiTurns`, nothing
//! rendered again), its send through the call's whole pipeline, and what the machine needs of
//! the answer: whether it is a success, whether `until` holds on it, and the tools it called.

use bytes::Bytes;
use serde_json::Value;
use tokio::time::Instant;
use vc_model::{Exchange, Failure, LoopLimits, TranscriptTurn};

use super::super::call::{bound, subject};
use super::super::flight::{Answer, Halted};
use super::super::{ai, stream_call};
use super::answer::{Last, unrun};
use super::broke;
use super::shell::Shell;
use crate::ai::{ToolReply, TurnReply, next_body, with_ids};
use crate::check;
use crate::machine::{Called, ConversationInput, Prompting, ToolOutcome, TurnSeen};
use crate::{AiAnswer, AiStats, Call, ExchangeNote};

impl Shell<'_, '_> {
    /// Asks the model with `prompting` and says what it answered; a request that cannot be
    /// built breaks the conversation (V5156).
    ///
    /// # Errors
    ///
    /// When the request could not be sent.
    pub async fn ask(&mut self, prompting: Prompting) -> Result<ConversationInput, Halted> {
        let call = match self.next_call(prompting) {
            Ok(call) => call,
            Err(failure) => return Ok(ConversationInput::Broke(failure)),
        };
        self.log.started.get_or_insert_with(Instant::now);
        let sent = self.send(call.clone()).await;
        let answer = sent.map_err(|halted| self.halted(halted))?;
        self.log.ended = Some(Instant::now());
        self.call = call;
        Ok(self.seen(answer).await)
    }

    fn next_call(&mut self, prompting: Prompting) -> Result<Call, Failure> {
        match prompting {
            Prompting::First => Ok(self.call.clone()),
            Prompting::Tools(outcomes) => {
                self.log.answer_tools(&outcomes, &self.looped.spec.tools);
                let replies: Vec<ToolReply> = outcomes.iter().map(reply).collect();
                self.carried(&TurnReply::Tools(&replies))
            }
            Prompting::User(text) => self.carried(&TurnReply::User(&text)),
        }
    }

    /// The last request with the model's last turn and `reply` appended (D1353).
    fn carried(&self, reply: &TurnReply<'_>) -> Result<Call, Failure> {
        let turns = self.looped.format.turns().ok_or_else(super::unfit)?;
        let last = self.log.last.as_ref().ok_or_else(|| broke("the model has not answered yet"))?;
        let sent = last.sent.as_ref().ok_or_else(|| broke("the request body is not JSON"))?;
        let body = next_body(turns, (sent, &last.root, &last.answer), reply)
            .map_err(|mismatch| broke(&format!("the next request could not be built: {mismatch}")))?;
        let bytes = body.to_string().into_bytes();
        if bytes.len() > LoopLimits::BODY_BYTES {
            let why = format!("the next request body is {} bytes; the most is {}", bytes.len(), LoopLimits::BODY_BYTES);
            return Err(broke(&why));
        }
        let mut call = self.call.clone();
        call.request.body = Bytes::from(bytes);
        Ok(call)
    }

    /// Sends `call` as the looped call would: through its stream when its api type reads one.
    async fn send(&mut self, call: Call) -> Result<Answer, Halted> {
        if self.trip.runtime().stream().is_some() {
            return stream_call::run(self.trip, self.render, (call, self.looped.asked)).await;
        }
        Ok(self.trip.send(call).await?.into())
    }

    /// What the machine needs of `answer`, the turn now kept in the log.
    async fn seen(&mut self, answer: Answer) -> ConversationInput {
        let turn = self.log.turns.len() + 1;
        let root = answer.response(self.trip.runtime());
        let read = ai::read(&*self.looped.format, &root).ok().map(|read| with_ids(read.answer, turn));
        let status = self.trip.runtime().status(&answer.exchange);
        let fits = answer.checks.iter().all(|check| check.passed) && read.is_some();
        let ok = fits && self.looped.asked.api.success_status().matches(status);
        let until = ok && self.until(&root, &answer.exchange).await;
        let read = read.unwrap_or_default();
        let calls = read
            .tool_calls
            .iter()
            .map(|call| Called::new(call.id.clone().unwrap_or_default(), call.name.clone(), call.args.clone()));
        let calls: Vec<Called> = calls.collect();
        self.keep(answer, (root, read), &calls);
        ConversationInput::Answered(Box::new(TurnSeen { ok, until, calls }))
    }

    /// Whether `loop.until` is written and holds on the turn's `root`, bound as `response`.
    async fn until(&mut self, root: &Value, exchange: &Exchange) -> bool {
        let Some(until) = &self.looped.spec.until else { return false };
        let response = bound(self.render, exchange, root.clone());
        let checked = self.trip.judge(self.render, (&until.checks, subject(&response, exchange))).await;
        self.log.warnings.extend(checked.warnings);
        check::verdict(&checked.checks).is_none()
    }

    /// Keeps the turn: its exchange with its api and `ai` numbers, its transcript turn, and what
    /// carries the conversation on.
    fn keep(&mut self, answer: Answer, (root, read): (Value, AiAnswer), calls: &[Called]) {
        let ai = &root["ai"];
        let stats = AiStats::of(&root);
        let sent = serde_json::from_slice::<Value>(&self.call.request.body).ok();
        if self.log.turns.is_empty() {
            let opening = self.looped.format.turns().zip(sent.as_ref()).and_then(|(turns, sent)| turns.opening(sent));
            self.log.opening = opening;
        }
        let tools = calls.iter().map(|call| unrun(call, &self.looped.spec.tools)).collect();
        let first_token = root["timing"]["firstToken"].as_f64().map(millis);
        let turn = TranscriptTurn {
            exchange: self.log.next_exchange(),
            text: read.text.clone(),
            finish_reason: read.finish_reason.clone(),
            model: read.model.clone(),
            elapsed_ms: u64::try_from(answer.exchange.timing.total.as_millis()).unwrap_or(u64::MAX),
            first_token_ms: first_token,
            usage: ai["usage"].clone(),
            cost: ai["cost"].as_number().cloned(),
            tools,
            user: None,
        };
        self.log.turns.push(turn);
        self.log.costs.push(stats.and_then(|stats| stats.cost_pico));
        self.log.contexts.extend(ai["contexts"].as_array().cloned().unwrap_or_default());
        self.log.answered = calls.is_empty();
        self.log.exchanged(answer.exchange, ExchangeNote::new(Some(self.looped.asked.api.id), stats));
        self.log.last = Some(Last { sent, root, answer: read, items: answer.items, checks: answer.checks });
    }
}

/// The result `outcome` sends the model.
fn reply(outcome: &ToolOutcome) -> ToolReply {
    let (id, name) = (outcome.ask.call.id.clone(), outcome.ask.call.name.clone());
    match &outcome.error {
        Some(error) => ToolReply::failed(id, name, error.clone()),
        None => ToolReply::new(id, name, outcome.result.clone()),
    }
}

/// A time in milliseconds, rounded.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to u64's range first")]
const fn millis(time: f64) -> u64 {
    time.round().clamp(0.0, 1e15) as u64
}
