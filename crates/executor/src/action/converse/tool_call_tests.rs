//! A `call:` tool (D1359, D1375): sent with the model's arguments, its result rendered over its
//! response, its exchanges and cleanups kept, its saves dropped, and a refused api never sent.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};
use vc_model::{ActionId, ApiId, Method, OwnerKey, ToolCall, ToolKind, ToolSource};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use super::tool_actions;
use crate::fixture::{Fixture, json_response};
use crate::loop_fixture::{calling, chat_loop, saying};
use crate::{ActionCx, ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// A looped call whose `cancel` tool calls `DELETE /orders/${var.userId}` with
/// `userId: ${tool.args.orderId}`, its result `result` (`${response.body}` when `None`).
fn cancelling(result: Option<&str>) -> (Fixture, ActionId, ApiId) {
    let (mut fixture, call) = chat_loop(5, Vec::new());
    let cleanup = fixture.call("/restore");
    let tool = fixture.creating("/orders", cleanup);
    let path = fixture.template("/orders/${var.userId}");
    let api = fixture.api_mut(tool);
    (api.path, api.method) = (path, Method::Delete);
    let api = api.id;
    fixture.action_mut(tool).vars.values = fixture.vars(&[("userId", "${tool.args.orderId}")]);
    fixture.action_mut(tool).save.values = fixture.vars(&[("token", "${tool.args.orderId}")]);
    let result = fixture.value(result.unwrap_or("${response.body}"));
    let source = ToolSource::Call(ToolCall { action: tool, result });
    let tool = vc_model::Tool { source, span: crate::fixture::span() };
    if let Some(spec) = fixture.action_mut(call).agent_loop.as_mut() {
        spec.tools.insert("cancel".to_owned(), tool);
    }
    (fixture, call, api)
}

/// A status and a JSON body.
type Answer = (u16, Value);

/// The apis refused to tools, with the rule.
type Refused = BTreeMap<ApiId, String>;

/// Runs `call` in `cx`'s program against `answers` (status, body) in turn.
async fn run(
    fixture: Fixture,
    call: ActionId,
    (answers, refused): (&[Answer], Refused),
) -> (ActionReport, Vec<Recorded>) {
    let answers = answers.iter().map(|(code, body)| Ok(json_response(*code, body))).collect();
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::scripted(answers)));
    let executors = Arc::new(ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8))));
    let inputs = crate::fixture::inputs(&[]);
    let cx = Arc::new(ActionCx::new(Arc::new(fixture.program), executors, inputs).with_refused_tools(refused));
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    (cx.executors.execute(request).await, recordings.take())
}

fn codes(report: &ActionReport) -> Vec<&str> {
    let codes = report.warnings.iter().filter_map(|warning| warning.code.as_deref());
    codes.filter(|code| *code != "V5144").collect()
}

/// The content of the `n`-th tool reply the second model turn was sent.
fn reply(recorded: &[Recorded], n: usize) -> Value {
    let sent = crate::fixture::sent_json(&recorded[recorded.len() - 1].request);
    sent["messages"][2 + n]["content"].clone()
}

