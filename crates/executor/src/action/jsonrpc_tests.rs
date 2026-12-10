use std::sync::Arc;

use bytes::Bytes;
use http::header::{ACCEPT, CONTENT_TYPE};
use serde_json::json;
use vc_diagnostics::Code;
use vc_model::{
    ActionId, BodySpec, Check, CheckKind, HttpResponse, JsonrpcBody, Matcher, Method, Origin, OwnerKey, Path, Protocol,
    RenderedRequest, Segment, StatusPattern, TemplateValue,
};
use vc_testkit::{FakeTransport, RecordingTransport};

use crate::fixture::{self, Fixture, sent_header, sent_json};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PendingCleanup, PipelineParts};

/// A `users.get` answer for Ada.
const ADA: &str = r#"{"jsonrpc": "2.0", "result": {"id": "u-7", "name": "Ada"}, "id": 1}"#;

/// The demo's answer for a user it does not have.
const MISSING: &str =
    r#"{"jsonrpc": "2.0", "error": {"code": -32001, "message": "No such user", "data": {"id": "0"}}, "id": 1}"#;

/// A call of a `jsonrpc` api at `/rpc` calling `method` with `params`, as the compiler builds one,
/// saving `userId` from the result, whose cleanup is a call of its own.
fn jsonrpc(method: &str, params: Option<TemplateValue>) -> (Fixture, ActionId, ActionId) {
    let mut fixture = Fixture::new();
    let delete = fixture.call("/rpc");
    let call = fixture.creating("/rpc", delete);
    let saves = fixture.vars(&[("userId", "${response.body.result.id}")]);
    let api = fixture.api_mut(call);
    let body = BodySpec::Jsonrpc(JsonrpcBody { method: method.to_owned(), params });
    (api.protocol, api.method, api.body) = (Protocol::Jsonrpc, Method::Post, body);
    api.save.values = saves;
    (fixture, call, delete)
}

fn answer(code: u16, body: &str) -> HttpResponse {
    HttpResponse { body: Bytes::from(body.to_owned()), ..vc_testkit::status(code) }
}

/// The reports of `call` run `times` times in one run, each answered with `body`, and what each sent.
async fn sent(
    (fixture, call, _): (Fixture, ActionId, ActionId),
    times: usize,
    body: &str,
) -> (Vec<ActionReport>, Vec<RenderedRequest>) {
    let fake = FakeTransport::scripted((0..times).map(|_| Ok(answer(200, body))).collect());
    let (transport, recordings) = RecordingTransport::new(Arc::new(fake));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let mut reports = Vec::new();
    for _ in 0..times {
        let request =
            ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
        reports.push(cx.executors.execute(request).await);
    }
    (reports, recordings.take().into_iter().map(|recording| recording.request).collect())
}

async fn run(call: (Fixture, ActionId), answer: HttpResponse) -> ActionReport {
    let fake = FakeTransport::scripted(vec![Ok(answer)]);
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(fake), HostLimits::spawn(8)));
    let cx = call.0.cx(executors);
    let request = ActionRequest { action: call.1, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    cx.executors.execute(request).await
}

fn failed_code(report: &ActionReport) -> Option<String> {
    report.outcome.failure().and_then(|failure| failure.code.clone())
}

fn failure(report: &ActionReport) -> Option<String> {
    report.outcome.failure().map(|failure| failure.message.clone())
}

/// `expect.error.<path>: value`, written on the step.
fn error_is(call: ActionId, path: &[&str], value: TemplateValue) -> Check {
    let segments = path.iter().map(|key| Segment::Key((*key).to_owned())).collect();
    let target = (!path.is_empty()).then_some(Path { segments });
    let (matcher, origin, span) = (Matcher::Equals(value), Origin::Action(call), fixture::span());
    Check { kind: CheckKind::Error, target, matcher, origin, span }
}

fn number(value: i64) -> TemplateValue {
    TemplateValue::Number(value.into())
}

#[tokio::test]
async fn a_jsonrpc_call_posts_the_envelope_with_its_method_rendered_params_and_an_id() {
    let fixture = Fixture::new();
    let params = TemplateValue::Map([("id".to_owned(), fixture.value("${var.userId}"))].into());
    let (mut fixture, call, delete) = jsonrpc("users.get", Some(params));
    fixture.program.config.vars.values = fixture.vars(&[("userId", "1")]);
    let (_, requests) = sent((fixture, call, delete), 1, ADA).await;
    let request = &requests[0];
    assert_eq!((request.method.as_str(), request.uri.to_string()), ("POST", "http://api.test/rpc".to_owned()));
    assert_eq!(
        sent_json(request),
        json!({ "jsonrpc": "2.0", "method": "users.get", "params": { "id": "1" }, "id": 1 })
    );
    assert_eq!(
        (sent_header(request, CONTENT_TYPE), sent_header(request, ACCEPT)),
        ("application/json", "application/json")
    );
}

