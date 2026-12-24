use std::sync::Arc;

use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue, Uri};
use prost::Message;
use prost_reflect::prost_types::{FileDescriptorProto, FileDescriptorSet};
use prost_reflect::{DescriptorPool, DynamicMessage};
use serde_json::{Value, json};
use vc_model::{ActionId, BodySpec, GrpcCall, HttpResponse, OwnerKey, TemplateValue};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use super::{ErrorResponse, FileDescriptorResponse, ReflectionRequest, ReflectionResponse, at};
use crate::action::grpc_wire::{framed, unframed};
use crate::fixture::Fixture;
use crate::grpc_fixture::{descriptors, grpc_call};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

const V1: &str = "/grpc.reflection.v1.ServerReflection/ServerReflectionInfo";
const V1ALPHA: &str = "/grpc.reflection.v1alpha.ServerReflection/ServerReflectionInfo";

/// A `reflection: true` call of `rpc` sending `body`: no `.proto`, and no descriptors compiled.
fn reflected(rpc: &str, body: &Value) -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let call = grpc_call(&mut fixture, rpc);
    fixture.program.descriptors.clear();
    let fields = body.as_object().into_iter().flatten();
    let body = fields.map(|(name, value)| (name.clone(), fixture.value(value.as_str().unwrap_or_default())));
    let body = TemplateValue::Map(body.collect());
    let api = fixture.api_mut(call);
    api.body = BodySpec::Json(body);
    api.grpc.as_mut().unwrap().proto = None;
    (fixture, call)
}

/// The mock's `.proto` as one file descriptor.
fn file() -> FileDescriptorProto {
    FileDescriptorSet::decode(descriptors().as_slice()).unwrap().file.remove(0)
}

/// The mock's `.proto` split in two: its messages in `orders/v1/types.proto`, and its service in
/// `orders/v1/orders.proto`, which imports them.
fn split() -> (FileDescriptorProto, FileDescriptorProto) {
    let whole = file();
    let types =
        FileDescriptorProto { name: Some("orders/v1/types.proto".to_owned()), service: Vec::new(), ..whole.clone() };
    let dependency = vec!["orders/v1/types.proto".to_owned()];
    let service = FileDescriptorProto { message_type: Vec::new(), enum_type: Vec::new(), dependency, ..whole };
    (types, service)
}

fn trailers(status: &'static str) -> HeaderMap {
    let mut trailers = HeaderMap::new();
    drop(trailers.insert(HeaderName::from_static("grpc-status"), HeaderValue::from_static(status)));
    trailers
}

/// A reflection answer: one response per entry of `replies`, then OK trailers.
fn reflection(replies: &[ReflectionResponse]) -> HttpResponse {
    let frames = replies.iter().flat_map(|reply| framed(&reply.encode_to_vec()).unwrap());
    HttpResponse { body: Bytes::from(frames.collect::<Vec<_>>()), trailers: trailers("0"), ..vc_testkit::status(200) }
}

fn files(files: &[&FileDescriptorProto]) -> ReflectionResponse {
    let file_descriptor_proto = files.iter().map(|file| file.encode_to_vec()).collect();
    ReflectionResponse {
        file_descriptor_response: Some(FileDescriptorResponse { file_descriptor_proto }),
        ..ReflectionResponse::default()
    }
}

/// An answer with no message and `status` in its trailers.
fn status(status: &'static str) -> HttpResponse {
    HttpResponse { trailers: trailers(status), ..vc_testkit::status(200) }
}

/// The rpc's answer: one `orders.v1.Order` `{id}`.
fn order(id: &str) -> HttpResponse {
    let pool = DescriptorPool::decode(descriptors().as_slice()).unwrap();
    let order = pool.get_message_by_name("orders.v1.Order").unwrap();
    let message = DynamicMessage::deserialize(order, json!({ "id": id })).unwrap().encode_to_vec();
    HttpResponse { body: Bytes::from(framed(&message).unwrap()), trailers: trailers("0"), ..vc_testkit::status(200) }
}

