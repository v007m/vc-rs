use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use vc_interfaces::{Budget, HookCall, HookError, HookOutput, HookRunner, Limit};
use vc_model::{HookModules, HookRef};

use super::{CallbackError, Callbacks, routed};

struct Echo;

#[async_trait]
impl HookRunner for Echo {
    async fn call(&self, call: HookCall) -> Result<HookOutput, HookError> {
        Ok(HookOutput::new(json!({"ran": call.hook.to_string()})))
    }
}

fn call(hook: HookRef, wait: Duration) -> HookCall {
    HookCall::new(HookModules::default(), hook, json!({"n": 1})).with_budget(Budget::new(wait, 1 << 20))
}

/// [`routed`], which gives a runner whenever it has a runner or a channel to route to.
fn routing(runner: Option<Arc<dyn HookRunner>>, callbacks: Option<Callbacks>) -> Arc<dyn HookRunner> {
    routed(runner, callbacks).unwrap_or_else(|| panic!("a runner or a channel gives a runner"))
}

fn callback() -> HookCall {
    call(HookRef::callback("cb1"), Duration::from_secs(5))
}

/// A server that answers every call with `answer` of its input.
fn answering(answer: fn(Value) -> Result<Value, CallbackError>) -> Callbacks {
    let (callbacks, mut inbox) = Callbacks::channel();
    tokio::spawn(async move {
        while let Some(call) = inbox.recv().await {
            assert_eq!(call.id, "cb1");
            call.reply.send(answer(call.input)).ok();
        }
    });
    callbacks
}

#[tokio::test]
async fn a_callback_goes_to_the_sdk_and_its_answer_is_the_hooks_value() {
    let runner = routing(Some(Arc::new(Echo)), Some(answering(|input| Ok(json!({"got": input})))));
    let output = runner.call(callback()).await;
    assert_eq!(output, Ok(HookOutput::new(json!({"got": {"n": 1}}))));
}

#[tokio::test]
async fn a_hook_files_function_still_goes_to_the_runner() {
    let runner = routing(Some(Arc::new(Echo)), Some(answering(|_| Ok(Value::Null))));
    let hook = HookRef { file: "hooks/a.ts".to_owned(), export: "a".to_owned() };
    let output = runner.call(call(hook.clone(), Duration::from_secs(1))).await;
    assert_eq!(output, Ok(HookOutput::new(json!({"ran": "hooks/a.ts#a"}))));
    assert!(routed(None, None).is_none(), "with neither a runner nor a channel the run has no hook runner");
    assert!(routed(None, Some(answering(|_| Ok(Value::Null)))).is_some());
    let output = routing(None, Some(answering(|_| Ok(Value::Null)))).call(call(hook, Duration::from_secs(1))).await;
    assert_eq!(output, Err(HookError::Unavailable { reason: "this run has no hook runner".to_owned() }));
}

#[tokio::test]
async fn an_error_answer_is_a_throw_cut_to_4096_characters() {
    let runner = routing(None, Some(answering(|_| Err(CallbackError::Threw("é".repeat(5000))))));
    let Err(HookError::Threw { message, line: None }) = runner.call(callback()).await else {
        panic!("not a throw");
    };
    assert_eq!(message.chars().count(), 4096);
}

#[tokio::test]
async fn a_refused_call_is_unavailable_and_v5115() {
    let runner = routing(None, Some(answering(|_| Err(CallbackError::Refused("too big".to_owned())))));
    let error = runner.call(callback()).await.err();
    assert_eq!(error, Some(HookError::Unavailable { reason: "too big".to_owned() }));
    assert_eq!(error.map(|error| error.code()), Some(vc_diagnostics::Code::V5115));
}

#[tokio::test]
async fn without_a_channel_a_callback_runs_only_in_its_sdk() {
    let error = routing(Some(Arc::new(Echo)), None).call(callback()).await.err();
    let reason = "it runs only in the test runner of the SDK that wrote it".to_owned();
    assert_eq!(error, Some(HookError::Unavailable { reason }));
}