#[tokio::test]
async fn unset_params_are_left_out_and_a_list_is_sent_as_a_list() {
    let (_, requests) = sent(jsonrpc("system.ping", None), 1, ADA).await;
    assert_eq!(requests[0].body, Bytes::from(r#"{"id":1,"jsonrpc":"2.0","method":"system.ping"}"#));
    let (_, requests) = sent(jsonrpc("math.add", Some(TemplateValue::List(vec![number(1), number(2)]))), 1, ADA).await;
    assert_eq!(sent_json(&requests[0])["params"], json!([1, 2]));
}

#[tokio::test]
async fn params_that_are_neither_a_map_nor_a_list_fail_before_anything_is_sent() {
    let (reports, requests) = sent(jsonrpc("users.get", Some(number(7))), 1, ADA).await;
    assert!(requests.is_empty(), "nothing sent");
    assert_eq!(failed_code(&reports[0]), Some(Code::V5111.to_string()));
    assert_eq!(failure(&reports[0]).as_deref(), Some("`jsonrpc.params` is neither a map nor a list"));
}

#[tokio::test]
async fn each_request_of_a_run_gets_the_next_id_and_a_new_run_starts_again() {
    let (reports, requests) = sent(jsonrpc("users.get", None), 3, ADA).await;
    let ids: Vec<_> = requests.iter().map(|request| sent_json(request)["id"].clone()).collect();
    assert_eq!(ids, [json!(1), json!(2), json!(3)], "D1143: counted per run");
    assert!(reports.iter().all(|report| report.outcome.failure().is_none()));
    let (_, again) = sent(jsonrpc("users.get", None), 1, ADA).await;
    assert_eq!(sent_json(&again[0])["id"], json!(1), "no state outlives a run");
}

#[tokio::test]
async fn a_written_accept_is_sent_as_written() {
    let (mut fixture, call, delete) = jsonrpc("users.get", None);
    fixture.action_mut(call).headers = fixture.templates(&[("Accept", "application/json-rpc")]);
    let (_, requests) = sent((fixture, call, delete), 1, ADA).await;
    assert_eq!(sent_header(&requests[0], ACCEPT), "application/json-rpc");
}

#[tokio::test]
async fn a_result_answer_saves_and_registers_the_cleanup() {
    let (fixture, call, delete) = jsonrpc("users.get", None);
    let report = run((fixture, call), answer(200, ADA)).await;
    assert_eq!((report.outcome.failure(), report.checks.len()), (None, 1), "the status check only");
    assert_eq!(report.saved.get("userId"), Some(&json!("u-7")));
    assert_eq!(report.cleanups, vec![PendingCleanup::new(delete)]);
}

#[tokio::test]
async fn an_error_answer_fails_with_v5139_naming_it_and_holds_back_the_save_and_the_cleanup() {
    let (fixture, call, _) = jsonrpc("users.get", None);
    let report = run((fixture, call), answer(200, MISSING)).await;
    assert_eq!(failed_code(&report), Some(Code::V5139.to_string()), "D1144: a 200 with an error fails");
    let reason = "expect.error: the answer is a JSON-RPC error: -32001 No such user; check it with `expect.error` \
                  if the call is meant to fail";
    assert_eq!(failure(&report).as_deref(), Some(reason));
    assert_eq!((report.saved.len(), report.cleanups.len(), report.warnings.len()), (0, 0, 0));
    let default = report.checks.iter().find(|check| check.kind == CheckKind::Error).unwrap();
    assert!(matches!(default.origin, Origin::Api(_)), "the default is the api's");
    assert_eq!(default.actual.as_ref().unwrap()["data"], json!({ "id": "0" }));
}

#[tokio::test]
async fn an_error_check_matches_part_of_the_error_and_the_save_and_cleanup_stay_held_back() {
    let (mut fixture, call, _) = jsonrpc("users.get", None);
    let message = TemplateValue::String(fixture::literal("No such user"));
    fixture.action_mut(call).expect.checks =
        vec![error_is(call, &["code"], number(-32001)), error_is(call, &["message"], message)];
    let report = run((fixture, call), answer(200, MISSING)).await;
    assert_eq!(report.outcome.failure(), None, "`data` is left unchecked");
    assert_eq!((report.saved.len(), report.cleanups.len(), report.warnings.len()), (0, 0, 0), "D1145");
}

#[tokio::test]
async fn an_error_check_that_does_not_hold_is_the_one_failure() {
    let (mut fixture, call, _) = jsonrpc("users.get", None);
    fixture.action_mut(call).expect.checks = vec![error_is(call, &["code"], number(-32601))];
    let report = run((fixture, call), answer(200, MISSING)).await;
    assert_eq!(failed_code(&report), Some(Code::V5101.to_string()));
    let failed: Vec<_> = report.checks.iter().filter(|check| !check.passed).map(|check| check.kind).collect();
    assert_eq!(failed, [CheckKind::Error], "no default check joins it");
    assert_eq!(failure(&report).as_deref(), Some("expect.error.code: expected -32601, got -32001"));
}

#[tokio::test]
async fn an_error_null_beside_a_result_is_no_error() {
    const NULL_ERROR: &str = r#"{"jsonrpc": "2.0", "result": {"id": "u-7", "name": "Ada"}, "error": null, "id": 1}"#;
    let (fixture, call, delete) = jsonrpc("users.get", None);
    let report = run((fixture, call), answer(200, NULL_ERROR)).await;
    assert_eq!(report.outcome.failure(), None);
    assert_eq!(report.cleanups, vec![PendingCleanup::new(delete)]);
    let (mut fixture, call, _) = jsonrpc("users.get", None);
    fixture.action_mut(call).expect.checks = vec![error_is(call, &["code"], number(-32001))];
    let report = run((fixture, call), answer(200, NULL_ERROR)).await;
    assert_eq!(failure(&report).as_deref(), Some("expect.error.code: the answer has a `result`, not an `error`"));
}

#[tokio::test]
async fn an_error_check_on_a_result_answer_fails_saying_so() {
    let (mut fixture, call, _) = jsonrpc("users.get", None);
    fixture.action_mut(call).expect.checks = vec![error_is(call, &["code"], number(-32001))];
    let report = run((fixture, call), answer(200, ADA)).await;
    assert_eq!(failed_code(&report), Some(Code::V5101.to_string()));
    assert_eq!(failure(&report).as_deref(), Some("expect.error.code: the answer has a `result`, not an `error`"));
}

#[tokio::test]
async fn a_2xx_answer_that_is_not_jsonrpc_fails_with_v5139_and_registers_no_cleanup() {
    let bodies = [
        ("<html>home</html>", "the body is not a JSON object"),
        (r#"{"result": 1}"#, "the body has no `jsonrpc: \"2.0\"`"),
        (r#"{"jsonrpc": "1.0", "result": 1}"#, "the body has no `jsonrpc: \"2.0\"`"),
        (r#"{"jsonrpc": "2.0", "id": 1}"#, "the body has neither a `result` nor an `error`"),
        (r#"{"jsonrpc": "2.0", "error": "boom"}"#, "its `error` is not an object"),
    ];
    for (body, what) in bodies {
        let (fixture, call, _) = jsonrpc("users.get", None);
        let report = run((fixture, call), answer(200, body)).await;
        assert_eq!(failed_code(&report), Some(Code::V5139.to_string()), "{body}");
        let expected = format!("expect.error: The answer is not a JSON-RPC answer: {what}");
        assert_eq!(failure(&report), Some(expected), "{body}");
        assert_eq!((report.saved.len(), report.cleanups.len()), (0, 0), "{body}");
    }
}

#[tokio::test]
async fn a_non_2xx_answer_that_is_not_jsonrpc_is_left_to_the_status_check() {
    let (fixture, call, _) = jsonrpc("users.get", None);
    let report = run((fixture, call), answer(502, "<html>bad gateway</html>")).await;
    assert_eq!(failed_code(&report), Some(Code::V5101.to_string()), "the status check fails, not V5139");
    let (mut fixture, call, _) = jsonrpc("users.get", None);
    let status = Matcher::Status(vec![StatusPattern::Code(502)]);
    let span = fixture::span();
    fixture.action_mut(call).expect.checks =
        vec![Check { kind: CheckKind::Status, target: None, matcher: status, origin: Origin::Action(call), span }];
    let report = run((fixture, call), answer(502, "<html>bad gateway</html>")).await;
    assert_eq!(report.outcome.failure(), None, "a 502 it expects passes");
}

#[tokio::test]
async fn an_http_api_reads_an_error_member_as_any_body() {
    let (mut fixture, call, delete) = jsonrpc("users.get", None);
    let api = fixture.api_mut(call);
    (api.protocol, api.body) = (Protocol::Http, BodySpec::None);
    api.save.values.clear();
    let report = run((fixture, call), answer(200, MISSING)).await;
    assert_eq!((report.outcome.failure(), report.cleanups.clone()), (None, vec![PendingCleanup::new(delete)]));
}
