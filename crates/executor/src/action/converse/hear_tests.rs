use std::sync::Arc;

use indexmap::IndexMap;
use serde_json::{Value, json};
use vc_model::{
    ActionId, ActionKind, AiFormatName, AiSpec, BodySpec, Method, OwnerKey, PoolBudget, SimUser, Stopped, TemplateValue,
};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use super::super::user::USER_OPENING;
use crate::fixture::{self, Fixture, json_response};
use crate::loop_fixture::{chat_loop, saying};
use crate::score::{Booking, Budget, ModelScoring};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// A looped call of `max` model calls whose simulated user, a second `openai-chat` api sent
/// `${prompt.messages}`, may write `turns` messages.
fn with_user(max: u32, turns: u32) -> (Fixture, ActionId) {
    let (mut fixture, call) = chat_loop(max, Vec::new());
    let user_call = fixture.call("/v1/user");
    let ActionKind::Call(api) = fixture.program.actions[user_call.index() as usize].kind.clone() else {
        unreachable!("a call")
    };
    let body = IndexMap::from([
        ("model".to_owned(), fixture.value("u")),
        ("messages".to_owned(), fixture.value("${prompt.messages}")),
    ]);
    let user_api = fixture.api_mut(user_call);
    user_api.method = Method::Post;
    user_api.ai = Some(AiSpec { format: AiFormatName::OpenaiChat, price: None, paths: None, plugin: None });
    user_api.body = BodySpec::Json(TemplateValue::Map(body));
    let scenario = fixture.template("You are Sam. You want a refund.");
    let user = SimUser { api, scenario, turns, stop: "###STOP###".to_owned(), span: fixture::span() };
    if let Some(spec) = fixture.action_mut(call).agent_loop.as_mut() {
        spec.user = Some(user);
    }
    (fixture, call)
}

/// Runs the looped call, its users drawing on `users`, against `answers` in turn.
async fn hear(
    fixture: Fixture,
    call: ActionId,
    (answers, users): (&[Value], Option<Budget>),
) -> (ActionReport, Vec<Recorded>) {
    let answers = answers.iter().map(|body| Ok(json_response(200, body))).collect();
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::scripted(answers)));
    let mut parts = PipelineParts::new(Arc::new(transport), HostLimits::spawn(8));
    if let Some(users) = users {
        parts = parts.with_models(ModelScoring::standard().with_users(users));
    }
    let cx = fixture.cx(ActionExecutors::standard(parts));
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    (cx.executors.execute(request).await, recordings.take())
}

fn messages(recorded: &Recorded) -> Value {
    fixture::sent_json(&recorded.request)["messages"].clone()
}

#[tokio::test]
async fn the_user_answers_each_plain_reply_until_it_writes_its_stop_word() {
    let (fixture, call) = with_user(10, 5);
    let answers =
        [saying("A replacement?"), saying("No, a refund."), saying("Refund sent."), saying("Thanks ###STOP###")];
    let (report, recorded) = hear(fixture, call, (&answers, None)).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert_eq!(recorded.len(), 4, "agent, user, agent, user");
    let asked = messages(&recorded[1]);
    assert!(asked[0]["content"].as_str().is_some_and(|text| text.starts_with(USER_OPENING)), "{asked}");
    assert!(asked[0]["content"].as_str().is_some_and(|text| text.contains("You are Sam. You want a refund.")));
    assert!(asked[0]["content"].as_str().is_some_and(|text| text.contains("Where is order 4411?")), "the opening");
    assert_eq!(asked[1]["role"], json!("user"), "the agent's answer is the simulator's user turn");
    assert!(asked[1]["content"].as_str().is_some_and(|text| text.contains("A replacement?")));
    let agent = messages(&recorded[2]);
    assert_eq!(agent[2], json!({"role": "user", "content": "No, a refund."}), "the reply goes on to the agent");
    let user = messages(&recorded[3]);
    assert_eq!(user[2], json!({"role": "assistant", "content": "No, a refund."}), "its own reply, flipped");
    let looped = report.looped.as_deref().expect("a looped report");
    let transcript = &looped.transcript;
    assert_eq!((transcript.stopped, transcript.turns.len()), (Stopped::User, 2));
    let lines: Vec<_> = transcript.turns.iter().map(|turn| turn.user.as_ref().map(|line| line.text.as_str())).collect();
    assert_eq!(lines, [Some("No, a refund."), Some("Thanks ###STOP###")], "the stop word's reply is kept, not sent");
    assert_eq!(
        transcript.user.as_ref().map(|spent| (spent.turns, spent.usage["outputTokens"].clone())),
        Some((2, json!(6)))
    );
}

