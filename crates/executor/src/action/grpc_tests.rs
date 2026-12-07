use std::sync::Arc;
use std::time::Duration as StdDuration;

use bytes::Bytes;
use http::{HeaderMap, HeaderValue};
use prost::Message;
use prost_reflect::{DescriptorPool, DynamicMessage};
use serde_json::{Value, json};
use vc_diagnostics::Code;
use vc_model::{ActionId, BodySpec, Duration, HttpResponse, OwnerKey, TemplateValue};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use super::grpc_wire::framed;
use super::{GrpcRuntime, ProtocolRuntime, decoded};
use crate::fixture::Fixture;
use crate::grpc_fixture::{descriptors, grpc_call};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// A `GetOrder` call sending `{orderId: <order>}` with a 2s timeout.
fn get_order(order: &str) -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let call = grpc_call(&mut fixture, "GetOrder");
    let body = TemplateValue::Map([("orderId".to_owned(), fixture.value(order))].into());
    let api = fixture.api_mut(call);
    (api.body, api.timeout) = (BodySpec::Json(body), Some(Duration::new(StdDuration::from_secs(2))));
    (fixture, call)
}

/// A gRPC answer: `messages` as `orders.v1.Order` frames, then `trailers`.
fn answer(messages: &[Value], trailers: &[(&'static str, &'static str)]) -> HttpResponse {
    let pool = DescriptorPool::decode(descriptors().as_slice()).unwrap();
    let order = pool.get_message_by_name("orders.v1.Order").unwrap();
    let frames = messages.iter().flat_map(|message| {
        framed(&DynamicMessage::deserialize(order.clone(), message).unwrap().encode_to_vec()).unwrap()
    });
    let trailers: HeaderMap = trailers
        .iter()
        .map(|&(name, value)| (http::HeaderName::from_static(name), HeaderValue::from_static(value)))
        .collect();
    HttpResponse { body: Bytes::from(frames.collect::<Vec<_>>()), trailers, ..vc_testkit::status(200) }
}

async fn send((fixture, call): (Fixture, ActionId), answers: Vec<HttpResponse>) -> (ActionReport, Vec<Recorded>) {
    let (transport, recordings) =
        RecordingTransport::new(Arc::new(FakeTransport::scripted(answers.into_iter().map(Ok).collect())));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    let report = cx.executors.execute(request).await;
    (report, recordings.take())
}

fn failure(report: &ActionReport) -> Option<(Option<String>, String)> {
    report.outcome.failure().map(|failure| (failure.code.clone(), failure.message.clone()))
}

#[tokio::test]
async fn a_grpc_call_posts_its_body_as_a_framed_message_over_the_grpc_scheme() {
    let order = json!({ "id": "o-1", "state": "SHIPPED", "totalCents": "1999" });
    let (report, sent) =
        send(get_order("o-1"), vec![answer(&[order], &[("grpc-status", "0"), ("x-request-id", "r-1")])]).await;
    assert_eq!(failure(&report), None);
    let request = &sent[0].request;
    assert_eq!((request.method.as_str(), request.uri.scheme_str()), ("POST", Some("grpc")));
    assert_eq!(request.body, Bytes::from_static(&[0, 0, 0, 0, 5, 0x0a, 3, b'o', b'-', b'1']));
    let header = |name: &str| request.headers.get(name).and_then(|value| value.to_str().ok());
    assert_eq!(
        (header("content-type"), header("te"), header("grpc-timeout")),
        (Some("application/grpc"), Some("trailers"), Some("2000m"))
    );
    let response = report.response.unwrap();
    assert_eq!((&response["status"], &response["statusMessage"]), (&json!("OK"), &json!("")));
    assert_eq!(response["body"], json!({ "id": "o-1", "state": "SHIPPED", "totalCents": "1999" }));
    assert_eq!(response["trailers"]["x-request-id"], json!("r-1"));
}

#[tokio::test]
async fn the_reply_shows_every_field_and_an_empty_body_sends_the_default_message() {
    let (mut fixture, call) = get_order("o-1");
    fixture.api_mut(call).body = BodySpec::None;
    let (report, sent) = send((fixture, call), vec![answer(&[json!({})], &[("grpc-status", "0")])]).await;
    assert_eq!(sent[0].request.body, Bytes::from_static(&[0, 0, 0, 0, 0]));
    let body = report.response.map(|response| response["body"].clone());
    assert_eq!(body, Some(json!({ "id": "", "state": "STATE_UNSPECIFIED", "totalCents": "0" })));
}

