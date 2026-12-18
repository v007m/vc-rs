//! Reading an answer through a format plugin in a call (D1432, D1435–D1438): `response.ai` is
//! the plugin's answer, priced; a non-2xx is not read; each read failure is judged as V5143 is.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use serde_json::{Value, json};
use vc_interfaces::{PluginError, PluginFormat, PluginKind, PluginManifest, PluginPermissions, Secrets, Transport};
use vc_model::{
    ActionId, AiFormatName, AiSpec, Expect, HookRef, HttpResponse, HttpRetry, Method, OwnerKey, PluginFormatRef, Poll,
    Price,
};
use vc_testkit::{FakeHooks, FakePlugin, FakeTransport};

use crate::fixture::{Fixture, json_response};
use crate::{
    ActionCx, ActionExecutors, ActionReport, ActionRequest, FormatPlugin, Frame, HostLimits, PipelineParts,
    PluginFormats,
};

/// Gemini's `streamGenerateContent` without `alt=sse`: one JSON array of chunks.
pub fn chunks() -> Value {
    json!([
        {"candidates": [{"content": {"parts": [{"text": "echo: "}]}}], "modelVersion": "gemini-2.5-flash"},
        {"candidates": [{"content": {"parts": [{"text": "hi"}]}, "finishReason": "STOP"}],
         "usageMetadata": {"promptTokenCount": 3, "candidatesTokenCount": 2}, "modelVersion": "gemini-2.5-flash"},
    ])
}

/// What the plugin reads in [`chunks`].
pub fn read() -> Value {
    json!({"text": "echo: hi", "finishReason": "STOP", "model": "gemini-2.5-flash",
           "usage": {"inputTokens": 3, "outputTokens": 2}})
}

/// The manifest of `geminiArray`, adding `gemini-array` and granted `secrets`.
pub fn manifest(secrets: &[&str]) -> PluginManifest {
    PluginManifest {
        id: "geminiArray".to_owned(),
        version: "1.0.0".to_owned(),
        kind: PluginKind::Format,
        command: "python3".to_owned(),
        args: Vec::new(),
        permissions: PluginPermissions {
            secrets: secrets.iter().map(|name| (*name).to_owned()).collect(),
            ..PluginPermissions::default()
        },
        types: Vec::new(),
        scorers: Vec::new(),
        formats: vec![PluginFormat { name: "gemini-array".to_owned() }],
    }
}

/// `geminiArray` answering `format/read` with `answer`, each params it is sent heard.
pub fn plugin(
    answer: impl Fn(&Value) -> Result<Value, PluginError> + Send + Sync + 'static,
) -> (FakePlugin, mpsc::Receiver<Value>) {
    let (seen, heard) = mpsc::channel();
    let fake = FakePlugin::new(manifest(&[]), &Secrets::new()).on("format/read", move |params, _| {
        drop(seen.send(params.clone()));
        answer(params)
    });
    (fake, heard)
}

/// The run's format plugins: `plugin` reading `gemini-array`, sent the rules' masking unless
/// not `redacted`.
pub fn formats(plugin: FakePlugin, redacted: bool) -> PluginFormats {
    let reader = FormatPlugin::new(Arc::new(plugin), "blake3-a".to_owned()).redacted(redacted);
    PluginFormats::new().with("gemini-array", reader)
}

/// A `POST …:streamGenerateContent` call read by `gemini-array`, saving `name` from
/// `response.ai.text`.
pub fn gemini() -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let call = fixture.call("/v1beta/models/gemini-2.5-flash:streamGenerateContent");
    let saves = fixture.vars(&[("name", "${response.ai.text}")]);
    let api = fixture.api_mut(call);
    api.method = Method::Post;
    let plugin = Some(PluginFormatRef { plugin: "geminiArray".to_owned(), name: "gemini-array".to_owned() });
    api.ai = Some(AiSpec { format: AiFormatName::Plugin, price: None, paths: None, plugin });
    api.save.values = saves;
    (fixture, call)
}

/// Parts sending through a transport answering `responses` in turn, reading with `formats`.
pub fn parts(responses: Vec<HttpResponse>, formats: PluginFormats) -> (PipelineParts, Arc<FakeTransport>) {
    let fake = Arc::new(FakeTransport::scripted(responses.into_iter().map(Ok).collect()));
    let transport: Arc<dyn Transport> = Arc::clone(&fake) as Arc<dyn Transport>;
    (PipelineParts::new(transport, HostLimits::spawn(8)).with_formats(formats), fake)
}

