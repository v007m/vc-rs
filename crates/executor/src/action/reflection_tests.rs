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

/// The `.proto` the server `us.test` reflects: the same service, but its `GetOrderRequest` reads
/// `ref` (field 2) and its `Order` is `code` (field 1).
fn other_file() -> FileDescriptorProto {
    let mut file = file();
    for (message, (name, number)) in file.message_type.iter_mut().zip([("ref", 2), ("code", 1)]) {
        let field = &mut message.field[0];
        (field.name, field.json_name, field.number) = (Some(name.to_owned()), Some(name.to_owned()), Some(number));
    }
    file
}

/// The rpc's answer from `us.test`: one of its `Order`s `{code}`.
fn other_order(code: &str) -> HttpResponse {
    let mut pool = DescriptorPool::new();
    pool.add_file_descriptor_protos([other_file()]).unwrap();
    let order = pool.get_message_by_name("orders.v1.Order").unwrap();
    let message = DynamicMessage::deserialize(order, json!({ "code": code })).unwrap().encode_to_vec();
    HttpResponse { body: Bytes::from(framed(&message).unwrap()), trailers: trailers("0"), ..vc_testkit::status(200) }
}

/// Two servers of `orders.v1.OrderService`: `eu.test` with the mock's `.proto`, `us.test` with
/// [`other_file`]; each answers its reflection and the rpc by its own descriptors.
fn two_servers(request: &vc_model::RenderedRequest) -> HttpResponse {
    let us = request.uri.host() == Some("us.test");
    match (us, request.uri.path().starts_with("/grpc.reflection.")) {
        (false, true) => reflection(&[files(&[&file()])]),
        (true, true) => reflection(&[files(&[&other_file()])]),
        (false, false) => order("o-1"),
        (true, false) => other_order("r-1"),
    }
}

/// One reflected api whose `baseUrl` is `http://${var.region}.test`, called once per entry of
/// `calls`, each with its `region` and body, in one run.
async fn on_two_servers(calls: &[(&str, Value)]) -> (Vec<ActionReport>, Vec<Recorded>) {
    let (mut fixture, first) = reflected("GetOrder", &json!({}));
    fixture.group_mut().base_url = Some(fixture.template("http://${var.region}.test"));
    let api = fixture.action_mut(first).kind.clone();
    let mut actions = Vec::new();
    for (region, body) in calls {
        let action = fixture.action(api.clone());
        let fields = body.as_object().into_iter().flatten();
        let body = fields.map(|(name, value)| (name.clone(), fixture.value(value.as_str().unwrap_or_default())));
        fixture.action_mut(action).body = Some(BodySpec::Json(TemplateValue::Map(body.collect())));
        fixture.action_mut(action).vars.values = fixture.vars(&[("region", region)]);
        actions.push(action);
    }
    let fake = FakeTransport::new(|request, _| Ok(two_servers(request)));
    let (transport, recordings) = RecordingTransport::new(Arc::new(fake));
    let cx = fixture.cx(ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8))));
    let mut reports = Vec::new();
    for action in actions {
        let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
        reports.push(cx.executors.execute(request).await);
    }
    (reports, recordings.take())
}

#[tokio::test]
async fn two_servers_of_one_service_each_encode_and_check_calls_by_their_own_reflection() {
    let calls = [
        ("eu", json!({ "orderId": "o-1" })),
        ("us", json!({ "ref": "r-1" })),
        ("eu", json!({ "orderId": "o-1" })),
        ("us", json!({ "orderId": "o-1" })),
    ];
    let (reports, sent) = on_two_servers(&calls).await;
    let failures: Vec<_> = reports.iter().take(3).map(failure).collect();
    assert_eq!(failures, [None, None, None]);
    let (code, why) = failure(&reports[3]).unwrap();
    assert_eq!(code, "V5135");
    assert!(why.contains("not a `orders.v1.GetOrderRequest` message"), "{why}");
    let rpc = "/orders.v1.OrderService/GetOrder";
    let to = |recorded: &Recorded| {
        (recorded.request.uri.host().unwrap_or_default().to_owned(), recorded.request.uri.path().to_owned())
    };
    let expected = [("eu.test", V1), ("eu.test", rpc), ("us.test", V1), ("us.test", rpc), ("eu.test", rpc)];
    assert_eq!(
        sent.iter().map(to).collect::<Vec<_>>(),
        expected.map(|(host, path)| (host.to_owned(), path.to_owned()))
    );
    assert_eq!(sent[1].request.body, Bytes::from_static(&[0, 0, 0, 0, 5, 0x0a, 3, b'o', b'-', b'1']));
    assert_eq!(sent[3].request.body, Bytes::from_static(&[0, 0, 0, 0, 5, 0x12, 3, b'r', b'-', b'1']));
    let body = |report: &ActionReport| report.response.as_ref().unwrap()["body"].clone();
    assert_eq!(body(&reports[0]), json!({ "id": "o-1", "state": "STATE_UNSPECIFIED", "totalCents": "0" }));
    assert_eq!(body(&reports[1]), json!({ "code": "r-1", "state": "STATE_UNSPECIFIED", "totalCents": "0" }));
}

#[tokio::test]
async fn only_a_reflected_api_s_call_renders_the_url_that_names_its_server() {
    let (mut fixture, reflecting) = reflected("GetOrder", &json!({}));
    let compiled = grpc_call(&mut fixture, "WatchOrder");
    let plain = fixture.call("/users/1");
    let transport = Arc::new(FakeTransport::scripted(Vec::new()));
    let cx = fixture.cx(ActionExecutors::standard(PipelineParts::new(transport, HostLimits::spawn(8))));
    let expected =
        [(reflecting, Some("http://api.test/orders.v1.OrderService/GetOrder")), (compiled, None), (plain, None)];
    for (action, url) in expected {
        let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
        let render = crate::Render::new(&request).unwrap();
        let written = cx.action(action).unwrap();
        let api = super::called(&cx.program, written).unwrap();
        let rendered = super::url(&render, (api, written), None).unwrap();
        assert_eq!(rendered.map(|uri| uri.to_string()), url.map(str::to_owned));
        let pinned = Uri::from_static("http://pinned.test/orders.v1.OrderService/GetOrder");
        let kept = super::url(&render, (api, written), Some(&pinned)).unwrap();
        assert_eq!(kept.map(|uri| uri.to_string()), url.map(|_| pinned.to_string()), "a pinned URL is kept");
    }
}

#[path = "reflection_pin_tests.rs"]
mod pin;

#[path = "reflection_held_tests.rs"]
mod held;