/// Runs the call `times` times in one run, against `answers` in order.
async fn run(
    (fixture, call): (Fixture, ActionId),
    times: usize,
    answers: Vec<HttpResponse>,
) -> (Vec<ActionReport>, Vec<Recorded>) {
    let (transport, recordings) =
        RecordingTransport::new(Arc::new(FakeTransport::scripted(answers.into_iter().map(Ok).collect())));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let mut reports = Vec::new();
    for _ in 0..times {
        let request =
            ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
        reports.push(cx.executors.execute(request).await);
    }
    (reports, recordings.take())
}

fn failure(report: &ActionReport) -> Option<(String, String)> {
    report.outcome.failure().map(|failure| (failure.code.clone().unwrap_or_default(), failure.message.clone()))
}

/// The reflection requests a sent body asks.
fn asked(body: &Bytes) -> Vec<ReflectionRequest> {
    unframed(body).unwrap().into_iter().map(|frame| ReflectionRequest::decode(frame).unwrap()).collect()
}

fn paths(sent: &[Recorded]) -> Vec<&str> {
    sent.iter().map(|recorded| recorded.request.uri.path()).collect()
}

#[tokio::test]
async fn a_reflected_call_asks_v1_for_its_service_then_sends_the_rpc() {
    let answers = vec![reflection(&[files(&[&file()])]), order("o-1")];
    let (reports, sent) = run(reflected("GetOrder", &json!({ "orderId": "o-1" })), 1, answers).await;
    assert_eq!(failure(&reports[0]), None);
    assert_eq!(paths(&sent), [V1, "/orders.v1.OrderService/GetOrder"]);
    let ask = &sent[0].request;
    assert_eq!(ask.uri.scheme_str(), Some("grpc"));
    let header = |name: &str| ask.headers.get(name).and_then(|value| value.to_str().ok());
    assert_eq!((header("content-type"), header("te")), (Some("application/grpc"), Some("trailers")));
    let symbol = ReflectionRequest {
        file_containing_symbol: Some("orders.v1.OrderService".to_owned()),
        ..ReflectionRequest::default()
    };
    assert_eq!(asked(&ask.body), [symbol]);
    assert_eq!(sent[1].request.body, Bytes::from_static(&[0, 0, 0, 0, 5, 0x0a, 3, b'o', b'-', b'1']));
    assert_eq!(reports[0].response.as_ref().unwrap()["body"]["id"], json!("o-1"));
}

#[tokio::test]
async fn a_run_reflects_a_service_once() {
    let answers = vec![reflection(&[files(&[&file()])]), order("o-1"), order("o-2")];
    let (reports, sent) = run(reflected("GetOrder", &json!({ "orderId": "o-1" })), 2, answers).await;
    assert_eq!(reports.iter().map(failure).collect::<Vec<_>>(), [None, None]);
    assert_eq!(paths(&sent), [V1, "/orders.v1.OrderService/GetOrder", "/orders.v1.OrderService/GetOrder"]);
}

#[tokio::test]
async fn a_failed_reflection_is_asked_again_by_the_next_call() {
    let answers = vec![status("14"), reflection(&[files(&[&file()])]), order("o-1")];
    let (reports, sent) = run(reflected("GetOrder", &json!({ "orderId": "o-1" })), 2, answers).await;
    let (_, why) = failure(&reports[0]).unwrap();
    assert!(why.starts_with("the server's reflection answered UNAVAILABLE"), "{why}");
    assert_eq!(failure(&reports[1]), None);
    assert_eq!(paths(&sent), [V1, V1, "/orders.v1.OrderService/GetOrder"]);
}

#[tokio::test]
async fn a_server_without_v1_is_asked_v1alpha() {
    let answers = vec![status("12"), reflection(&[files(&[&file()])]), order("o-1")];
    let (reports, sent) = run(reflected("GetOrder", &json!({ "orderId": "o-1" })), 1, answers).await;
    assert_eq!(failure(&reports[0]), None);
    assert_eq!(paths(&sent), [V1, V1ALPHA, "/orders.v1.OrderService/GetOrder"]);
}

#[tokio::test]
async fn a_server_without_reflection_is_v5136() {
    let answers = vec![vc_testkit::status(404), status("12")];
    let (reports, sent) = run(reflected("GetOrder", &json!({ "orderId": "o-1" })), 1, answers).await;
    let (code, why) = failure(&reports[0]).unwrap();
    assert_eq!(code, "V5136");
    assert!(why.contains("the server api.test does not support gRPC reflection"), "{why}");
    assert_eq!(paths(&sent), [V1, V1ALPHA], "the rpc is not sent");
}

