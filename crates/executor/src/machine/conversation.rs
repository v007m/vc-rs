//! The conversation of one looped call (D1349, D1351): a pure state machine that owns its turns.
//! It decides when the conversation stops and why, the order the tools run in, that a tool no
//! entry answers gets an error result (D1360), the turn and user-turn counts, booking the
//! simulated user's budget before the first ask (D1372), and the call caps (D1366). The
//! conversation shell, in the looped call's task, carries out its commands and feeds back what
//! they gave; it never starts the next turn itself.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use serde_json::Value;
use vc_diagnostics::Code;
use vc_model::{Failure, LoopLimits, Stopped};

/// What one conversation may do: its call's `loop` and the tools its `tools` answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConversationScript {
    /// `max`: the most calls to the model, the first included.
    pub max: u32,
    /// The names its `tools` answer.
    pub tools: BTreeSet<String>,
    /// `loop.user.turns`: the most simulated-user messages; `None` without a simulated user.
    pub user_turns: Option<u32>,
}

/// One tool call as the model's turn holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Called {
    /// The call's id: the provider's, or `vc_<turn>_<n>`.
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// Its arguments: an object, or the text sent when it is not JSON.
    pub args: Value,
}

impl Called {
    /// The call `id` of `name` with `args`.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, args: Value) -> Self {
        Self { id: id.into(), name: name.into(), args }
    }
}

/// A tool call to answer, placed in the conversation: what the `tool` root reads (D1358).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ToolAsk {
    /// The call.
    pub call: Called,
    /// The model turn that asked for it, from 1.
    pub turn: u32,
    /// Its place among that turn's calls, from 1.
    pub index: u32,
    /// How many times its tool has been called in the conversation, this call included.
    pub calls: u32,
}

/// What a tool call gave the model.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ToolOutcome {
    /// The call it answers.
    pub ask: ToolAsk,
    /// The result; null with an error.
    pub result: Value,
    /// Why the model got an error result instead.
    pub error: Option<String>,
}

impl ToolOutcome {
    /// `ask` answered with `result`.
    #[must_use]
    pub const fn answered(ask: ToolAsk, result: Value) -> Self {
        Self { ask, result, error: None }
    }

    /// `ask` answered with an error result saying `why`.
    #[must_use]
    pub fn failed(ask: ToolAsk, why: impl Into<String>) -> Self {
        Self { ask, result: Value::Null, error: Some(why.into()) }
    }
}

/// What the shell saw of one model turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TurnSeen {
    /// Its status was the api's success status and its answer fits the format.
    pub ok: bool,
    /// `loop.until` is written and holds on it.
    pub until: bool,
    /// The tools it called, in order.
    pub calls: Vec<Called>,
}

/// The simulated user's reply (E8b).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Heard {
    /// What it wrote.
    pub text: String,
    /// It wrote its stop word.
    pub stop: bool,
}

/// What the shell feeds a [`ConversationWorkflow`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConversationInput {
    /// Begin.
    Start,
    /// The user budget took the booked turns.
    #[cfg_attr(not(test), expect(dead_code, reason = "the simulated user's shell sends it (E8b, #179 PR 15)"))]
    Booked,
    /// The model answered the last ask.
    Answered(Box<TurnSeen>),
    /// The tool in flight gave its result.
    ToolDone(Box<ToolOutcome>),
    /// The simulated user replied.
    #[cfg_attr(not(test), expect(dead_code, reason = "the simulated user's shell sends it (E8b, #179 PR 15)"))]
    UserSaid(Heard),
    /// A command could not be carried out, or the budget refused the booking: the conversation
    /// cannot go on (V5156).
    Broke(Failure),
}

/// What the model is asked with.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Prompting {
    /// The call's own request.
    First,
    /// The last turn's tool results, one per call, in call order.
    Tools(Vec<ToolOutcome>),
    /// The simulated user's next message.
    User(String),
}

/// How a conversation ended.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Ending {
    /// Why it stopped: `response.ai.loop.stopped`.
    pub stopped: Stopped,
    /// Why it could not go on (V5156); `None` when it stopped by a rule.
    pub failure: Option<Failure>,
    /// The booked user turns it did not use, to give back.
    pub unused: u32,
}

