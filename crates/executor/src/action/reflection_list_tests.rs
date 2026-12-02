use std::sync::Arc;

use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue};
use prost::Message;
use prost_reflect::DescriptorPool;
use prost_reflect::prost_types::FileDescriptorSet;
use vc_model::{Failure, HttpResponse};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use super::{ListServiceResponse, ServiceResponse, reflected_descriptors};
use crate::action::grpc_wire::{framed, unframed};
use crate::action::reflection::{ErrorResponse, FileDescriptorResponse, ReflectionRequest, ReflectionResponse};
use crate::grpc_fixture::descriptors;

const V1: &str = "/grpc.reflection.v1.ServerReflection/ServerReflectionInfo";
const V1ALPHA: &str = "/grpc.reflection.v1alpha.ServerReflection/ServerReflectionInfo";
const ORDERS: &str = "orders.v1.OrderService";

fn trailers(status: &'static str) -> HeaderMap {
    let mut trailers = HeaderMap::new();
    drop(trailers.insert(HeaderName::from_static("grpc-status"), HeaderValue::from_static(status)));
    trailers
}

fn answer(replies: &[ReflectionResponse]) -> HttpResponse {
    let frames = replies.iter().flat_map(|reply| framed(&reply.encode_to_vec()).unwrap());
    HttpResponse { body: Bytes::from(frames.collect::<Vec<_>>()), trailers: trailers("0"), ..vc_testkit::status(200) }
}

fn listing(names: &[&str]) -> HttpResponse {
    let service = names.iter().map(|name| ServiceResponse { name: (*name).to_owned() }).collect();
    let list = ListServiceResponse { service };
    answer(&[ReflectionResponse { list_services_response: Some(list), ..ReflectionResponse::default() }])
}

fn described() -> HttpResponse {
    let files = FileDescriptorSet::decode(descriptors().as_slice()).unwrap().file;
    let file_descriptor_proto = files.iter().map(Message::encode_to_vec).collect();
    let sent = FileDescriptorResponse { file_descriptor_proto };
    answer(&[ReflectionResponse { file_descriptor_response: Some(sent), ..ReflectionResponse::default() }])
}

fn status(status: &'static str) -> HttpResponse {
    HttpResponse { trailers: trailers(status), ..vc_testkit::status(200) }
}

async fn import(url: &str, answers: Vec<HttpResponse>) -> (Result<Vec<u8>, Failure>, Vec<Recorded>) {
    let fake = FakeTransport::scripted(answers.into_iter().map(Ok).collect());
    let (transport, recordings) = RecordingTransport::new(Arc::new(fake));
    (reflected_descriptors(Arc::new(transport), url).await, recordings.take())
}

fn asked(recorded: &Recorded) -> Vec<ReflectionRequest> {
    let frames = unframed(&recorded.request.body).unwrap();
    frames.into_iter().map(|frame| ReflectionRequest::decode(frame).unwrap()).collect()
}

fn paths(sent: &[Recorded]) -> Vec<&str> {
    sent.iter().map(|recorded| recorded.request.uri.path()).collect()
}

fn coded(result: Result<Vec<u8>, Failure>) -> (String, String) {
    let failure = result.unwrap_err();
    (failure.code.unwrap_or_default(), failure.message)
}

#[tokio::test]
async fn it_lists_the_services_then_describes_each_but_the_reflection_ones() {
    let answers = vec![listing(&[ORDERS, "grpc.reflection.v1.ServerReflection"]), described()];
    let (result, sent) = import("grpc://localhost:7000", answers).await;
    let pool = DescriptorPool::decode(result.unwrap().as_slice()).unwrap();
    assert!(pool.get_service_by_name(ORDERS).is_some());
    assert_eq!(paths(&sent), [V1, V1]);
    assert_eq!(asked(&sent[0]), [ReflectionRequest { list_services: Some(String::new()), ..Default::default() }]);
    let symbol = ReflectionRequest { file_containing_symbol: Some(ORDERS.to_owned()), ..Default::default() };
    assert_eq!(asked(&sent[1]), [symbol]);
    let header = |name: &str| sent[0].request.headers.get(name).and_then(|value| value.to_str().ok());
    assert_eq!((header("content-type"), header("te")), (Some("application/grpc"), Some("trailers")));
    assert_eq!(sent[0].request.method, http::Method::POST);
}

#[tokio::test]
async fn an_unimplemented_v1_falls_back_to_v1alpha() {
    let (result, sent) = import("grpc://localhost:7000", vec![status("12"), listing(&[ORDERS]), described()]).await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(paths(&sent), [V1, V1ALPHA, V1ALPHA]);
}

#[tokio::test]
async fn no_reflection_is_v5136_naming_the_server_but_never_its_password() {
    let (result, sent) = import("grpc://admin:hunter2@orders.test:7000", vec![status("12"), status("12")]).await;
    let (code, message) = coded(result);
    assert_eq!(code, "V5136");
    assert!(message.contains("orders.test:7000") && message.contains("import its `.proto` instead"), "{message}");
    assert!(!message.contains("hunter2") && !message.contains("admin"), "{message}");
    assert_eq!(sent.len(), 2);
}

#[tokio::test]
async fn an_error_answer_to_the_listing_is_v5135() {
    let error = ErrorResponse { error_code: 13, error_message: "no".to_owned() };
    let answers = vec![answer(&[ReflectionResponse { error_response: Some(error), ..ReflectionResponse::default() }])];
    let (code, message) = coded(import("grpc://localhost:7000", answers).await.0);
    assert_eq!((code.as_str(), message.as_str()), ("V5135", "the server's reflection could not list its services: no"));
}

#[tokio::test]
async fn a_listed_service_the_server_will_not_describe_is_v5135() {
    let (code, message) = coded(import("grpc://localhost:7000", vec![listing(&[ORDERS]), status("12")]).await.0);
    assert_eq!(code, "V5135");
    assert!(message.contains(ORDERS), "{message}");
}

#[tokio::test]
async fn a_server_with_no_service_gives_empty_descriptors() {
    let (result, sent) = import("grpc://localhost:7000", vec![listing(&["grpc.reflection.v1.ServerReflection"])]).await;
    let pool = DescriptorPool::decode(result.unwrap().as_slice()).unwrap();
    assert_eq!(pool.services().count(), 0);
    assert_eq!(sent.len(), 1);
}

#[tokio::test]
async fn a_path_prefix_is_kept_and_an_http_scheme_becomes_grpc() {
    let (_, sent) = import("http://localhost:7000/gateway/", vec![listing(&[]), described()]).await;
    assert_eq!(sent[0].request.uri.to_string(), format!("grpc://localhost:7000/gateway{V1}"));
}

#[tokio::test]
async fn a_url_that_does_not_parse_is_refused_before_any_ask() {
    let (result, sent) = import("grpc://bad host", Vec::new()).await;
    assert!(result.unwrap_err().message.starts_with("the server URL does not parse"));
    assert_eq!(sent.len(), 0);
}