#[tokio::test]
async fn the_files_a_reflected_file_imports_are_asked_by_name() {
    let (types, service) = split();
    let answers = vec![reflection(&[files(&[&service])]), reflection(&[files(&[&types])]), order("o-1")];
    let (reports, sent) = run(reflected("GetOrder", &json!({ "orderId": "o-1" })), 1, answers).await;
    assert_eq!(failure(&reports[0]), None);
    let by_name = ReflectionRequest {
        file_by_filename: Some("orders/v1/types.proto".to_owned()),
        ..ReflectionRequest::default()
    };
    assert_eq!(asked(&sent[1].request.body), [by_name]);
    assert_eq!(reports[0].response.as_ref().unwrap()["body"]["id"], json!("o-1"));
}

#[tokio::test]
async fn a_server_that_sends_the_whole_closure_again_is_read_once_every_import_is_there() {
    let (types, service) = split();
    let again = reflection(&[files(&[&service, &types])]);
    let answers = vec![reflection(&[files(&[&service])]), again, order("o-1")];
    let (reports, sent) = run(reflected("GetOrder", &json!({ "orderId": "o-1" })), 1, answers).await;
    assert_eq!(failure(&reports[0]), None);
    assert_eq!(paths(&sent), [V1, V1, "/orders.v1.OrderService/GetOrder"]);
}

#[tokio::test]
async fn reflected_descriptors_that_do_not_fit_are_v5135() {
    let (_, service) = split();
    let error = ReflectionResponse {
        error_response: Some(ErrorResponse { error_code: 5, error_message: "symbol not found".to_owned() }),
        ..ReflectionResponse::default()
    };
    let cases = [
        (
            vec![reflection(&[error])],
            "the server's reflection could not describe `orders.v1.OrderService`: symbol not found",
        ),
        (
            vec![reflection(&[files(&[&service])]), reflection(&[])],
            "the server's reflection sent none of the files `orders.v1.OrderService` needs",
        ),
        (
            vec![reflection(&[files(&[&service])]), reflection(&[files(&[&service])])],
            "the server's reflection sent none of the files `orders.v1.OrderService` needs",
        ),
    ];
    for (answers, expected) in cases {
        let (reports, _) = run(reflected("GetOrder", &json!({ "orderId": "o-1" })), 1, answers).await;
        assert_eq!(failure(&reports[0]), Some(("V5135".to_owned(), expected.to_owned())));
    }
}

#[tokio::test]
async fn an_rpc_or_body_the_reflected_service_does_not_have_is_v5135() {
    let (reports, _) = run(reflected("ListOrders", &json!({})), 1, vec![reflection(&[files(&[&file()])])]).await;
    let (code, why) = failure(&reports[0]).unwrap();
    assert_eq!((code.as_str(), why.as_str()), ("V5135", "unknown rpc `ListOrders` in `orders.v1.OrderService`"));
    let answers = vec![reflection(&[files(&[&file()])])];
    let (reports, sent) = run(reflected("GetOrder", &json!({ "colour": "red" })), 1, answers).await;
    let (code, why) = failure(&reports[0]).unwrap();
    assert_eq!(code, "V5135");
    assert!(why.contains("not a `orders.v1.GetOrderRequest` message"), "{why}");
    assert_eq!(sent.len(), 1, "the rpc is not sent");
}

#[test]
fn the_reflection_service_is_at_the_rpc_s_base_path() {
    let call =
        GrpcCall { service: "orders.v1.OrderService".to_owned(), rpc: "GetOrder".to_owned(), proto: None, kind: None };
    let cases = [
        (
            "grpc://h:1/orders.v1.OrderService/GetOrder",
            "grpc://h:1/grpc.reflection.v1.ServerReflection/ServerReflectionInfo",
        ),
        (
            "grpcs://h/api/orders.v1.OrderService/GetOrder?x=1",
            "grpcs://h/api/grpc.reflection.v1.ServerReflection/ServerReflectionInfo",
        ),
    ];
    for (rpc, expected) in cases {
        assert_eq!(at(&Uri::from_static(rpc), &call, "v1").unwrap(), Uri::from_static(expected));
    }
}
