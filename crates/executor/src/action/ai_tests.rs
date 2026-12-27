use std::sync::Arc;

use serde_json::{Value, json};
use vc_diagnostics::Code;
use vc_model::{
    ActionId, AiFormatName, AiSpec, Check, CheckKind, ConnectionInfo, Exchange, Matcher, Method, Origin, OwnerKey,
    Path, Price, Protocol, RenderedRequest, ScoreSpec, ScorerName, Segment, TemplateValue, Timing, Verdict,
};
use vc_testkit::FakeTransport;

use super::AiRuntime;
use crate::action::protocol::ProtocolRuntime;
use crate::fixture::{self, Fixture, json_response};
use crate::{
    ActionExecutors, ActionReport, ActionRequest, AiFormats, Descriptors, Frame, HostLimits, PipelineParts,
    ProtocolRuntimes,
};

/// A recorded `openai-chat` answer: `Paris.`, stopped, from `o3-mini`.
fn whole() -> Value {
    serde_json::from_str(include_str!("../../tests/fixtures/ai/openai-chat-whole.json")).unwrap()
}

/// A recorded `openai-chat` stream whose answer is `echo: hello`, as `response.messages` holds it.
fn streamed() -> Value {
    serde_json::from_str(include_str!("../../tests/fixtures/ai/openai-chat-stream.json")).unwrap()
}

/// A `POST /v1/chat/completions` call of an api read as `openai-chat` when `ai` is set, saving
/// `name` from `response.ai.text`.
fn chat(ai: bool) -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let call = fixture.call("/v1/chat/completions");
    let saves = fixture.vars(&[("name", "${response.ai.text}")]);
    let api = fixture.api_mut(call);
    api.method = Method::Post;
    api.ai = ai.then_some(AiSpec { format: AiFormatName::OpenaiChat, price: None, paths: None, plugin: None });
    api.save.values = saves;
    (fixture, call)
}

/// `expect.ai.<key>: value`, written on the step.
fn ai_is(call: ActionId, key: &str, value: &str) -> Check {
    let target = Some(Path { segments: vec![Segment::Key(key.to_owned())] });
    let matcher = Matcher::Equals(TemplateValue::String(fixture::literal(value)));
    Check { kind: CheckKind::Ai, target, matcher, origin: Origin::Action(call), span: fixture::span() }
}

/// `expect.scores.<label>`: a `match` of `response.ai.text` against `value`, gating at 1.
fn exact(fixture: &Fixture, call: ActionId, value: &str) -> Check {
    let target = Some(Path { segments: vec![Segment::Key("exact".to_owned())] });
    let config = std::iter::once(("value".to_owned(), TemplateValue::String(fixture::literal(value)))).collect();
    let of = fixture.value("${response.ai.text}");
    let spec = ScoreSpec {
        scorer: ScorerName::Match,
        of,
        config,
        threshold: Some(1.into()),
        weight: 1.into(),
        model: None,
        plugin: None,
    };
    Check {
        kind: CheckKind::Score,
        target,
        matcher: Matcher::Score(Box::new(spec)),
        origin: Origin::Action(call),
        span: fixture::span(),
    }
}

fn exchange(code: u16, body: &Value) -> Exchange {
    let request = RenderedRequest::new(http::Method::POST, "http://x/v1/chat/completions".parse().unwrap());
    let timing = Timing { total: std::time::Duration::from_secs(2), ..Timing::default() };
    let connection = ConnectionInfo::default();
    Exchange { request, response: json_response(code, body), timing, connection, messages: Vec::new() }
}

async fn run((fixture, call): (Fixture, ActionId), code: u16, body: &Value) -> ActionReport {
    let fake = FakeTransport::scripted(vec![Ok(json_response(code, body))]);
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(fake), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    cx.executors.execute(request).await
}

fn failed_code(report: &ActionReport) -> Option<String> {
    report.outcome.failure().and_then(|failure| failure.code.clone())
}

