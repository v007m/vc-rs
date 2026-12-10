use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc;
use vc_engine::{CallbackAnswer, CallbackCall, CallbackError};

use super::spawn;
use crate::stdio_messages::Response;

/// A callbacks task, the engine's end of its inbox, the frames it sends, its answers and notes.
struct Fixture {
    calls: mpsc::Sender<CallbackCall>,
    sent: mpsc::Receiver<Value>,
    answers: mpsc::UnboundedSender<Response>,
    notes: mpsc::UnboundedReceiver<String>,
}

impl Fixture {
    fn new() -> Self {
        let (calls, inbox) = mpsc::channel(256);
        let ((out, sent), (to_notes, notes)) = (mpsc::channel(256), mpsc::unbounded_channel());
        let (answers, _task) = spawn(inbox, (out, to_notes));
        Self { calls, sent, answers, notes }
    }

    /// Makes a call of `cb1` with `input`, as a run does, and gives where its answer comes.
    async fn call(&self, input: Value) -> CallbackAnswer {
        let (call, answer) = CallbackCall::new("cb1", input);
        self.calls.send(call).await.ok();
        answer
    }

    fn answer(&self, id: &str, outcome: Result<Value, String>) {
        self.answers.send(Response { id: id.to_owned(), outcome }).ok();
    }

    async fn next(&mut self) -> Value {
        tokio::time::timeout(Duration::from_secs(5), self.sent.recv()).await.ok().flatten().unwrap_or(Value::Null)
    }
}

async fn answered(reply: CallbackAnswer) -> Option<Result<Value, CallbackError>> {
    tokio::time::timeout(Duration::from_secs(5), reply).await.ok().and_then(Result::ok)
}

#[tokio::test]
async fn a_callback_is_a_callback_invoke_request_and_its_result_the_answer() {
    let mut fixture = Fixture::new();
    let reply = fixture.call(json!({"n": 1})).await;
    let expected = json!({"jsonrpc": "2.0", "id": "vc:1", "method": "callback.invoke",
        "params": {"id": "cb1", "input": {"n": 1}}});
    assert_eq!(fixture.next().await, expected);
    fixture.answer("vc:1", Ok(json!({"id": 7})));
    assert_eq!(answered(reply).await, Some(Ok(json!({"id": 7}))));
}

#[tokio::test]
async fn an_error_answer_is_the_callbacks_throw() {
    let mut fixture = Fixture::new();
    let reply = fixture.call(json!(null)).await;
    fixture.next().await;
    fixture.answer("vc:1", Err("TypeError: x is undefined".to_owned()));
    assert_eq!(answered(reply).await, Some(Err(CallbackError::Threw("TypeError: x is undefined".to_owned()))));
}

#[tokio::test]
async fn a_call_the_run_stops_waiting_for_is_cancelled_and_a_late_answer_noted() {
    let mut fixture = Fixture::new();
    let reply = fixture.call(json!(1)).await;
    assert_eq!(fixture.next().await["id"], "vc:1");
    drop(reply);
    let cancel = json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": "vc:1"}});
    assert_eq!(fixture.next().await, cancel);
    fixture.answer("vc:1", Ok(json!(1)));
    fixture.answer("vc:99", Ok(json!(1)));
    for _ in 0..2 {
        let note = fixture.notes.recv().await.unwrap_or_default();
        assert_eq!(note, "an answer came to a callback nothing waits for any more, so it was dropped");
    }
}

#[tokio::test]
async fn an_input_over_the_frame_limit_is_refused_without_a_request() {
    let mut fixture = Fixture::new();
    let reply = fixture.call(json!("x".repeat(vc_contracts::MAX_FRAME + 1))).await;
    let Some(Err(CallbackError::Refused(reason))) = answered(reply).await else { panic!("not refused") };
    assert_eq!(reason, "its input is 16777219 bytes, over the 16777216-byte message limit");
    let _reply = fixture.call(json!(2)).await;
    let next = fixture.next().await;
    assert_eq!((&next["id"], &next["params"]["input"]), (&json!("vc:1"), &json!(2)));
}

#[tokio::test]
async fn at_most_64_callbacks_wait_for_the_sdk_at_once() {
    let mut fixture = Fixture::new();
    let mut replies = Vec::new();
    for n in 0..65 {
        replies.push(fixture.call(json!(n)).await);
    }
    let mut sent = Vec::new();
    for _ in 0..64 {
        sent.push(fixture.next().await);
    }
    let more = tokio::time::timeout(Duration::from_millis(100), fixture.sent.recv()).await;
    assert!(more.is_err(), "a 65th request was sent: {more:?}");
    let first = &sent[0];
    fixture.answer(first["id"].as_str().unwrap_or_default(), Ok(json!("done")));
    let last = fixture.next().await;
    let waited = (0..65).find(|n| sent.iter().all(|frame| frame["params"]["input"] != *n));
    assert_eq!(last["params"]["input"], json!(waited));
    let index = first["params"]["input"].as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or_default();
    assert_eq!(answered(replies.swap_remove(index)).await, Some(Ok(json!("done"))));
}

#[tokio::test]
async fn a_call_the_run_stops_waiting_for_while_stdout_is_full_is_never_sent() {
    let (calls, inbox) = mpsc::channel(8);
    let ((out, mut sent), (to_notes, _notes)) = (mpsc::channel(1), mpsc::unbounded_channel());
    let (_answers, _task) = spawn(inbox, (out, to_notes));
    let (first, _first_reply) = CallbackCall::new("cb1", json!(1));
    let (second, second_reply) = CallbackCall::new("cb1", json!(2));
    calls.send(first).await.ok();
    calls.send(second).await.ok();
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(second_reply);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(sent.recv().await.map(|frame| frame["params"]["input"].clone()), Some(json!(1)));
    let more = tokio::time::timeout(Duration::from_millis(100), sent.recv()).await;
    assert!(more.is_err(), "the abandoned call went out: {more:?}");
}
