use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use http::Uri;
use serde_json::{Value, json};
use vc_interfaces::{
    PluginError, PluginHost, PluginKind, PluginManifest, Secret, Secrets, SendContext, Transport, TransportError,
};
use vc_model::{PLUGIN_SCHEME, RenderedRequest};
use vc_testkit::{FakePlugin, FakeTransport, suite_plugin_manifest};

use super::{PluginTransport, SEND_METHOD};

fn manifest() -> PluginManifest {
    let mut manifest = PluginManifest { id: "kv".to_owned(), kind: PluginKind::Executor, ..suite_plugin_manifest() };
    manifest.permissions.secrets = vec!["KV_TOKEN".to_owned()];
    manifest
}

fn secrets() -> Secrets {
    let mut secrets = Secrets::new();
    secrets.insert("KV_TOKEN", Secret::new("kv-granted-token"));
    secrets.insert("DB_PASSWORD", Secret::new("hunter2-db-password"));
    secrets
}

fn call(request: &Value) -> RenderedRequest {
    let uri: Uri = format!("{PLUGIN_SCHEME}://kv/kv").parse().unwrap_or_default();
    let mut sent = RenderedRequest::new(http::Method::POST, uri);
    let envelope = json!({"api": "sessions#getSession", "type": "kv", "request": request, "timeoutMs": 2000});
    sent.body = envelope.to_string().into();
    sent
}

fn ctx() -> SendContext {
    SendContext { body_limit: SendContext::DEFAULT_BODY_LIMIT, ..SendContext::default() }
}

fn answering(answer: Value) -> PluginTransport {
    let plugin = FakePlugin::new(manifest(), &secrets()).on(SEND_METHOD, move |_, _| Ok(answer.clone()));
    PluginTransport::new(Arc::new(FakeTransport::echo()), secrets()).with(Arc::new(plugin))
}

async fn sent(transport: &PluginTransport, request: &Value) -> Result<vc_model::Exchange, TransportError> {
    transport.send(call(request), &ctx()).await
}

#[tokio::test]
async fn the_answer_is_the_response_with_its_status_headers_and_json_body() {
    let answer = json!({"status": 201, "headers": {"X-Kv-Hit": "yes"}, "body": {"value": "v-1"}});
    let exchange = sent(&answering(answer), &json!({"op": "get"})).await.unwrap();
    assert_eq!(exchange.response.status.as_u16(), 201);
    assert_eq!(exchange.response.headers.get("x-kv-hit").map(http::HeaderValue::as_bytes), Some(&b"yes"[..]));
    let body: Value = serde_json::from_slice(&exchange.response.body).unwrap();
    assert_eq!(body, json!({"value": "v-1"}));
    assert_eq!(exchange.response.wire_size, 15);
}

#[tokio::test]
async fn a_text_body_is_sent_as_text_and_status_defaults_to_200() {
    let exchange = sent(&answering(json!({"body": "plain words"})), &json!({})).await.unwrap();
    assert_eq!(exchange.response.status.as_u16(), 200);
    assert!(exchange.response.headers.is_empty());
    assert_eq!(&exchange.response.body[..], b"plain words");
}

#[tokio::test]
async fn the_plugin_is_sent_the_envelope_as_the_executor_wrote_it() {
    let plugin = FakePlugin::new(manifest(), &secrets()).on(SEND_METHOD, |params, _| Ok(json!({"body": params})));
    let transport = PluginTransport::new(Arc::new(FakeTransport::echo()), secrets()).with(Arc::new(plugin));
    let exchange = sent(&transport, &json!({"op": "get", "token": "kv-granted-token"})).await.unwrap();
    let body: Value = serde_json::from_slice(&exchange.response.body).unwrap();
    assert_eq!(body["request"], json!({"op": "get", "token": "kv-granted-token"}));
    assert_eq!(body["api"], "sessions#getSession");
}

#[tokio::test]
async fn a_plugin_s_error_fails_the_call_with_v5118() {
    let plugin = FakePlugin::new(manifest(), &secrets()).on(SEND_METHOD, |_, _| {
        Err(PluginError::Remote { plugin: "kv".into(), method: SEND_METHOD.into(), code: 7, message: "no".into() })
    });
    let transport = PluginTransport::new(Arc::new(FakeTransport::echo()), secrets()).with(Arc::new(plugin));
    let error = sent(&transport, &json!({})).await.unwrap_err();
    assert_eq!(error.code().to_string(), "V5118", "{error}");
}

#[tokio::test]
async fn an_answer_that_is_not_a_response_is_v5141() {
    for answer in [json!({"status": "found"}), json!([1]), json!({"headers": {"a": 1}}), json!({"status": 42})] {
        let error = sent(&answering(answer.clone()), &json!({})).await.unwrap_err();
        assert_eq!(error.code().to_string(), "V5141", "{answer}: {error}");
        assert!(error.to_string().contains("plugin `kv`"), "{error}");
    }
}