#[test]
fn an_ai_api_s_response_gains_its_answer_and_rate_or_null_and_any_other_api_s_neither() {
    let (runtimes, descriptors) = (ProtocolRuntimes::standard(), Descriptors::default());
    let (mut fixture, call) = chat(true);
    let api = fixture.api_mut(call).clone();
    let read = runtimes.response((&api, (&descriptors, None)), &exchange(200, &whole())).unwrap();
    let ai = &read["ai"];
    assert_eq!(
        (&ai["text"], &ai["finishReason"], &ai["model"]),
        (&json!("Paris."), &json!("stop"), &json!("o3-mini-2025-01-31"))
    );
    assert_eq!(ai["toolCalls"], json!([]));
    let usage = json!({"inputTokens": 1117, "outputTokens": 46, "cachedTokens": 1024, "cacheWriteTokens": null, "reasoningTokens": 32});
    assert_eq!(ai["usage"], usage);
    assert_eq!(ai["cost"], Value::Null, "only the call prices its answer");
    assert_eq!(read["rate"], json!({"outputTokens": 23.0}), "46 output tokens over the 2s whole");
    let unfit = runtimes.response((&api, (&descriptors, None)), &exchange(200, &json!({}))).unwrap();
    assert_eq!((&unfit["ai"], &unfit["rate"]), (&Value::Null, &json!({"outputTokens": null})), "an unread body");
    let plain = chat(false).0.api_mut(call).clone();
    let read = runtimes.response((&plain, (&descriptors, None)), &exchange(200, &whole())).unwrap();
    assert_eq!((read.get("ai"), read.get("rate")), (None, None), "no ai block, no ai or rate");
}

#[test]
fn response_ai_messages_holds_the_request_s_conversation_and_the_model_s_turn_or_null() {
    let (runtimes, descriptors) = (ProtocolRuntimes::standard(), Descriptors::default());
    let (mut fixture, call) = chat(true);
    let api = fixture.api_mut(call).clone();
    let asked = json!({"role": "user", "content": "Capital of France?"});
    let mut sent = exchange(200, &whole());
    sent.request.body = json!({"model": "o3-mini", "messages": [asked]}).to_string().into();
    let read = runtimes.response((&api, (&descriptors, None)), &sent).unwrap();
    assert_eq!(read["ai"]["messages"], json!([asked, {"role": "assistant", "content": "Paris."}]));
    let read = runtimes.response((&api, (&descriptors, None)), &exchange(200, &whole())).unwrap();
    assert_eq!(read["ai"]["messages"], Value::Null, "a request with no conversation");
    let mut embedded = api;
    embedded.ai = Some(AiSpec { format: AiFormatName::OpenaiEmbeddings, price: None, paths: None, plugin: None });
    let vectors = json!({"data": [{"embedding": [0.1]}], "model": "e", "usage": {"prompt_tokens": 1}});
    sent.response = json_response(200, &vectors);
    let read = runtimes.response((&embedded, (&descriptors, None)), &sent).unwrap();
    assert!(read["ai"].is_object(), "{read}");
    assert_eq!(read["ai"]["messages"], Value::Null, "embeddings do not converse");
}

#[test]
fn a_2xx_that_does_not_fit_is_v5143_naming_the_format_and_path_and_any_other_status_is_left_alone() {
    let (runtimes, descriptors) = (ProtocolRuntimes::standard(), Descriptors::default());
    let (mut fixture, call) = chat(true);
    let runtime = runtimes.bound((&descriptors, None), (&*fixture.api_mut(call), None)).unwrap();
    let read = |code, body: &Value| runtime.errors(&runtime.response(&exchange(code, body)));
    assert_eq!(read(200, &whole()), Ok(Vec::new()));
    let failure = read(200, &json!({})).unwrap_err();
    assert_eq!(failure.code, Some(Code::V5143.to_string()));
    let message = "The response does not fit `ai.format: openai-chat`: `body.choices[0].message`: expected a message";
    assert_eq!(failure.message, message);
    let provider = json!({"error": {"message": "Invalid API key", "type": "invalid_request_error"}});
    assert!(read(200, &provider).unwrap_err().message.contains("the provider said: Invalid API key"));
    assert_eq!(read(401, &provider), Ok(Vec::new()), "the status check judges a 401");
}

#[test]
fn a_stream_s_answer_is_rebuilt_from_its_messages() {
    let formats = AiFormats::standard();
    let spec = AiSpec { format: AiFormatName::OpenaiChat, price: None, paths: None, plugin: None };
    let runtime = AiRuntime {
        inner: ProtocolRuntimes::standard().get(Protocol::Sse).unwrap(),
        format: formats.format(&spec).unwrap(),
        pricing: None,
    };
    let answer = runtime.read(&json!({"status": 200, "messages": streamed()})).unwrap().answer;
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("echo: hello", Some("stop")));
    let broken = json!({"status": 200, "messages": [{"event": "message", "data": {"object": "nope"}}]});
    assert_eq!(runtime.errors(&broken).map_err(|failure| failure.code), Err(Some(Code::V5143.to_string())));
}

