use bytes::Bytes;
use http::HeaderValue;
use http::header::CONTENT_TYPE;
use prost::Message;
use prost_reflect::{DescriptorPool, DynamicMessage};
use serde_json::{Value, json};
use vc_interfaces::{OutgoingFrame, StreamFrame, StreamMode};
use vc_model::{ConnectionInfo, Exchange, RenderedRequest, StreamMessage, Timing};

use super::super::GrpcRuntime;
use super::super::grpc_wire::framed;
use crate::action::stream::StreamRuntime;
use crate::grpc_fixture::descriptors;

/// The runtime bound to the fixture's `rpc`.
fn bound(rpc: &str) -> GrpcRuntime {
    let pool = DescriptorPool::decode(descriptors().as_slice()).unwrap();
    let method = pool
        .get_service_by_name("orders.v1.OrderService")
        .and_then(|service| service.methods().find(|method| method.name() == rpc));
    GrpcRuntime { method, reflected: false }
}

/// `value` as a framed `orders.v1.Order`.
fn order(value: &Value) -> Vec<u8> {
    let pool = DescriptorPool::decode(descriptors().as_slice()).unwrap();
    let order = pool.get_message_by_name("orders.v1.Order").unwrap();
    framed(&DynamicMessage::deserialize(order, value).unwrap().encode_to_vec()).unwrap()
}

#[test]
fn only_a_bidirectional_rpc_sends_after_the_stream_opened() {
    let sends = ["WatchOrder", "PlaceOrders", "TrackOrders"].map(|rpc| bound(rpc).mode());
    let expected = [false, false, true].map(|sends| StreamMode::Grpc { sends });
    assert_eq!(sends, expected);
    let folds = ["WatchOrder", "PlaceOrders", "TrackOrders"].map(|rpc| bound(rpc).folds());
    assert_eq!(folds, [false, true, true], "only a client stream's sends open its body");
    assert!(bound("WatchOrder").drains(), "every grpc stream is read to its trailers");
}

#[test]
fn a_send_is_encoded_as_one_framed_input_message() {
    let frame = bound("PlaceOrders").encode(&json!({ "id": "o-1", "totalCents": "5" }));
    let expected = order(&json!({ "id": "o-1", "totalCents": "5" }));
    assert_eq!(frame.ok(), Some(OutgoingFrame::Binary(Bytes::from(expected))));
}

#[test]
fn a_send_that_is_not_the_input_message_is_v5111() {
    let failure = bound("PlaceOrders").encode(&json!({ "colour": "red" })).err().unwrap();
    assert_eq!(failure.code.as_deref(), Some("V5111"));
    assert!(failure.message.contains("not a `orders.v1.Order` message"), "{}", failure.message);
}

#[test]
fn frames_split_anywhere_are_read_as_whole_messages_and_trailers_are_skipped() {
    let mut decoder = bound("WatchOrder").decoder();
    let both = [order(&json!({ "id": "o-1", "state": "PLACED" })), order(&json!({ "id": "o-1", "state": "SHIPPED" }))]
        .concat();
    let (head, tail) = both.split_at(7);
    assert_eq!(decoder.push(StreamFrame::Chunk(Bytes::copy_from_slice(head))), Vec::<StreamMessage>::new());
    let read = decoder.push(StreamFrame::Chunk(Bytes::copy_from_slice(tail)));
    let states: Vec<_> = read.iter().map(|message| message.fields["data"]["state"].clone()).collect();
    assert_eq!(states, [json!("PLACED"), json!("SHIPPED")]);
    assert_eq!(read[0].fields["data"]["totalCents"], json!("0"), "every field is shown");
    assert_eq!(decoder.push(StreamFrame::Trailers(http::HeaderMap::new())), Vec::<StreamMessage>::new());
}

#[test]
fn a_frame_that_does_not_decode_is_an_error_message_and_ends_the_reading() {
    let mut decoder = bound("WatchOrder").decoder();
    let garbled = [vec![0, 0, 0, 0, 2, 0xFF, 0xFF], order(&json!({ "id": "o-2" }))].concat();
    let read = decoder.push(StreamFrame::Chunk(Bytes::from(garbled)));
    assert_eq!(read.len(), 1);
    let error = read[0].fields["error"].as_str().unwrap_or_default();
    assert!(error.contains("orders.v1.Order"), "{error}");
    assert_eq!(decoder.push(StreamFrame::Chunk(Bytes::from(order(&json!({}))))), Vec::<StreamMessage>::new());
}

#[test]
fn a_compressed_frame_is_an_error_message() {
    let mut decoder = bound("WatchOrder").decoder();
    let read = decoder.push(StreamFrame::Chunk(Bytes::from_static(&[1, 0, 0, 0, 0])));
    assert!(read[0].fields["error"].as_str().is_some_and(|error| error.contains("compress")), "{read:?}");
}

#[test]
fn a_stream_opens_only_on_a_grpc_content_type() {
    let runtime = bound("WatchOrder");
    let head = |content: Option<&'static str>| {
        let mut response = vc_testkit::status(200);
        if let Some(content) = content {
            drop(response.headers.insert(CONTENT_TYPE, HeaderValue::from_static(content)));
        }
        let request = RenderedRequest::new(http::Method::POST, http::Uri::from_static("grpc://x/a.B/C"));
        let (timing, connection) = (Timing::default(), ConnectionInfo::default());
        Exchange { request, response, timing, connection, messages: Vec::new() }
    };
    assert_eq!(runtime.opened(&head(Some("application/grpc"))), Ok(()));
    assert_eq!(runtime.opened(&head(Some("Application/GRPC+proto"))), Ok(()));
    let refused = runtime.opened(&head(Some("text/html")));
    assert_eq!(refused, Err("the response is `text/html`, not `application/grpc`".to_owned()));
    let none = runtime.opened(&head(None));
    assert_eq!(none, Err("the response has no content type, not `application/grpc`".to_owned()));
}