/// What a [`ConversationWorkflow`] asks its shell to do.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConversationCommand {
    /// Book this many simulated-user calls; report [`ConversationInput::Booked`] or
    /// [`ConversationInput::Broke`].
    Book(u32),
    /// Ask the model; report [`ConversationInput::Answered`].
    Ask(Prompting),
    /// Run this tool; report [`ConversationInput::ToolDone`].
    RunTool(ToolAsk),
    /// Ask the simulated user; report [`ConversationInput::UserSaid`].
    AskUser,
    /// Warn: the model's call got an error result (V5154).
    Warn(Failure),
    /// The conversation is over.
    Finish(Ending),
}

/// Where a [`ConversationWorkflow`] is; each number is the model turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConversationPhase {
    /// Not started.
    Pending,
    /// Waiting for the user budget.
    Booking,
    /// Waiting for the model's answer.
    Asking(u32),
    /// Running the turn's tools; `left` counts those not answered yet.
    Tooling {
        /// The turn.
        turn: u32,
        /// The calls not answered yet, the one in flight included.
        left: usize,
    },
    /// Waiting for the simulated user.
    Hearing(u32),
    /// Finished.
    Done(Stopped),
}

/// One looped call's conversation.
#[derive(Clone, Debug)]
pub struct ConversationWorkflow {
    script: Arc<ConversationScript>,
    phase: ConversationPhase,
    asked: u32,
    heard: u32,
    booked: bool,
    calls: usize,
    counts: BTreeMap<String, u32>,
    pending: VecDeque<ToolAsk>,
    outcomes: Vec<ToolOutcome>,
}

impl ConversationWorkflow {
    /// A pending conversation that runs `script`.
    #[must_use]
    pub const fn new(script: Arc<ConversationScript>) -> Self {
        Self {
            script,
            phase: ConversationPhase::Pending,
            asked: 0,
            heard: 0,
            booked: false,
            calls: 0,
            counts: BTreeMap::new(),
            pending: VecDeque::new(),
            outcomes: Vec::new(),
        }
    }

    /// Where the conversation is.
    #[cfg(test)]
    #[must_use]
    pub const fn phase(&self) -> ConversationPhase {
        self.phase
    }

    /// The next state and the commands to carry out. Inputs that make no sense in the current
    /// state are ignored.
    #[must_use]
    pub fn transition(mut self, input: ConversationInput) -> (Self, Vec<ConversationCommand>) {
        let mut out = Vec::new();
        self.apply(input, &mut out);
        (self, out)
    }

    fn apply(&mut self, input: ConversationInput, out: &mut Vec<ConversationCommand>) {
        use ConversationPhase::{Asking, Booking, Done, Hearing, Pending, Tooling};
        match (self.phase, input) {
            (Done(_), _) => {}
            (Pending, ConversationInput::Start) => self.start(out),
            (Booking, ConversationInput::Booked) => {
                self.booked = true;
                self.ask(Prompting::First, out);
            }
            (Asking(_), ConversationInput::Answered(seen)) => self.answered(*seen, out),
            (Tooling { .. }, ConversationInput::ToolDone(outcome)) => {
                self.outcomes.push(*outcome);
                self.next_tool(out);
            }
            (Hearing(_), ConversationInput::UserSaid(heard)) => self.heard(heard, out),
            (_, ConversationInput::Broke(failure)) => self.finish(Stopped::Error, Some(failure), out),
            _ => {}
        }
    }

    fn start(&mut self, out: &mut Vec<ConversationCommand>) {
        match self.script.user_turns {
            Some(turns) => {
                self.phase = ConversationPhase::Booking;
                out.push(ConversationCommand::Book(turns));
            }
            None => self.ask(Prompting::First, out),
        }
    }

    fn ask(&mut self, prompting: Prompting, out: &mut Vec<ConversationCommand>) {
        self.asked += 1;
        self.phase = ConversationPhase::Asking(self.asked);
        out.push(ConversationCommand::Ask(prompting));
    }

