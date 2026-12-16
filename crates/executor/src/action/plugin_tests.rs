use std::sync::Arc;

use bytes::Bytes;
use http::header::CONTENT_TYPE;
use serde_json::json;
use vc_model::{BodySpec, HttpResponse, Method, OwnerKey, PluginBody, Protocol, TemplateValue};
use vc_testkit::{FakeTransport, RecordingTransport};

use crate::fixture::{Fixture, sent_header, sent_json};
use crate::{ActionExecutors, ActionRequest, Frame, HostLimits, PipelineParts};

#[tokio::test]
async fn a_plugin_call_posts_its_rendered_block_to_the_plugin_s_address() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/unused");
    let block = TemplateValue::Map(
        [("op".to_owned(), fixture.value("get")), ("key".to_owned(), fixture.value("${var.userId}"))].into(),
    );
    fixture.program.config.vars.values = fixture.vars(&[("userId", "u-7")]);
    let api = fixture.api_mut(call);
    let body = BodySpec::Plugin(PluginBody { plugin: "kv".to_owned(), type_name: "kv".to_owned(), block });
    (api.protocol, api.method, api.body) = (Protocol::Plugin, Method::Post, body);
    let answer = HttpResponse { body: Bytes::from_static(br#"{"value":"1"}"#), ..vc_testkit::status(200) };
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::scripted(vec![Ok(answer)])));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    let report = cx.executors.execute(request).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome.failure());
    let sent = recordings.take().into_iter().map(|recording| recording.request).collect::<Vec<_>>();
    let [request] = sent.as_slice() else { panic!("{sent:?}") };
    assert_eq!((request.method.as_str(), request.uri.to_string()), ("POST", "vc-plugin://kv/kv".to_owned()));
    assert_eq!(sent_json(request), json!({"op": "get", "key": "u-7"}));
    assert_eq!(sent_header(request, CONTENT_TYPE), "application/json");
}
