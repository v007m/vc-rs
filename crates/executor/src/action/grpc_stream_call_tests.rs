use std::sync::Arc;

use bytes::Bytes;
use http::header::CONTENT_TYPE;
use http::{HeaderMap, HeaderValue};
use prost::Message;
use prost_reflect::{DescriptorPool, DynamicMessage};
use serde_json::{Value, json};
use vc_interfaces::{StreamFrame, StreamMode};
use vc_model::{
    ActionId, BodySpec, ExchangeItem, ExchangeKind, HttpResponse, Matcher, MatcherArg, MatcherCall, OwnerKey,
    TemplateValue,
};
use vc_testkit::{FakeStreamTransport, FakeTransport, StreamAnswer};

use super::super::grpc_wire::framed;
use crate::fixture::{self, Fixture};
use crate::grpc_fixture::{descriptors, grpc_call};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// `value` as a framed message of the fixture's type `name`.
fn frame(name: &str, value: &Value) -> Vec<u8> {
    let pool = DescriptorPool::decode(descriptors().as_slice()).unwrap();
    let message = pool.get_message_by_name(&format!("orders.v1.{name}")).unwrap();
    framed(&DynamicMessage::deserialize(message, value).unwrap().encode_to_vec()).unwrap()
}

/// Each of `frames`, read without error.
fn read(frames: Vec<StreamFrame>) -> Vec<Result<StreamFrame, vc_interfaces::TransportError>> {
    frames.into_iter().map(Ok).collect()
}

fn chunk(bytes: &[u8]) -> StreamFrame {
    StreamFrame::Chunk(Bytes::copy_from_slice(bytes))
}

fn trailers(pairs: &[(&'static str, &'static str)]) -> StreamFrame {
    let map: HeaderMap = pairs
        .iter()
        .map(|&(name, value)| (http::HeaderName::from_static(name), HeaderValue::from_static(value)))
        .collect();
    StreamFrame::Trailers(map)
}

/// A 200 head of `content_type`.
fn head(content_type: &'static str) -> HttpResponse {
    let mut head = vc_testkit::status(200);
    drop(head.headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type)));
    head
}

/// A message check that its `data` has each field equal to its text.
fn data(fields: &[(&str, &str)]) -> ExchangeItem {
    let all = |fields: Vec<(String, Matcher)>| {
        Matcher::All(vec![MatcherCall {
            name: "fields".to_owned(),
            arg: MatcherArg::Fields(fields),
            span: fixture::span(),
        }])
    };
    let equals = |text: &str| Matcher::Equals(TemplateValue::String(fixture::literal(text)));
    let inner = all(fields.iter().map(|(name, text)| ((*name).to_owned(), equals(text))).collect());
    ExchangeItem { kind: ExchangeKind::Receive(all(vec![("data".to_owned(), inner)])), span: fixture::span() }
}

fn map(fixture: &Fixture, pairs: &[(&str, &str)]) -> TemplateValue {
    TemplateValue::Map(pairs.iter().map(|(key, text)| ((*key).to_owned(), fixture.value(text))).collect())
}

fn send(fixture: &Fixture, pairs: &[(&str, &str)]) -> ExchangeItem {
    ExchangeItem { kind: ExchangeKind::Send(map(fixture, pairs)), span: fixture::span() }
}

/// A call of `rpc` with `body` and the exchange `items(fixture)`.
fn rpc_call(rpc: &str, body: &[(&str, &str)], items: impl Fn(&Fixture) -> Vec<ExchangeItem>) -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let call = grpc_call(&mut fixture, rpc);
    let (body, items) =
        (if body.is_empty() { BodySpec::None } else { BodySpec::Json(map(&fixture, body)) }, items(&fixture));
    let api = fixture.api_mut(call);
    (api.body, api.exchange) = (body, items);
    (fixture, call)
}