#[tokio::test]
async fn a_body_over_the_limit_is_too_large() {
    let ctx = SendContext { body_limit: vc_model::Size::from_bytes(4), ..ctx() };
    let error = answering(json!({"body": "too long"})).send(call(&json!({})), &ctx).await.unwrap_err();
    assert!(matches!(error, TransportError::BodyTooLarge { .. }), "{error:?}");
}

/// A host that never answers a call whose request asks it to stall, as a stuck plugin would, and
/// answers every other one.
#[derive(Debug)]
struct StallsWhenAsked(PluginManifest);

#[async_trait]
impl PluginHost for StallsWhenAsked {
    fn manifest(&self) -> &PluginManifest {
        &self.0
    }

    async fn call(&self, method: &str, params: Value, deadline: Duration) -> Result<Value, PluginError> {
        if params["request"]["stall"] == true {
            tokio::time::sleep(deadline).await;
            return Err(PluginError::Deadline {
                plugin: self.0.id.clone(),
                method: method.to_owned(),
                after: deadline,
            });
        }
        Ok(json!({"body": "ok"}))
    }
}

#[tokio::test(start_paused = true)]
async fn a_stalled_call_times_out_with_v5104_and_the_next_call_still_works() {
    let transport =
        PluginTransport::new(Arc::new(FakeTransport::echo()), secrets()).with(Arc::new(StallsWhenAsked(manifest())));
    let error = sent(&transport, &json!({"stall": true})).await.unwrap_err();
    assert_eq!(error.code().to_string(), "V5104", "{error}");
    assert!(matches!(error, TransportError::Timeout { after } if after == Duration::from_secs(2)), "{error:?}");
    let next = sent(&transport, &json!({})).await.unwrap();
    assert_eq!(&next.response.body[..], b"ok");
}

#[tokio::test]
async fn a_request_holding_a_secret_the_plugin_is_not_granted_is_refused_unsent() {
    let plugin = FakePlugin::new(manifest(), &secrets()).on(SEND_METHOD, |_, _| panic!("the call was sent"));
    let transport = PluginTransport::new(Arc::new(FakeTransport::echo()), secrets()).with(Arc::new(plugin));
    for request in [json!({"token": "Bearer hunter2-db-password"}), json!({"hunter2-db-password": 1})] {
        let error = sent(&transport, &request).await.unwrap_err();
        assert_eq!(error.code().to_string(), "V5142", "{error}");
        let said = error.to_string();
        assert!(said.contains("`DB_PASSWORD`") && !said.contains("hunter2"), "{said}");
    }
}

#[tokio::test]
async fn a_granted_secret_and_a_short_value_pass() {
    let mut run = secrets();
    run.insert("PIN", Secret::new("123"));
    let plugin = FakePlugin::new(manifest(), &run).on(SEND_METHOD, |_, _| Ok(json!({})));
    let transport = PluginTransport::new(Arc::new(FakeTransport::echo()), run).with(Arc::new(plugin));
    assert!(sent(&transport, &json!({"token": "kv-granted-token", "n": 123})).await.is_ok());
}

#[tokio::test]
async fn an_unusable_or_missing_plugin_fails_with_v5118_naming_why() {
    let transport = PluginTransport::new(Arc::new(FakeTransport::echo()), secrets())
        .unusable(("kv", "it is not approved on this machine"));
    let error = sent(&transport, &json!({})).await.unwrap_err();
    assert_eq!(error.code().to_string(), "V5118");
    assert!(error.to_string().contains("not approved on this machine"), "{error}");
    let none = PluginTransport::new(Arc::new(FakeTransport::echo()), secrets());
    let missing = sent(&none, &json!({})).await.unwrap_err();
    assert!(missing.to_string().contains("no executor plugin"), "{missing}");
}

#[tokio::test]
async fn any_other_request_goes_to_the_wrapped_transport() {
    let inner = FakeTransport::echo();
    let transport = PluginTransport::new(Arc::new(inner.clone()), secrets());
    let request = RenderedRequest::new(http::Method::GET, Uri::from_static("http://fake.test/users"));
    let exchange = transport.send(request, &ctx()).await.unwrap();
    assert_eq!(exchange.request.uri, "http://fake.test/users");
    assert_eq!(inner.calls(), 1);
}

#[tokio::test]
async fn it_meets_the_transport_contract() {
    let transport = PluginTransport::new(Arc::new(FakeTransport::echo()), secrets());
    vc_testkit::transport_suite(&transport, "http://fake.test").await;
}