pub async fn execute(cx: &Arc<ActionCx>, call: ActionId) -> ActionReport {
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(cx), frame: Frame::default() };
    cx.executors.execute(request).await
}

pub fn code(report: &ActionReport) -> Option<&str> {
    report.outcome.failure().and_then(|failure| failure.code.as_deref())
}

/// How a test plugin answers `format/read`.
type Answering = fn() -> Result<Value, PluginError>;

/// Runs the `gemini` call with `plugin` answering, the transport answering `responses`.
async fn run(plugin: FakePlugin, responses: Vec<HttpResponse>) -> (ActionReport, Arc<FakeTransport>) {
    let (fixture, call) = gemini();
    let (parts, fake) = parts(responses, formats(plugin, true));
    let cx = fixture.cx(ActionExecutors::standard(parts));
    (execute(&cx, call).await, fake)
}

#[tokio::test]
async fn response_ai_is_the_plugins_answer_priced_by_the_model_it_names() {
    let (plugin, heard) = plugin(|_| Ok(read()));
    let (mut fixture, call) = gemini();
    let price = Price { input: 2_000_000, output: 8_000_000, cached_input: None, cache_write: None };
    let _: Option<Price> = fixture.program.config.ai_prices.insert("gemini-2.5-flash".to_owned(), price);
    let (parts, fake) = parts(vec![json_response(200, &chunks())], formats(plugin, true));
    let report = execute(&fixture.cx(ActionExecutors::standard(parts)), call).await;
    assert_eq!(report.outcome.failure(), None, "{:?}", report.checks);
    let ai = &report.response.as_ref().unwrap()["ai"];
    assert_eq!(
        (&ai["text"], &ai["finishReason"], &ai["model"], &ai["usage"]["outputTokens"]),
        (&json!("echo: hi"), &json!("stop"), &json!("gemini-2.5-flash"), &json!(2))
    );
    assert_eq!(ai["cost"], json!(0.000_022), "3 input tokens at $2 and 2 output at $8 a million");
    let rate = &report.response.as_ref().unwrap()["rate"];
    assert!(rate.get("outputTokens").is_some(), "the rate is the read answer's: {rate}");
    assert_eq!(report.saved.get("name"), Some(&json!("echo: hi")));
    let params = heard.try_recv().unwrap();
    assert_eq!((&params["format"], &params["response"]["body"]), (&json!("gemini-array"), &chunks()));
    assert!(heard.try_recv().is_err(), "one read per response");
    assert_eq!(fake.calls(), 1);
}

#[tokio::test]
async fn a_non_2xx_is_not_read_and_left_to_the_status_check() {
    let (plugin, heard) = plugin(|_| Ok(read()));
    let (report, _) = run(plugin, vec![json_response(500, &json!({"error": "down"}))]).await;
    assert!(heard.try_recv().is_err(), "the plugin is never asked");
    assert_eq!(report.response.as_ref().unwrap()["ai"], Value::Null);
    assert_ne!(code(&report), Some("V5143"), "{:?}", report.outcome);
}

#[tokio::test]
async fn each_read_failure_fails_the_call_as_v5143_does_and_holds_back_its_saves() {
    let cases: [(Answering, &str); 4] = [
        (|| Ok(json!({"mismatch": {"path": "body[0]", "expected": "a chunk"}})), "V5143"),
        (|| Ok(json!({"text": 3})), "V5158"),
        (|| Err(PluginError::Crashed { plugin: "geminiArray".to_owned(), reason: "exit 1".to_owned() }), "V5118"),
        (
            || {
                let (plugin, method) = ("geminiArray".to_owned(), "format/read".to_owned());
                Err(PluginError::Remote { plugin, method, code: -32_000, message: "boom".to_owned() })
            },
            "V5118",
        ),
    ];
    for (answer, expected) in cases {
        let (plugin, _) = plugin(move |_| answer());
        let (report, _) = run(plugin, vec![json_response(200, &chunks())]).await;
        assert_eq!(code(&report), Some(expected), "{:?}", report.outcome);
        assert_eq!(report.response.as_ref().unwrap()["ai"], Value::Null);
        assert!(report.saved.is_empty(), "{expected}: saves are held back");
        let unread = report.checks.iter().find(|check| !check.passed).unwrap();
        assert_eq!(unread.kind, vc_model::CheckKind::Ai, "one failed check stands in for `expect.ai`");
    }
}