async fn run((fixture, action): (Fixture, ActionId), streams: FakeStreamTransport) -> ActionReport {
    let fake = FakeTransport::scripted(vec![Ok(vc_testkit::status(200))]);
    let parts = PipelineParts::new(Arc::new(fake), HostLimits::spawn(8)).with_streams(Arc::new(streams));
    let cx = fixture.cx(ActionExecutors::standard(parts));
    let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    cx.executors.execute(request).await
}

fn response(report: &ActionReport) -> Value {
    report.response.as_deref().cloned().unwrap_or_default()
}

fn order(id: &str, state: &str) -> Value {
    json!({"id": id, "state": state, "totalCents": "1999"})
}

/// A server stream sends its one request, reads every message to the trailers however the
/// frames were split, and its status and trailers come from those trailers.
#[tokio::test]
async fn a_server_stream_reads_every_message_to_its_trailers() {
    let call = rpc_call("WatchOrder", &[("orderId", "o-1")], |_| vec![data(&[("state", "PACKED")])]);
    let streams = FakeStreamTransport::new(|request, mode, _| {
        assert_eq!(mode, StreamMode::Grpc { sends: false });
        assert_eq!(request.body, Bytes::from(frame("GetOrderRequest", &json!({"orderId": "o-1"}))));
        let all = [order("o-1", "PLACED"), order("o-1", "PACKED"), order("o-1", "SHIPPED")];
        let bytes: Vec<u8> = all.iter().flat_map(|value| frame("Order", value)).collect();
        let (first, rest) = bytes.split_at(7);
        let frames = read(vec![chunk(first), chunk(rest), trailers(&[("grpc-status", "0"), ("x-trace", "t-1")])]);
        Ok(StreamAnswer::stream(head("application/grpc"), frames))
    });
    let report = run(call, streams).await;
    assert_eq!(report.outcome.failure(), None, "{:?}", report.checks);
    let response = response(&report);
    let read = ["PLACED", "PACKED", "SHIPPED"].map(|state| json!({"data": order("o-1", state)}));
    assert_eq!(response["messages"], json!(read), "drained past the matched message");
    assert_eq!(response["exchange"], json!([read[1]]));
    assert_eq!((&response["status"], &response["body"]), (&json!("OK"), &Value::Null));
    assert_eq!(response["trailers"]["x-trace"], json!("t-1"));
}

/// A client stream's sends go out as its request body, one frame each, and its one reply is
/// read after the client's half-close.
#[tokio::test]
async fn a_client_stream_sends_its_messages_as_the_body_and_reads_one_reply() {
    let items = |fixture: &Fixture| {
        let (a, b) = ([("id", "a"), ("totalCents", "100")], [("id", "b"), ("totalCents", "250")]);
        vec![send(fixture, &a), send(fixture, &b), data(&[("totalCents", "350")])]
    };
    let call = rpc_call("PlaceOrders", &[], items);
    let streams = FakeStreamTransport::new(|request, mode, _| {
        assert_eq!(mode, StreamMode::Grpc { sends: false });
        let sent = [json!({"id": "a", "totalCents": "100"}), json!({"id": "b", "totalCents": "250"})];
        let body: Vec<u8> = sent.iter().flat_map(|value| frame("Order", value)).collect();
        assert_eq!(request.body, Bytes::from(body), "no empty first message: only the sends");
        let summary = frame("OrderSummary", &json!({"count": 2, "totalCents": "350"}));
        Ok(StreamAnswer::stream(
            head("application/grpc"),
            read(vec![chunk(&summary), trailers(&[("grpc-status", "0")])]),
        ))
    });
    let report = run(call, streams).await;
    assert_eq!(report.outcome.failure(), None, "{:?}", report.checks);
    let reply = json!({"data": {"count": 2, "totalCents": "350"}});
    let sent = [json!({"id": "a", "totalCents": "100"}), json!({"id": "b", "totalCents": "250"})];
    assert_eq!(response(&report)["exchange"], json!([sent[0], sent[1], reply]));
}

