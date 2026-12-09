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
    let runner = routed(Some(Arc::new(Echo)), Some(answering(|input| Ok(json!({"got": input})))));
    let output = runner.call(callback()).await;
    assert_eq!(output, Ok(HookOutput::new(json!({"got": {"n": 1}}))));
}

#[tokio::test]
async fn a_hook_files_function_still_goes_to_the_runner() {
    let runner = routed(Some(Arc::new(Echo)), Some(answering(|_| Ok(Value::Null))));
    let hook = HookRef { file: "hooks/a.ts".to_owned(), export: "a".to_owned() };
    let output = runner.call(call(hook.clone(), Duration::from_secs(1))).await;
    assert_eq!(output, Ok(HookOutput::new(json!({"ran": "hooks/a.ts#a"}))));
    let output = routed(None, None).call(call(hook, Duration::from_secs(1))).await;
    assert!(matches!(output, Err(HookError::Unavailable { .. })), "{output:?}");
}

#[tokio::test]
async fn an_error_answer_is_a_throw_cut_to_4096_characters() {
    let runner = routed(None, Some(answering(|_| Err(CallbackError::Threw("é".repeat(5000))))));
    let Err(HookError::Threw { message, line: None }) = runner.call(callback()).await else {
        panic!("not a throw");
    };
    assert_eq!(message.chars().count(), 4096);
}

#[tokio::test]
async fn a_refused_call_is_unavailable_and_v5115() {
    let runner = routed(None, Some(answering(|_| Err(CallbackError::Refused("too big".to_owned())))));
    let error = runner.call(callback()).await.err();
    assert_eq!(error, Some(HookError::Unavailable { reason: "too big".to_owned() }));
    assert_eq!(error.map(|error| error.code()), Some(vc_diagnostics::Code::V5115));
}

#[tokio::test]
async fn without_a_channel_a_callback_runs_only_in_its_sdk() {
    let error = routed(Some(Arc::new(Echo)), None).call(callback()).await.err();
    let reason = "it runs only in the test runner of the SDK that wrote it".to_owned();
    assert_eq!(error, Some(HookError::Unavailable { reason }));
}

#[tokio::test(start_paused = true)]
async fn past_its_wait_a_callback_overruns_and_the_server_sees_the_reply_closed() {
    let (callbacks, mut inbox) = Callbacks::channel();
    let server = tokio::spawn(async move {
        let Some(mut call) = inbox.recv().await else { return false };
        call.reply.closed().await;
        true
    });
    let runner = routed(None, Some(callbacks));
    let error = runner.call(call(HookRef::callback("cb1"), Duration::from_secs(30))).await.err();
    assert_eq!(error, Some(HookError::Overran { limit: Limit::Time, line: None }));
    assert_eq!(server.await.ok(), Some(true));
}

#[tokio::test]
async fn a_session_that_has_ended_makes_a_callback_unavailable() {
    let (callbacks, inbox) = Callbacks::channel();
    drop(inbox);
    let error = routed(None, Some(callbacks)).call(callback()).await.err();
    assert!(matches!(error, Some(HookError::Unavailable { .. })), "{error:?}");
}
