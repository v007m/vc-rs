use std::collections::VecDeque;
use std::sync::Arc;

use serde_json::{Value, json};
use vc_model::{Failure, LoopLimits, Stopped};

use super::{
    Called, ConversationCommand, ConversationInput, ConversationPhase, ConversationScript, ConversationWorkflow,
    Ending, Heard, Prompting, ToolAsk, ToolOutcome, TurnSeen,
};

fn script(max: u32, tools: &[&str], user_turns: Option<u32>) -> Arc<ConversationScript> {
    let tools = tools.iter().map(|&name| name.to_owned()).collect();
    Arc::new(ConversationScript { max, tools, user_turns })
}

fn seen(calls: &[&str]) -> ConversationInput {
    let calls = (1..).zip(calls).map(|(at, name)| Called::new(format!("c{at}"), *name, json!({}))).collect();
    ConversationInput::Answered(Box::new(TurnSeen { ok: true, until: false, calls }))
}

/// One model answer: the tools it calls, or `None` for a failed turn.
type Turn = Option<&'static [&'static str]>;

/// The model's answers, its `max`, how it stops and how many asks it took.
type StopCase = (&'static [Turn], u32, Stopped, usize);

/// Drives a conversation: each ask is answered with the next of `turns` (the last repeats), each
/// tool with `ok:<name>`, each user ask with the next of `user` (the last repeats).
fn drive(script: Arc<ConversationScript>, turns: &[Turn], user: &[Heard]) -> Vec<ConversationCommand> {
    let mut machine = ConversationWorkflow::new(script);
    let mut inputs = VecDeque::from([ConversationInput::Start]);
    let (mut log, mut asked, mut heard) = (Vec::new(), 0, 0);
    while let Some(input) = inputs.pop_front() {
        let (next, commands) = machine.transition(input);
        machine = next;
        for command in commands {
            inputs.extend(match &command {
                ConversationCommand::Book(_) => Some(ConversationInput::Booked),
                ConversationCommand::Ask(_) => {
                    asked += 1;
                    let turn = turns[(asked - 1).min(turns.len() - 1)];
                    Some(turn.map_or_else(|| ConversationInput::Answered(Box::default()), seen))
                }
                ConversationCommand::RunTool(ask) => {
                    let done = ToolOutcome::answered(ask.clone(), json!(format!("ok:{}", ask.call.name)));
                    Some(ConversationInput::ToolDone(Box::new(done)))
                }
                ConversationCommand::AskUser => {
                    heard += 1;
                    Some(ConversationInput::UserSaid(user[(heard - 1).min(user.len() - 1)].clone()))
                }
                ConversationCommand::Warn(_) | ConversationCommand::Finish(_) => None,
            });
            log.push(command);
        }
    }
    log
}

fn ending(log: &[ConversationCommand]) -> &Ending {
    let Some(ConversationCommand::Finish(ending)) = log.last() else { panic!("no finish: {log:?}") };
    ending
}

fn asks(log: &[ConversationCommand]) -> usize {
    log.iter().filter(|command| matches!(command, ConversationCommand::Ask(_))).count()
}

fn said(text: &str, stop: bool) -> Heard {
    Heard { text: text.to_owned(), stop }
}

#[test]
fn table_of_stop_rules() {
    let tools = &["lookup", "cancel"];
    let cases: &[StopCase] = &[
        (&[Some(&[])], 10, Stopped::Answered, 1),
        (&[None], 10, Stopped::Error, 1),
        (&[Some(&["lookup"]), Some(&["cancel"]), Some(&[])], 10, Stopped::Answered, 3),
        (&[Some(&["lookup"]), None], 10, Stopped::Error, 2),
        (&[Some(&["lookup"])], 3, Stopped::Max, 3),
        (&[Some(&["lookup"])], 1, Stopped::Max, 1),
    ];
    for &(turns, max, stopped, asked) in cases {
        let log = drive(script(max, tools, None), turns, &[]);
        assert_eq!((ending(&log).stopped, asks(&log)), (stopped, asked), "{turns:?} at max {max}");
        assert_eq!(ending(&log).failure, None, "a rule stop carries no failure");
    }
}

#[test]
fn until_stops_before_the_turn_s_tools_run_and_an_error_wins_over_it() {
    let machine = ConversationWorkflow::new(script(5, &["lookup"], None));
    let (machine, _) = machine.transition(ConversationInput::Start);
    let calls = vec![Called::new("c1", "lookup", json!({}))];
    let until = TurnSeen { ok: true, until: true, calls };
    let (done, commands) = machine.clone().transition(ConversationInput::Answered(Box::new(until.clone())));
    assert_eq!(done.phase(), ConversationPhase::Done(Stopped::Until));
    assert!(matches!(commands.as_slice(), [ConversationCommand::Finish(_)]), "no tool ran: {commands:?}");
    let failed = TurnSeen { ok: false, ..until };
    let (done, _) = machine.transition(ConversationInput::Answered(Box::new(failed)));
    assert_eq!(done.phase(), ConversationPhase::Done(Stopped::Error));
}

#[test]
fn tools_run_one_at_a_time_in_call_order_and_their_results_go_back_in_that_order() {
    let log = drive(script(5, &["a", "b"], None), &[Some(&["b", "a", "b"]), Some(&[])], &[]);
    let ran: Vec<(String, u32, u32, u32)> = log
        .iter()
        .filter_map(|command| match command {
            ConversationCommand::RunTool(ToolAsk { call, turn, index, calls }) => {
                Some((call.name.clone(), *turn, *index, *calls))
            }
            _ => None,
        })
        .collect();
    let named = |name: &str, index, calls| (name.to_owned(), 1, index, calls);
    assert_eq!(ran, [named("b", 1, 1), named("a", 2, 1), named("b", 3, 2)]);
    let Some(ConversationCommand::Ask(Prompting::Tools(results))) = log.get(4) else { panic!("{log:?}") };
    let texts: Vec<&Value> = results.iter().map(|outcome| &outcome.result).collect();
    assert_eq!(texts, [&json!("ok:b"), &json!("ok:a"), &json!("ok:b")]);
}

#[test]
fn an_unknown_tool_gets_an_error_result_and_a_warning_without_running() {
    let log = drive(script(5, &["a"], None), &[Some(&["a", "ghost", "a"]), Some(&[])], &[]);
    assert!(!log.iter().any(|c| matches!(c, ConversationCommand::RunTool(ask) if ask.call.name == "ghost")));
    let warned: Vec<_> = log
        .iter()
        .filter_map(|command| match command {
            ConversationCommand::Warn(failure) => Some((failure.code.as_deref(), failure.message.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(warned, [(Some("V5154"), "the model called `ghost`: unknown tool ghost; it got an error result")]);
    let Some(ConversationCommand::Ask(Prompting::Tools(results))) =
        log.iter().filter(|c| matches!(c, ConversationCommand::Ask(_))).nth(1)
    else {
        panic!("{log:?}")
    };
    let errors: Vec<_> = results.iter().map(|outcome| outcome.error.as_deref()).collect();
    assert_eq!(errors, [None, Some("unknown tool ghost"), None], "in call order");
}

#[test]
fn arguments_that_are_text_or_too_big_get_an_error_result() {
    let machine = ConversationWorkflow::new(script(5, &["a"], None));
    let (machine, _) = machine.transition(ConversationInput::Start);
    let big = json!({"x": "y".repeat(LoopLimits::ARGS_BYTES)});
    let calls = vec![Called::new("c1", "a", json!("{not json")), Called::new("c2", "a", big)];
    let seen = TurnSeen { ok: true, until: false, calls };
    let (_, commands) = machine.transition(ConversationInput::Answered(Box::new(seen)));
    let Some(ConversationCommand::Ask(Prompting::Tools(results))) = commands.last() else { panic!("{commands:?}") };
    let errors: Vec<_> = results.iter().map(|outcome| outcome.error.clone().unwrap_or_default()).collect();
    assert_eq!(errors[0], "its arguments are not JSON");
    assert!(errors[1].starts_with("its arguments are 65"), "{errors:?}");
}

#[test]
fn a_turn_or_conversation_over_its_call_cap_fails_with_v5156() {
    let many: Vec<&'static str> = vec!["a"; LoopLimits::CALLS_PER_TURN + 1];
    let many: &'static [&'static str] = Box::leak(many.into_boxed_slice());
    let log = drive(script(5, &["a"], None), &[Some(many)], &[]);
    let failure = ending(&log).failure.clone().expect("a failure");
    assert_eq!((ending(&log).stopped, failure.code.as_deref()), (Stopped::Error, Some("V5156")));
    assert!(failure.message.contains("33 tool calls in one turn"), "{}", failure.message);
    let full: &'static [&'static str] = Box::leak(vec!["a"; LoopLimits::CALLS_PER_TURN].into_boxed_slice());
    let log = drive(script(100, &["a"], None), &[Some(full)], &[]);
    let failure = ending(&log).failure.clone().expect("a failure");
    assert_eq!(asks(&log), 9, "8 turns of 32 reach 256; the ninth's would pass it");
    assert!(failure.message.contains("passed 256 tool calls"), "{}", failure.message);
}

#[test]
fn a_simulated_user_is_booked_first_and_answers_each_plain_answer_until_its_turns_run_out() {
    let log = drive(script(10, &[], Some(2)), &[Some(&[])], &[said("again", false)]);
    assert_eq!(log.first(), Some(&ConversationCommand::Book(2)));
    let users = log.iter().filter(|command| matches!(command, ConversationCommand::AskUser)).count();
    assert_eq!((users, asks(&log)), (2, 3));
    assert_eq!((ending(&log).stopped, ending(&log).unused), (Stopped::Turns, 0));
    assert!(log.contains(&ConversationCommand::Ask(Prompting::User("again".to_owned()))));
}

#[test]
fn the_user_s_stop_word_ends_it_and_gives_back_the_unused_turns() {
    let log = drive(script(10, &[], Some(5)), &[Some(&[])], &[said("thanks", false), said("###STOP###", true)]);
    assert_eq!((ending(&log).stopped, ending(&log).unused, asks(&log)), (Stopped::User, 3, 2));
}

#[test]
fn a_user_reply_at_max_stops_at_max() {
    let log = drive(script(2, &[], Some(5)), &[Some(&[])], &[said("more", false)]);
    assert_eq!((ending(&log).stopped, ending(&log).unused, asks(&log)), (Stopped::Max, 3, 2));
}

#[test]
fn a_refused_booking_or_a_break_fails_and_nothing_follows_the_finish() {
    let machine = ConversationWorkflow::new(script(5, &[], Some(3)));
    let (machine, commands) = machine.transition(ConversationInput::Start);
    assert_eq!((machine.phase(), commands), (ConversationPhase::Booking, vec![ConversationCommand::Book(3)]));
    let refused = Failure::new("the run's simulated-user budget is spent");
    let (machine, commands) = machine.transition(ConversationInput::Broke(refused.clone()));
    let ended = Ending { stopped: Stopped::Error, failure: Some(refused), unused: 0 };
    assert_eq!(commands, [ConversationCommand::Finish(ended)], "nothing was booked, so nothing goes back");
    let (_, after) = machine.transition(ConversationInput::Answered(Box::default()));
    assert_eq!(after, []);
}

#[test]
fn inputs_out_of_place_are_ignored() {
    let machine = ConversationWorkflow::new(script(5, &["a"], None));
    let (machine, commands) = machine.transition(ConversationInput::Answered(Box::default()));
    assert_eq!((machine.phase(), commands.len()), (ConversationPhase::Pending, 0));
    let (machine, _) = machine.transition(ConversationInput::Start);
    let (machine, commands) = machine.transition(ConversationInput::Booked);
    assert_eq!((machine.phase(), commands.len()), (ConversationPhase::Asking(1), 0));
}