/// A bidirectional stream folds its leading sends into the body, sends the rest as they are
/// reached, and matches each reply in order.
#[tokio::test]
async fn a_bidirectional_stream_folds_its_leading_sends_and_sends_the_rest_live() {
    let items = |fixture: &Fixture| {
        vec![
            send(fixture, &[("orderId", "o-1")]),
            data(&[("id", "o-1")]),
            send(fixture, &[("orderId", "o-2")]),
            data(&[("id", "o-2")]),
        ]
    };
    let call = rpc_call("TrackOrders", &[], items);
    let streams = FakeStreamTransport::new(|request, mode, _| {
        assert_eq!(mode, StreamMode::Grpc { sends: true });
        assert_eq!(request.body, Bytes::from(frame("GetOrderRequest", &json!({"orderId": "o-1"}))));
        let replies = [order("o-1", "SHIPPED"), order("o-2", "PLACED")];
        let mut frames: Vec<_> = replies.iter().map(|value| chunk(&frame("Order", value))).collect();
        frames.push(trailers(&[("grpc-status", "0")]));
        let frames = read(frames);
        Ok(StreamAnswer::stream(head("application/grpc"), frames))
    });
    let report = run(call, streams).await;
    assert_eq!(report.outcome.failure(), None, "{:?}", report.checks);
    let exchange = &response(&report)["exchange"];
    assert_eq!(exchange[3], json!({"data": order("o-2", "PLACED")}));
    assert_eq!(exchange[2], json!({"orderId": "o-2"}));
}

/// A trailers-only answer opens a stream with no message, and its code fails the status check.
#[tokio::test]
async fn a_trailers_only_error_fails_the_status_check_with_its_name() {
    let call = rpc_call("WatchOrder", &[("orderId", "o-9")], |_| Vec::new());
    let mut refused = head("application/grpc");
    drop(refused.headers.insert("grpc-status", HeaderValue::from_static("5")));
    drop(refused.headers.insert("grpc-message", HeaderValue::from_static("order%20o-9%20not%20found")));
    let report = run(call, FakeStreamTransport::scripted(vec![Ok(StreamAnswer::stream(refused, Vec::new()))])).await;
    let code = report.outcome.failure().and_then(|failure| failure.code.clone());
    assert_eq!(code.as_deref(), Some("V5101"));
    let response = response(&report);
    assert_eq!((&response["status"], &response["statusMessage"]), (&json!("NOT_FOUND"), &json!("order o-9 not found")));
    assert_eq!(response["messages"], json!([]));
}

/// A 200 that is not `application/grpc` opens no stream: V5131 at the first `receive`.
#[tokio::test]
async fn an_answer_that_is_not_grpc_is_v5131() {
    let call = rpc_call("WatchOrder", &[("orderId", "o-1")], |_| vec![data(&[("id", "o-1")])]);
    let answer = StreamAnswer::stream(head("text/html"), read(vec![chunk(b"<html>")]));
    let report = run(call, FakeStreamTransport::scripted(vec![Ok(answer)])).await;
    let failed = report.checks.iter().find(|check| check.code.as_deref() == Some("V5131"));
    let error = "the stream did not open: the response is `text/html`, not `application/grpc`";
    assert_eq!(failed.and_then(|check| check.error.as_deref()), Some(error));
}

/// A frame that does not decode is an `error` message, and nothing after it is read.
#[tokio::test]
async fn a_frame_that_does_not_decode_is_an_error_message() {
    let call = rpc_call("WatchOrder", &[("orderId", "o-1")], |_| Vec::new());
    let mut bytes = vec![0, 0, 0, 0, 2, 0xFF, 0xFF];
    bytes.extend(frame("Order", &order("o-1", "PLACED")));
    let frames = read(vec![chunk(&bytes), trailers(&[("grpc-status", "0")])]);
    let report =
        run(call, FakeStreamTransport::scripted(vec![Ok(StreamAnswer::stream(head("application/grpc"), frames))]))
            .await;
    let messages = &response(&report)["messages"];
    assert_eq!(messages.as_array().map(Vec::len), Some(1), "{messages}");
    assert!(messages[0]["error"].as_str().is_some_and(|why| why.contains("orders.v1.Order")), "{messages}");
}