#[tokio::test]
async fn a_call_tool_sends_the_model_s_argument_as_one_encoded_segment_and_gives_the_model_the_body() {
    let (fixture, call, api) = cancelling(None);
    let answers = [
        (200, calling(&[("c1", "cancel", r#"{"orderId":"44/11?x"}"#)])),
        (200, json!({"status": "cancelled"})),
        (200, saying("Cancelled.")),
    ];
    let (report, recorded) = run(fixture, call, (&answers, BTreeMap::new())).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert_eq!(recorded[1].request.uri.to_string(), "http://api.test/orders/44%2F11%3Fx", "the host is the api's");
    assert_eq!(recorded[1].request.method, http::Method::DELETE);
    assert_eq!(reply(&recorded, 0), json!(r#"{"status":"cancelled"}"#));
    let looped = report.looped.as_deref().expect("looped");
    let apis: Vec<_> = looped.notes.iter().map(|note| note.api).collect();
    let model = looped.notes[0].api;
    assert_eq!(apis, [model, Some(api), model], "the tool's exchange is noted under its own api");
    let record = &looped.transcript.turns[0].tools[0];
    assert_eq!((record.kind, record.exchange), (Some(ToolKind::Call), Some(1)));
    assert_eq!(report.exchanges.len(), 3);
    assert!(report.saved.is_empty(), "the tool's saves are dropped: {:?}", report.saved);
    assert_eq!(report.cleanups.len(), 1, "the tool's cleanup is kept");
}

#[tokio::test]
async fn a_written_result_renders_over_the_tool_s_response_with_the_tool_root() {
    let (fixture, call, _) = cancelling(Some("${tool.name} gave ${response.status}: ${response.body.status}"));
    let answers = [
        (200, calling(&[("c1", "cancel", r#"{"orderId":"1"}"#)])),
        (200, json!({"status": "cancelled"})),
        (200, saying("ok")),
    ];
    let (_, recorded) = run(fixture, call, (&answers, BTreeMap::new())).await;
    assert_eq!(reply(&recorded, 0), json!("cancel gave 200: cancelled"));
}

#[tokio::test]
async fn a_tool_call_that_fails_its_status_check_gives_an_error_result_and_v5155_and_the_step_goes_on() {
    let (fixture, call, _) = cancelling(None);
    let answers = [
        (200, calling(&[("c1", "cancel", r#"{"orderId":"1"}"#)])),
        (409, json!({"error": "shipped"})),
        (200, saying("It has shipped.")),
    ];
    let (report, recorded) = run(fixture, call, (&answers, BTreeMap::new())).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert_eq!(codes(&report), ["V5155"]);
    let error = reply(&recorded, 0).as_str().unwrap_or_default().to_owned();
    assert!(error.contains("failed: ") && error.contains("409"), "{error}");
    assert!(report.warnings.iter().any(|warning| warning.message.contains("the tool `cancel` gave no result")));
    assert_eq!(report.exchanges.len(), 3, "the failed call's exchange is kept");
    assert!(report.cleanups.is_empty(), "a 409 registers no cleanup");
}

#[tokio::test]
async fn a_tool_whose_api_the_profile_refuses_is_never_sent_and_the_model_is_told() {
    let (fixture, call, api) = cancelling(None);
    let refused = BTreeMap::from([(api, "no profile: agents.call.delete is deny".to_owned())]);
    let answers = [(200, calling(&[("c1", "cancel", r#"{"orderId":"1"}"#)])), (200, saying("I cannot."))];
    let (report, recorded) = run(fixture, call, (&answers, refused)).await;
    assert_eq!(recorded.len(), 2, "no request to the tool's api");
    assert!(recorded.iter().all(|recorded| !recorded.request.uri.path().starts_with("/orders")));
    let error = reply(&recorded, 0).as_str().unwrap_or_default().to_owned();
    assert!(
        error.contains("the profile does not allow a tool to call") && error.contains("agents.call.delete is deny")
    );
    assert_eq!(codes(&report), ["V5155"]);
    let warned = report.warnings.iter().find(|warning| warning.code.as_deref() == Some("V5155"));
    let message = warned.map(|warning| warning.message.as_str()).unwrap_or_default();
    assert!(message.contains("`cancel`") && message.contains("agents.call.delete is deny"), "{message}");
}

#[tokio::test]
async fn the_start_up_check_reaches_every_call_tool_s_action() {
    let (mut fixture, call, _) = cancelling(None);
    let tools = tool_actions(&fixture.program.actions[call.index() as usize]);
    assert_eq!(tools.len(), 1);
    let gone = ActionId::new(999);
    if let Some(ToolSource::Call(tool)) = fixture
        .action_mut(call)
        .agent_loop
        .as_mut()
        .and_then(|spec| spec.tools.get_mut("cancel"))
        .map(|tool| &mut tool.source)
    {
        tool.action = gone;
    }
    let executors = ActionExecutors::standard(PipelineParts::new(
        Arc::new(FakeTransport::scripted(Vec::new())),
        HostLimits::spawn(1),
    ));
    let checked = executors.check(&fixture.program, vec![call]);
    assert!(matches!(checked, Err(crate::ExecutorError::UnknownAction(id)) if id == gone), "{checked:?}");
}
