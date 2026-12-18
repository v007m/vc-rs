//! The conversation shell (D1349): a drive loop, as the instance shell's is. It pops an input,
//! hands it to the machine and carries out each command it gives, feeding back what each gave.
//! The tool runners and the model turn report back; none of them starts the next turn.

use std::collections::VecDeque;
use std::sync::Arc;

use serde_json::Value;
use vc_model::{AgentLoop, Stopped, Transcript};

use super::super::flight::{Answer, Conversed, Flight, Halted};
use super::answer::{Last, Log, UserLog, looped_ai};
use super::tools::ToolRunners;
use super::user::Talk;
use super::{Looped, broke};
use crate::ai::history;
use crate::machine::{ConversationCommand, ConversationInput, ConversationScript, ConversationWorkflow, Ending};
use crate::{Call, ExchangeNote, Render};

/// Runs the looped call `call`, asked by `looped`, through `trip`: every turn and tool the
/// machine asks for, then one answer.
///
/// # Errors
///
/// When a turn's request could not be sent, or the conversation could not go on (V5156): the
/// failure, with the exchanges, notes, transcript and warnings it got until then.
pub async fn run(trip: &Flight, render: &mut Render<'_>, (call, looped): (Call, Looped<'_>)) -> Result<Answer, Halted> {
    let script = Arc::new(script(looped.spec));
    let log = Log { user: looped.spec.user.as_ref().map(|_| UserLog::default()), ..Log::default() };
    let shell = Shell { trip, render, looped, call, runners: ToolRunners::standard(), log, talk: Talk::default() };
    shell.drive(ConversationWorkflow::new(script)).await
}

/// What the machine is told of `spec`: its `max`, the tools it answers and its user's `turns`.
fn script(spec: &AgentLoop) -> ConversationScript {
    let user_turns = spec.user.as_ref().map(|user| user.turns);
    ConversationScript { max: spec.max, tools: spec.tools.keys().cloned().collect(), user_turns }
}

/// One conversation in flight.
pub struct Shell<'s, 'r> {
    pub trip: &'s Flight,
    pub render: &'s mut Render<'r>,
    pub looped: Looped<'s>,
    /// The request of the last ask.
    pub call: Call,
    pub runners: ToolRunners,
    pub log: Log,
    /// What the simulated user has been shown.
    pub talk: Talk,
}

/// What carrying out one command gave.
enum Carried {
    Input(ConversationInput),
    Nothing,
    Ended(Ending),
}

impl Shell<'_, '_> {
    async fn drive(mut self, mut machine: ConversationWorkflow) -> Result<Answer, Halted> {
        let mut inputs = VecDeque::from([ConversationInput::Start]);
        while let Some(input) = inputs.pop_front() {
            let (next, commands) = machine.transition(input);
            machine = next;
            for command in commands {
                match self.carry_out(command).await? {
                    Carried::Input(input) => inputs.push_back(input),
                    Carried::Nothing => {}
                    Carried::Ended(ending) => return self.end(ending),
                }
            }
        }
        Err(Halted::from(broke("the conversation stopped without an end")))
    }

    async fn carry_out(&mut self, command: ConversationCommand) -> Result<Carried, Halted> {
        Ok(match command {
            ConversationCommand::Ask(prompting) => Carried::Input(self.ask(prompting).await?),
            ConversationCommand::RunTool(ask) => Carried::Input(self.run_tool(ask).await),
            ConversationCommand::Warn(failure) => {
                self.log.warnings.push(failure);
                Carried::Nothing
            }
            ConversationCommand::Finish(ending) => Carried::Ended(ending),
            ConversationCommand::Book(turns) => Carried::Input(self.book(turns).await),
            ConversationCommand::AskUser => Carried::Input(self.ask_user().await),
        })
    }

    /// The call's answer: the last turn's exchange, with the conversation before it; or the
    /// failure that stopped it (V5156). A last answer the format could not read leaves
    /// `response.ai` null, so the call fails with V5143 as any `ai` call does.
    fn end(mut self, ending: Ending) -> Result<Answer, Halted> {
        self.release(ending.unused);
        self.log.close(ending.stopped);
        let transcript = self.log.transcript(ending.stopped);
        let Some(last) = self.log.last.take().filter(|_| ending.failure.is_none()) else {
            let failure = ending.failure.unwrap_or_else(|| broke("the model was never asked"));
            return Err(Halted::conversed(failure, every(self.log, transcript)));
        };
        let read = !last.root["ai"].is_null();
        let ai = read.then(|| looped_ai(&last.root["ai"], (&self.log.contexts, &transcript), self.history(&last)));
        let ai = ai.unwrap_or(Value::Null);
        let (conversed, exchange) = self.log.conversed((transcript, ai));
        let exchange = exchange.ok_or_else(|| broke("the model was never asked"))?;
        Ok(Answer {
            exchange,
            items: last.items,
            checks: last.checks,
            conversed: Some(Box::new(conversed)),
            read: None,
        })
    }

    /// `response.ai.messages`: the last request's conversation and the model's last turn (D1356).
    fn history(&self, last: &Last) -> Value {
        let (Some(turns), Some(sent)) = (self.looped.format.turns(), last.sent.as_ref()) else { return Value::Null };
        history(turns, (sent, &last.root, &last.answer)).unwrap_or(Value::Null)
    }

    /// `halted`, a turn's send that failed, after the conversation so far.
    pub fn halted(&mut self, halted: Halted) -> Halted {
        let (failure, exchanges) = halted.into_parts();
        let api = Some(self.looped.asked.api.id);
        for exchange in exchanges {
            self.log.exchanged(exchange, ExchangeNote::new(api, None));
        }
        self.release(self.log.unasked());
        self.log.close(Stopped::Error);
        let transcript = self.log.transcript(Stopped::Error);
        Halted::conversed(failure, every(std::mem::take(&mut self.log), transcript))
    }
}

/// What `log` held, every exchange among the earlier ones: a failed call has no last turn.
fn every(log: Log, transcript: Transcript) -> Conversed {
    let (mut conversed, last) = log.conversed((transcript, Value::Null));
    conversed.earlier.extend(last);
    conversed
}
