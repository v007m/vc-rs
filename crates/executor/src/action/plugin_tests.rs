use std::sync::Arc;

use bytes::Bytes;
use http::header::CONTENT_TYPE;
use http::{HeaderName, HeaderValue};
use serde_json::json;
use vc_model::{
    ActionId, BodySpec, Check, CheckKind, HttpResponse, Matcher, Method, Origin, OwnerKey, PluginBody, Protocol,
    RenderedRequest, StatusPattern, TemplateValue,
};
use vc_testkit::{FakeTransport, RecordingTransport};

use crate::fixture::{self, Fixture, sent_header, sent_json};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// A call of an api of plugin `kv`'s type `kv`, whose block reads `userId`.
fn plugin_call() -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let call = fixture.call("/unused");
    let block = TemplateValue::Map(
        [("op".to_owned(), fixture.value("get")), ("key".to_owned(), fixture.value("${var.userId}"))].into(),
    );
    fixture.program.config.vars.values = fixture.vars(&[("userId", "u-7")]);
    let api = fixture.api_mut(call);
    let body = BodySpec::Plugin(PluginBody { plugin: "kv".to_owned(), type_name: "kv".to_owned(), block });
    (api.protocol, api.method, api.body) = (Protocol::Plugin, Method::Post, body);
    (fixture, call)
}

/// `call`'s report, `answer` being what the transport hands back, and the request it was handed.
async fn run((fixture, call): (Fixture, ActionId), answer: HttpResponse) -> (ActionReport, Vec<RenderedRequest>) {
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::scripted(vec![Ok(answer)])));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    let report = cx.executors.execute(request).await;
    (report, recordings.take().into_iter().map(|recording| recording.request).collect())
}

#[tokio::test]
async fn a_plugin_call_posts_the_envelope_with_its_rendered_block_to_the_plugin_s_address() {
    let (mut fixture, call) = plugin_call();
    fixture.action_mut(call).timeout = Some(vc_model::Duration::new(std::time::Duration::from_millis(2500)));
    let sym = fixture.api_mut(call).id.sym();
    let api = fixture.program.str(sym).unwrap_or_default().to_owned();
    let answer = HttpResponse { body: Bytes::from_static(br#"{"value":"1"}"#), ..vc_testkit::status(200) };
    let (report, sent) = run((fixture, call), answer).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome.failure());
    let [request] = sent.as_slice() else { panic!("{sent:?}") };
    assert_eq!((request.method.as_str(), request.uri.to_string()), ("POST", "vc-plugin://kv/kv".to_owned()));
    assert_eq!(
        sent_json(request),
        json!({"api": api, "type": "kv", "request": {"op": "get", "key": "u-7"}, "timeoutMs": 2500})
    );
    assert_eq!(sent_header(request, CONTENT_TYPE), "application/json");
}

#[tokio::test]
async fn expect_and_save_read_the_plugin_s_answer_as_the_response() {
    let (mut fixture, call) = plugin_call();
    let kept = fixture.vars(&[("name", "${response.body.value}"), ("region", "${response.headers.kvhit}")]);
    let status = Matcher::Status(vec![StatusPattern::Code(201)]);
    let (origin, span) = (Origin::Action(call), fixture::span());
    let action = fixture.action_mut(call);
    action.save.values = kept;
    action.expect.checks = vec![Check { kind: CheckKind::Status, target: None, matcher: status, origin, span }];
    let mut answer = HttpResponse { body: Bytes::from_static(br#"{"value":"v-1"}"#), ..vc_testkit::status(201) };
    answer.headers.insert(HeaderName::from_static("kvhit"), HeaderValue::from_static("yes"));
    let (report, _) = run((fixture, call), answer).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome.failure());
    assert!(report.checks.iter().all(|check| check.passed), "{:?}", report.checks);
    assert_eq!(serde_json::Value::Object(report.saved), json!({"name": "v-1", "region": "yes"}));
}