#[tokio::test(start_paused = true)]
async fn past_its_wait_a_callback_overruns_and_the_server_sees_the_reply_closed() {
    let (callbacks, mut inbox) = Callbacks::channel();
    let server = tokio::spawn(async move {
        let Some(mut call) = inbox.recv().await else { return false };
        call.taken();
        call.reply.closed().await;
        true
    });
    let runner = routing(None, Some(callbacks));
    let error = runner.call(call(HookRef::callback("cb1"), Duration::from_secs(30))).await.err();
    assert_eq!(error, Some(HookError::Overran { limit: Limit::Time, line: None }));
    assert_eq!(server.await.ok(), Some(true));
}

#[tokio::test]
async fn a_session_that_has_ended_makes_a_callback_unavailable() {
    let (callbacks, inbox) = Callbacks::channel();
    drop(inbox);
    let error = routing(None, Some(callbacks)).call(callback()).await.err();
    assert!(matches!(error, Some(HookError::Unavailable { .. })), "{error:?}");
}

/// A server that holds each call `queued` before it takes a slot, then spends `writing` sending
/// the request and `answering` before it answers `{"n": 1}`.
fn answering_late(queued: Duration, writing: Duration, answering: Duration) -> Callbacks {
    let (callbacks, mut inbox) = Callbacks::channel();
    tokio::spawn(async move {
        while let Some(mut call) = inbox.recv().await {
            tokio::time::sleep(queued).await;
            call.taken();
            tokio::time::sleep(writing + answering).await;
            call.reply.send(Ok(json!({"n": 1}))).ok();
        }
    });
    callbacks
}

fn late(queued: u64, writing: u64, answering: u64) -> Arc<dyn HookRunner> {
    let [queued, writing, answering] = [queued, writing, answering].map(Duration::from_secs);
    routing(None, Some(answering_late(queued, writing, answering)))
}

const OVERRAN: Option<HookError> = Some(HookError::Overran { limit: Limit::Time, line: None });

#[tokio::test(start_paused = true)]
async fn a_callbacks_wait_starts_once_it_takes_a_slot_not_while_it_queues() {
    let output = late(60, 0, 4).call(callback()).await;
    assert_eq!(output, Ok(HookOutput::new(json!({"n": 1}))), "60 s queued and 4 s answering fits a 5 s wait");
    assert_eq!(late(0, 0, 6).call(callback()).await.err(), OVERRAN, "6 s answering does not");
}

#[tokio::test(start_paused = true)]
async fn writing_the_request_counts_toward_the_wait() {
    let output = late(0, 2, 2).call(callback()).await;
    assert_eq!(output, Ok(HookOutput::new(json!({"n": 1}))), "2 s writing and 2 s answering fit a 5 s wait");
    assert_eq!(late(0, 3, 3).call(callback()).await.err(), OVERRAN, "3 s writing and 3 s answering do not");
}

#[tokio::test(start_paused = true)]
async fn a_zero_wait_is_30_seconds() {
    let zero = || call(HookRef::callback("cb1"), Duration::ZERO);
    assert_eq!(late(60, 0, 29).call(zero()).await, Ok(HookOutput::new(json!({"n": 1}))));
    assert_eq!(late(0, 0, 31).call(zero()).await.err(), OVERRAN);
}

#[tokio::test(start_paused = true)]
async fn a_call_whose_request_never_goes_out_overruns_at_its_wait_after_it_took_a_slot() {
    let (callbacks, mut inbox) = Callbacks::channel();
    let server = tokio::spawn(async move {
        let mut call = inbox.recv().await?;
        tokio::time::sleep(Duration::from_secs(60)).await;
        call.taken();
        let took = tokio::time::Instant::now();
        call.reply.closed().await;
        Some(took.elapsed())
    });
    let runner = routing(None, Some(callbacks));
    assert_eq!(runner.call(callback()).await.err(), OVERRAN);
    assert_eq!(server.await.ok().flatten(), Some(Duration::from_secs(5)), "the call ends 5 s after its slot");
}
