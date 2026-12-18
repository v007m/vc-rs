//! Invariants of the conversation machine under random scripts, answers, tool results and
//! simulated users (E8 design §5.2).

use std::collections::VecDeque;
use std::sync::Arc;

use proptest::prelude::{Just, Strategy, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};
use serde_json::json;
use vc_model::Failure;

use super::conversation::{
    Called, ConversationCommand, ConversationInput, ConversationScript, ConversationWorkflow, Heard, Prompting,
    ToolOutcome, TurnSeen,
};

/// The names a model may call: the script answers a subset; `ghost` is never answered.
const NAMES: [&str; 4] = ["a", "b", "c", "ghost"];

#[derive(Clone, Debug)]
struct Model {
    ok: bool,
    until: bool,
    calls: Vec<usize>,
}

fn models() -> impl Strategy<Value = Vec<Model>> {
    let model = (prop::bool::weighted(0.9), prop::bool::weighted(0.1), prop::collection::vec(0usize..4, 0..4))
        .prop_map(|(ok, until, calls)| Model { ok, until, calls });
    prop::collection::vec(model, 1..12)
}

fn scripts() -> impl Strategy<Value = ConversationScript> {
    (1u32..7, prop::collection::vec(prop::bool::ANY, 3), prop::option::of(1u32..4)).prop_map(|(max, on, user)| {
        let tools = NAMES.iter().zip(on).filter(|(_, on)| *on).map(|(name, _)| (*name).to_owned()).collect();
        ConversationScript { max, tools, user_turns: user }
    })
}

#[derive(Clone, Debug)]
enum Booking {
    Takes,
    Refuses,
}

fn bookings() -> impl Strategy<Value = Booking> {
    prop_oneof![4 => Just(Booking::Takes), 1 => Just(Booking::Refuses)]
}

/// Answers commands from random models and users, keeping the log.
struct Probe {
    models: Vec<Model>,
    stops: Vec<bool>,
    booking: Booking,
    asked: usize,
    heard: usize,
    log: Vec<ConversationCommand>,
    /// The calls of the last model turn, in order.
    last: Vec<String>,
    /// An `Ask(Tools)` did not carry one result per call of the turn before, in order.
    misordered: bool,
}

impl Probe {
    fn run(&mut self, script: Arc<ConversationScript>) {
        let mut machine = ConversationWorkflow::new(script);
        let mut inputs = VecDeque::from([ConversationInput::Start]);
        while let Some(input) = inputs.pop_front() {
            let (next, commands) = machine.transition(input);
            machine = next;
            for command in commands {
                inputs.extend(self.answer(&command));
                self.log.push(command);
            }
        }
    }

    fn answer(&mut self, command: &ConversationCommand) -> Option<ConversationInput> {
        match command {
            ConversationCommand::Book(_) => Some(match self.booking {
                Booking::Takes => ConversationInput::Booked,
                Booking::Refuses => ConversationInput::Broke(Failure::new("budget")),
            }),
            ConversationCommand::Ask(prompting) => {
                if let Prompting::Tools(results) = prompting {
                    let names = results.iter().map(|outcome| outcome.ask.call.name.as_str());
                    self.misordered |= !names.eq(self.last.iter().map(String::as_str));
                }
                Some(self.model())
            }
            ConversationCommand::RunTool(ask) => {
                let done = ToolOutcome::answered(ask.clone(), json!(ask.call.id));
                Some(ConversationInput::ToolDone(Box::new(done)))
            }
            ConversationCommand::AskUser => {
                self.heard += 1;
                let stop = self.stops.get(self.heard - 1).copied().unwrap_or(false);
                Some(ConversationInput::UserSaid(Heard { text: format!("u{}", self.heard), stop }))
            }
            ConversationCommand::Warn(_) | ConversationCommand::Finish(_) => None,
        }
    }

    fn model(&mut self) -> ConversationInput {
        let model = self.models[self.asked % self.models.len()].clone();
        self.asked += 1;
        let names: Vec<String> = model.calls.iter().map(|&at| NAMES[at].to_owned()).collect();
        let calls =
            names.iter().zip(1..).map(|(name, at)| Called::new(format!("t{}c{at}", self.asked), name, json!({})));
        let seen = TurnSeen { ok: model.ok, until: model.until, calls: calls.collect() };
        self.last = names;
        ConversationInput::Answered(Box::new(seen))
    }

    fn count(&self, wanted: fn(&ConversationCommand) -> bool) -> usize {
        self.log.iter().filter(|command| wanted(command)).count()
    }
}

proptest! {
    #[test]
    fn a_conversation_keeps_its_caps_finishes_once_and_answers_every_call_in_order(
        script in scripts(),
        models in models(),
        stops in prop::collection::vec(prop::bool::weighted(0.3), 0..4),
        booking in bookings(),
    ) {
        let script = Arc::new(script);
        let (log, last) = (Vec::new(), Vec::new());
        let mut probe = Probe { models, stops, booking, asked: 0, heard: 0, log, last, misordered: false };
        probe.run(Arc::clone(&script));
        let asks = probe.count(|c| matches!(c, ConversationCommand::Ask(_)));
        prop_assert!(asks <= script.max as usize, "1. at most max asks");
        prop_assert_eq!(probe.count(|c| matches!(c, ConversationCommand::Finish(_))), 1, "2. one finish");
        prop_assert!(matches!(probe.log.last(), Some(ConversationCommand::Finish(_))), "7. nothing follows");
        prop_assert!(!probe.misordered, "3. one result per call, in order");
        let unknown = probe.log.iter().any(|c| matches!(c, ConversationCommand::RunTool(ask) if !script.tools.contains(&ask.call.name)));
        prop_assert!(!unknown, "4. no unknown tool runs");
        let users = probe.count(|c| matches!(c, ConversationCommand::AskUser));
        prop_assert!(users <= script.user_turns.unwrap_or(0) as usize, "5. at most user turns");
        let first_book = probe.log.iter().position(|c| matches!(c, ConversationCommand::Book(_)));
        let first_ask = probe.log.iter().position(|c| matches!(c, ConversationCommand::Ask(_)));
        prop_assert_eq!(first_book.is_some(), script.user_turns.is_some(), "6. booked iff a user");
        if let (Some(book), Some(ask)) = (first_book, first_ask) {
            prop_assert!(book < ask, "6. booked before the first ask");
        }
        let Some(ConversationCommand::Finish(ending)) = probe.log.last() else { unreachable!() };
        let booked = if matches!(probe.booking, Booking::Takes) { script.user_turns.unwrap_or(0) } else { 0 };
        prop_assert_eq!(ending.unused as usize, (booked as usize).saturating_sub(users), "6. unused turns go back");
    }
}