#[tokio::test]
async fn the_conversation_stops_after_the_agent_answers_the_last_turn() {
    let (fixture, call) = with_user(10, 1);
    let answers = [saying("A replacement?"), saying("No, a refund."), saying("Refund sent.")];
    let (report, recorded) = hear(fixture, call, (&answers, None)).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert_eq!(recorded.len(), 3);
    let looped = report.looped.as_deref().expect("a looped report");
    assert_eq!(looped.transcript.stopped, Stopped::Turns);
    assert_eq!(report.response.as_deref().map(|response| response["ai"]["text"].clone()), Some(json!("Refund sent.")));
}

#[tokio::test]
async fn a_refused_booking_fails_the_step_before_the_model_is_asked() {
    let (fixture, call) = with_user(10, 5);
    let budget = Budget::users(PoolBudget { calls: 4, cost: None });
    let (report, recorded) = hear(fixture, call, (&[], Some(budget))).await;
    let failure = report.outcome.failure().expect("V5156");
    assert_eq!(failure.code.as_deref(), Some("V5156"));
    let message = "the conversation could not go on: the run's simulated-user budget is spent: 0 of 4 calls; raise `ai.budget.users`";
    assert_eq!(failure.message, message);
    assert!(recorded.is_empty(), "nothing was sent");
}

#[tokio::test]
async fn the_turns_a_conversation_did_not_use_go_back_to_the_budget() {
    let (fixture, call) = with_user(10, 5);
    let budget = Budget::users(PoolBudget { calls: 5, cost: None });
    let answers = [saying("Refund sent."), saying("###STOP###")];
    let (report, _) = hear(fixture, call, (&answers, Some(budget.clone()))).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert_eq!(budget.book(4).await, Booking::Booked, "one turn used, four given back");
    assert!(matches!(budget.book(1).await, Booking::Spent { .. }));
}

#[tokio::test]
async fn an_empty_reply_fails_the_step() {
    let (fixture, call) = with_user(10, 5);
    let (report, recorded) = hear(fixture, call, (&[saying("Refund sent."), saying("  ")], None)).await;
    let failure = report.outcome.failure().expect("V5156");
    assert_eq!(failure.code.as_deref(), Some("V5156"));
    assert!(failure.message.ends_with("the simulated user gave no message: it wrote nothing"), "{}", failure.message);
    assert_eq!(recorded.len(), 2);
    let looped = report.looped.as_deref().expect("a looped report");
    assert_eq!(looped.transcript.stopped, Stopped::Error);
}

#[tokio::test]
async fn max_ends_a_conversation_the_user_would_carry_on() {
    let (fixture, call) = with_user(2, 5);
    let answers = [saying("A replacement?"), saying("No."), saying("Refund?"), saying("Yes.")];
    let (report, recorded) = hear(fixture, call, (&answers, None)).await;
    assert_eq!(recorded.len(), 4, "two model calls and the user's two replies");
    let looped = report.looped.as_deref().expect("a looped report");
    assert_eq!(looped.transcript.stopped, Stopped::Max);
    assert_eq!(report.outcome.failure().and_then(|failure| failure.code.as_deref()), Some("V5153"));
}
