//! A looped call in a test instance: every model turn counts as one `ai` call (D1363), and its
//! tool results reach the model unmasked but no event (D1367).

use std::sync::Arc;
use std::time::Duration;

use vc_interfaces::{Secret, Secrets};
use vc_model::{ActionKind, Event, Feed};
use vc_testkit::{FakeTransport, RecordingTransport};

use super::{IterationSetup, ProgramIterations};
use crate::cancel::CancelTree;
use crate::fixture::json_response;
use crate::loop_fixture::{calling, chat_loop, result, saying};
use crate::{ActionCx, ActionExecutors, EventBus, Executor, HostLimits, Iterations, MASKED, PipelineParts, RunOptions};

#[tokio::test]
async fn each_model_turn_of_a_looped_step_is_one_ai_call_under_the_looped_api() {
    let (mut fixture, call) = chat_loop(5, vec![("lookup", result(&crate::fixture::Fixture::new(), "ok"))]);
    let ActionKind::Call(api) = fixture.action_mut(call).kind.clone() else { unreachable!() };
    let test = fixture.test(vec![call], None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let answers = [calling(&[("c1", "lookup", "{}")]), calling(&[("c2", "lookup", "{}")]), saying("done")];
    let fake = FakeTransport::scripted(answers.iter().map(|body| Ok(json_response(200, body))).collect());
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(fake), HostLimits::spawn(8)));
    let setup =
        IterationSetup { bus: EventBus::spawn(), cancel: CancelTree::new(Duration::from_secs(5)), full_checks: false };
    let iterations = ProgramIterations::prepare(fixture.cx(executors), Arc::new(plan), setup).await.unwrap();
    let report = iterations.iterate(test, 1).await;
    iterations.finish().await;
    assert!(report.passed, "{:?}", report.failure);
    assert_eq!(report.calls.len(), 3);
    assert!(report.calls.iter().all(|call| call.api == Some(api)));
    let outputs: Vec<_> = report.calls.iter().map(|call| call.ai.and_then(|ai| ai.output_tokens)).collect();
    assert_eq!(outputs, [Some(5), Some(5), Some(3)], "each turn carries its own numbers, not only the last");
}

#[tokio::test]
async fn a_tool_result_reaches_the_model_unmasked_and_every_event_masked_with_the_transcript_before_the_checks() {
    const SECRET: &str = "s3cr3t-tool-4242";
    let (fixture, call) = chat_loop(5, vec![("lookup", result(&crate::fixture::Fixture::new(), "${secret.KEY}"))]);
    let mut fixture = fixture;
    let test = fixture.test(vec![call], None);
    let plan = Arc::new(fixture.plan(&[], &[(test, 1)]));
    let answers = [calling(&[("c1", "lookup", "{}")]), saying("done")];
    let fake = FakeTransport::scripted(answers.iter().map(|body| Ok(json_response(200, body))).collect());
    let (transport, recorded) = RecordingTransport::new(Arc::new(fake));
    let executors = Arc::new(ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8))));
    let mut secrets = Secrets::new();
    secrets.insert("KEY", Secret::new(SECRET));
    let inputs = crate::fixture::inputs(&[]).with_secrets(secrets);
    let cx = ActionCx::new(Arc::new(fixture.program), executors, inputs);
    let bus = EventBus::spawn();
    let mut feed = bus.subscribe(10_000);
    Executor::new(Arc::new(cx), RunOptions::default()).start(plan, bus.clone()).unwrap().finish().await.unwrap();
    bus.flush().await;
    let sent = String::from_utf8_lossy(&recorded.take()[1].request.body).into_owned();
    assert!(sent.contains(SECRET), "the model gets the result as it is: {sent}");
    let events: Vec<Event> = std::iter::from_fn(|| feed.try_recv().ok())
        .filter_map(|feed| if let Feed::Event(sequenced) = feed { Some(sequenced.event) } else { None })
        .collect();
    assert!(!format!("{events:?}").contains(SECRET), "no event shows it");
    let at = |wanted: fn(&Event) -> bool| events.iter().position(wanted);
    let conversed = at(|event| matches!(event, Event::Conversed { .. })).expect("a Conversed event");
    let exchanged = events.iter().rposition(|event| matches!(event, Event::Exchanged { .. }));
    let checked = at(|event| matches!(event, Event::CheckEvaluated { .. }));
    assert!(exchanged < Some(conversed) && Some(conversed) < checked, "after the exchanges, before the checks");
    let Event::Conversed { transcript, .. } = &events[conversed] else { unreachable!() };
    assert_eq!(transcript.turns[0].tools[0].result, serde_json::json!(MASKED));
}