#[tokio::test]
async fn an_unusable_plugin_fails_the_call_before_it_is_sent() {
    let (fixture, call) = gemini();
    let unusable = PluginFormats::new().unusable("gemini-array", ("geminiArray", "not listed in `plugins:`"));
    let (parts, fake) = parts(vec![json_response(200, &chunks())], unusable);
    let report = execute(&fixture.cx(ActionExecutors::standard(parts)), call).await;
    assert_eq!(code(&report), Some("V5118"));
    let failure = report.outcome.failure().unwrap();
    assert!(failure.message.ends_with("could not start: not listed in `plugins:`"), "{}", failure.message);
    assert_eq!(fake.calls(), 0, "no model call is wasted");
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_does_not_answer_within_30s_is_v5118() {
    let stalling = FakePlugin::new(manifest(&[]), &Secrets::new()).stalling("format/read");
    let (report, _) = run(stalling, vec![json_response(200, &chunks())]).await;
    assert_eq!(code(&report), Some("V5118"));
    let failure = report.outcome.failure().unwrap();
    assert!(failure.message.contains("did not answer `format/read` within 30s"), "{}", failure.message);
}

#[tokio::test(start_paused = true)]
async fn a_retried_call_is_read_once_and_each_poll_response_is_read() {
    let (retried, heard) = plugin(|_| Ok(read()));
    let (mut fixture, call) = gemini();
    let retry = HttpRetry { attempts: 1, jitter: false, methods: vec![Method::Post], ..HttpRetry::default() };
    fixture.api_mut(call).http_retry = Some(retry);
    let (sending, _) = parts(vec![vc_testkit::status(503), json_response(200, &chunks())], formats(retried, true));
    let report = execute(&fixture.cx(ActionExecutors::standard(sending)), call).await;
    assert_eq!(report.outcome.failure(), None, "{:?}", report.outcome);
    assert_eq!(heard.try_iter().count(), 1, "the 503 attempt is not read");

    let (polled, heard) = plugin(|params: &Value| {
        let done = params["response"]["body"][0]["done"].as_bool().unwrap_or(false);
        Ok(json!({"text": if done { "done" } else { "working" }}))
    });
    let (mut fixture, call) = gemini();
    let until = vc_model::Check {
        kind: vc_model::CheckKind::Ai,
        target: Some(vc_model::Path { segments: vec![vc_model::Segment::Key("text".to_owned())] }),
        matcher: vc_model::Matcher::Equals(vc_model::TemplateValue::String(crate::fixture::literal("done"))),
        origin: vc_model::Origin::Action(call),
        span: crate::fixture::span(),
    };
    let secs = |secs| vc_model::Duration::new(Duration::from_secs(secs));
    let until = Expect { checks: vec![until], replace: false };
    fixture.action_mut(call).poll = Some(Poll { until, every: secs(1), timeout: secs(5) });
    let bodies = [json!([{"done": false}]), json!([{"done": true}])];
    let (polling, _) = parts(bodies.iter().map(|body| json_response(200, body)).collect(), formats(polled, true));
    let report = execute(&fixture.cx(ActionExecutors::standard(polling)), call).await;
    assert_eq!(report.outcome.failure(), None, "{:?}", report.outcome);
    assert_eq!(heard.try_iter().count(), 2, "`poll.until` reads each response's `ai`");
}

#[tokio::test]
async fn an_after_response_hook_sees_the_answer_read() {
    let (plugin, _) = plugin(|_| Ok(read()));
    let (mut fixture, call) = gemini();
    fixture.api_mut(call).hooks.after_response = vec![HookRef { file: "hooks/log.ts".into(), export: "log".into() }];
    let hooks = FakeHooks::new().on("hooks/log.ts#log", |call: &vc_interfaces::HookCall| {
        assert_eq!(call.input["response"]["ai"]["text"], json!("echo: hi"));
        Ok(vc_interfaces::HookOutput::new(Value::Null))
    });
    let (parts, _) = parts(vec![json_response(200, &chunks())], formats(plugin, true));
    let parts = parts.with_hook_runner(Arc::new(hooks));
    let report = execute(&fixture.cx(ActionExecutors::standard(parts)), call).await;
    assert_eq!(report.outcome.failure(), None, "{:?}", report.outcome);
}

#[path = "format_read_security_tests.rs"]
mod security;