    /// The stop rules, in order (D1351): an error, `until`, a plain answer, `max`; else the
    /// turn's tools run.
    fn answered(&mut self, seen: TurnSeen, out: &mut Vec<ConversationCommand>) {
        if !seen.ok {
            return self.finish(Stopped::Error, None, out);
        }
        if seen.until {
            return self.finish(Stopped::Until, None, out);
        }
        if seen.calls.is_empty() {
            return self.answered_plainly(out);
        }
        if self.asked >= self.script.max {
            return self.finish(Stopped::Max, None, out);
        }
        if let Some(failure) = self.over_cap(seen.calls.len()) {
            return self.finish(Stopped::Error, Some(failure), out);
        }
        self.calls += seen.calls.len();
        let turn = self.asked;
        let asks: Vec<_> = (1..).zip(seen.calls).map(|(index, call)| self.placed(call, (turn, index))).collect();
        self.pending = asks.into();
        self.next_tool(out);
    }

    /// An answer that calls no tool: the user's turn when one is due, else the end.
    fn answered_plainly(&mut self, out: &mut Vec<ConversationCommand>) {
        match self.script.user_turns {
            None => self.finish(Stopped::Answered, None, out),
            Some(turns) if self.heard >= turns => self.finish(Stopped::Turns, None, out),
            Some(_) => {
                self.heard += 1;
                self.phase = ConversationPhase::Hearing(self.asked);
                out.push(ConversationCommand::AskUser);
            }
        }
    }

    fn heard(&mut self, heard: Heard, out: &mut Vec<ConversationCommand>) {
        if heard.stop {
            self.finish(Stopped::User, None, out);
        } else if self.asked >= self.script.max {
            self.finish(Stopped::Max, None, out);
        } else {
            self.ask(Prompting::User(heard.text), out);
        }
    }

    /// The failure of a turn whose `count` calls pass a cap (V5156).
    fn over_cap(&self, count: usize) -> Option<Failure> {
        let message = if count > LoopLimits::CALLS_PER_TURN {
            format!("the model asked for {count} tool calls in one turn; the most is {}", LoopLimits::CALLS_PER_TURN)
        } else if self.calls + count > LoopLimits::CALLS_PER_LOOP {
            format!("the conversation passed {} tool calls", LoopLimits::CALLS_PER_LOOP)
        } else {
            return None;
        };
        Some(Failure::new(message).with_code(Code::V5156.to_string()))
    }

    /// `call` as the `index`-th of model turn `turn`, counted against its tool.
    fn placed(&mut self, call: Called, (turn, index): (u32, u32)) -> ToolAsk {
        let calls = self.counts.entry(call.name.clone()).or_default();
        *calls += 1;
        ToolAsk { call, turn, index, calls: *calls }
    }

    /// Runs the next call of the turn; one no entry answers, or whose arguments do not do, gets
    /// an error result and a warning here, with no I/O. After the last, the model is asked again.
    fn next_tool(&mut self, out: &mut Vec<ConversationCommand>) {
        while let Some(ask) = self.pending.pop_front() {
            let Some(why) = self.refusal(&ask.call) else {
                self.phase = ConversationPhase::Tooling { turn: ask.turn, left: self.pending.len() + 1 };
                out.push(ConversationCommand::RunTool(ask));
                return;
            };
            let message = format!("the model called `{}`: {why}; it got an error result", ask.call.name);
            out.push(ConversationCommand::Warn(Failure::new(message).with_code(Code::V5154.to_string())));
            self.outcomes.push(ToolOutcome::failed(ask, why));
        }
        let results = std::mem::take(&mut self.outcomes);
        self.ask(Prompting::Tools(results), out);
    }

    /// Why `call` is not run: its tool is not answered, or its arguments are not JSON or too big.
    fn refusal(&self, call: &Called) -> Option<String> {
        if !self.script.tools.contains(&call.name) {
            return Some(format!("unknown tool {}", call.name));
        }
        if call.args.is_string() {
            return Some("its arguments are not JSON".to_owned());
        }
        let size = call.args.to_string().len();
        (size > LoopLimits::ARGS_BYTES)
            .then(|| format!("its arguments are {size} bytes; the most is {}", LoopLimits::ARGS_BYTES))
    }

    fn finish(&mut self, stopped: Stopped, failure: Option<Failure>, out: &mut Vec<ConversationCommand>) {
        self.phase = ConversationPhase::Done(stopped);
        let booked = self.script.user_turns.filter(|_| self.booked).unwrap_or_default();
        let unused = booked.saturating_sub(self.heard);
        out.push(ConversationCommand::Finish(Ending { stopped, failure, unused }));
    }
}

#[cfg(test)]
#[path = "conversation_tests.rs"]
mod tests;