#[tokio::test]
async fn a_non_ok_code_fails_the_default_status_check_with_its_name_and_message() {
    let trailers = [("grpc-status", "5"), ("grpc-message", "order%20o-9%20not%20found")];
    let (report, _) = send(get_order("o-9"), vec![answer(&[], &trailers)]).await;
    assert_eq!(failure(&report).and_then(|(code, _)| code), Some(Code::V5101.to_string()));
    assert_eq!(report.checks[0].actual, Some(json!("NOT_FOUND")));
    let response = report.response.unwrap();
    assert_eq!((&response["body"], &response["statusMessage"]), (&Value::Null, &json!("order o-9 not found")));
}

#[tokio::test]
async fn a_reply_that_is_not_the_output_message_is_v5124() {
    let mut garbled = vc_testkit::status(200);
    garbled.body = Bytes::from_static(&[0, 0, 0, 0, 2, 0xFF, 0xFF]);
    garbled.trailers.insert("grpc-status", HeaderValue::from_static("0"));
    let (report, _) = send(get_order("o-1"), vec![garbled]).await;
    let (code, message) = failure(&report).unwrap();
    assert_eq!(code, Some(Code::V5124.to_string()));
    assert!(message.contains("The response is not a gRPC response: a message is not a `orders.v1.Order`"), "{message}");
}

#[tokio::test]
async fn a_body_that_is_not_the_input_message_fails_before_sending() {
    let (mut fixture, call) = get_order("o-1");
    let body = TemplateValue::Map([("colour".to_owned(), fixture.value("red"))].into());
    fixture.api_mut(call).body = BodySpec::Json(body);
    let (report, sent) = send((fixture, call), Vec::new()).await;
    let (code, message) = failure(&report).unwrap();
    assert_eq!(code, Some(Code::V5111.to_string()));
    assert!(message.contains("the body is not a `orders.v1.GetOrderRequest` message"), "{message}");
    assert!(sent.is_empty(), "nothing is sent");
}

#[tokio::test]
async fn a_call_whose_rpc_has_no_descriptors_fails_before_sending() {
    let (mut fixture, call) = get_order("o-1");
    if let Some(grpc) = fixture.api_mut(call).grpc.as_mut() {
        grpc.proto = Some("other.proto".to_owned());
    }
    let (report, sent) = send((fixture, call), Vec::new()).await;
    let message = failure(&report).map(|(_, message)| message);
    assert_eq!(message.as_deref(), Some("no descriptors were compiled for other.proto"));
    assert!(sent.is_empty(), "nothing is sent");
}

/// An rpc `Say` from `google.protobuf.Empty` to `output`, bound as the gRPC runtime.
fn runtime_returning(output: &str) -> GrpcRuntime {
    use prost_reflect::prost_types::{FileDescriptorProto, MethodDescriptorProto, ServiceDescriptorProto};
    let method = MethodDescriptorProto {
        name: Some("Say".to_owned()),
        input_type: Some(".google.protobuf.Empty".to_owned()),
        output_type: Some(format!(".google.protobuf.{output}")),
        ..MethodDescriptorProto::default()
    };
    let file = FileDescriptorProto {
        name: Some("say.proto".to_owned()),
        package: Some("say.v1".to_owned()),
        dependency: ["empty", "wrappers", "timestamp"].map(|name| format!("google/protobuf/{name}.proto")).to_vec(),
        service: vec![ServiceDescriptorProto { name: Some("Say".to_owned()), method: vec![method], options: None }],
        syntax: Some("proto3".to_owned()),
        ..FileDescriptorProto::default()
    };
    let mut pool = DescriptorPool::new();
    for name in &file.dependency {
        let known = DescriptorPool::global().get_file_by_name(name).unwrap();
        pool.add_file_descriptor_proto(known.file_descriptor_proto().clone()).unwrap();
    }
    pool.add_file_descriptor_proto(file).unwrap();
    let method = pool.get_service_by_name("say.v1.Say").unwrap().methods().next().unwrap();
    GrpcRuntime { method: Some(method), reflected: false }
}

#[test]
fn a_good_reply_whose_json_form_is_a_string_is_not_v5124() {
    for (output, message) in [("StringValue", json!("hello")), ("Timestamp", json!("2026-12-07T10:00:00Z"))] {
        let runtime = runtime_returning(output);
        let output = runtime.method.as_ref().unwrap().output();
        let wire = DynamicMessage::deserialize(output.clone(), &message).unwrap().encode_to_vec();
        let body = decoded(&output, &framed(&wire).unwrap());
        assert_eq!(body, message);
        assert!(runtime.errors(&json!({ "body": body })).is_ok(), "{message}");
    }
}