#[tokio::test]
async fn expect_ai_judges_the_answer_and_save_reads_response_ai() {
    let (mut fixture, call) = chat(true);
    fixture.action_mut(call).expect.checks = vec![ai_is(call, "text", "Paris."), ai_is(call, "finishReason", "stop")];
    let report = run((fixture, call), 200, &whole()).await;
    assert_eq!(report.outcome.failure(), None);
    let judged: Vec<_> = report.checks.iter().filter(|check| check.kind == CheckKind::Ai).collect();
    assert_eq!(judged.iter().map(|check| check.passed).collect::<Vec<_>>(), [true, true]);
    assert_eq!(report.saved.get("name"), Some(&json!("Paris.")));
    let (mut fixture, call) = chat(true);
    fixture.action_mut(call).expect.checks = vec![ai_is(call, "text", "Rome.")];
    let report = run((fixture, call), 200, &whole()).await;
    let failed = report.checks.iter().find(|check| !check.passed).unwrap();
    assert_eq!((failed.kind, &failed.actual), (CheckKind::Ai, &Some(json!("Paris."))));
}

#[tokio::test]
async fn an_answer_that_does_not_fit_fails_with_v5143_in_place_of_expect_ai_and_saves_nothing() {
    let (mut fixture, call) = chat(true);
    fixture.action_mut(call).expect.checks = vec![ai_is(call, "text", "Paris.")];
    let report = run((fixture, call), 200, &json!({})).await;
    assert_eq!(failed_code(&report), Some(Code::V5143.to_string()));
    let ai: Vec<_> = report.checks.iter().filter(|check| check.kind == CheckKind::Ai).collect();
    assert_eq!(ai.len(), 1, "one failed check in place of the written ones");
    assert_eq!(ai[0].expected, json!("an answer in the api's `ai.format`"));
    assert_eq!(report.saved.len(), 0);
    let report = run(chat(true), 500, &json!({"error": {"message": "overloaded"}})).await;
    assert_ne!(failed_code(&report), Some(Code::V5143.to_string()), "a 500 fails its status check");
}

#[tokio::test]
async fn a_call_prices_its_answer_by_its_model_or_ai_price_and_warns_v5144_without_a_price() {
    let cost = |report: &ActionReport| report.response.as_ref().map(|response| response["ai"]["cost"].clone());
    let warned =
        |report: &ActionReport| report.warnings.iter().filter_map(|warning| warning.code.clone()).collect::<Vec<_>>();
    let report = run(chat(true), 200, &whole()).await;
    assert_eq!(cost(&report), Some(json!(0.000_867_9)), "o3-mini: 93 fresh, 1024 cached, 46 out");
    assert_eq!(warned(&report), Vec::<String>::new());
    let (mut fixture, call) = chat(true);
    let price = Price { input: 2_000_000, output: 8_000_000, cached_input: None, cache_write: None };
    let _: Option<Price> = fixture.program.config.ai_prices.insert("o3-mini-2025-01-31".to_owned(), price);
    let report = run((fixture, call), 200, &whole()).await;
    assert_eq!(cost(&report), Some(json!(0.002_602)), "the config's price wins, cached at `input`");
    let (mut fixture, call) = chat(true);
    fixture.api_mut(call).ai.as_mut().unwrap().price = Some(fixture::literal("in-house"));
    let report = run((fixture, call), 200, &whole()).await;
    assert_eq!(cost(&report), Some(Value::Null));
    assert_eq!(warned(&report), [Code::V5144.to_string()]);
    let warning = &report.warnings[0].message;
    assert!(warning.contains("no price for `in-house`") && warning.contains("`ai.prices`"), "{warning}");
}

#[tokio::test]
async fn a_score_reads_the_answer_and_gives_way_to_v5143_when_there_is_none() {
    let (mut fixture, call) = chat(true);
    fixture.action_mut(call).expect.checks = vec![exact(&fixture, call, "Paris.")];
    let report = run((fixture, call), 200, &whole()).await;
    assert_eq!(report.outcome.failure(), None);
    let score = report.checks.iter().find_map(|check| check.score.clone()).unwrap();
    assert_eq!((score.verdict, score.value), (Verdict::Pass, serde_json::Number::from_f64(1.0)));
    let (mut fixture, call) = chat(true);
    fixture.action_mut(call).expect.checks = vec![exact(&fixture, call, "Rome.")];
    let report = run((fixture, call), 200, &whole()).await;
    assert_eq!(failed_code(&report), Some(Code::V5145.to_string()));
    let (mut fixture, call) = chat(true);
    fixture.action_mut(call).expect.checks = vec![exact(&fixture, call, "Paris.")];
    let report = run((fixture, call), 200, &json!({})).await;
    assert_eq!(failed_code(&report), Some(Code::V5143.to_string()));
    assert!(report.checks.iter().all(|check| check.kind != CheckKind::Score), "no score of an unread answer");
}
