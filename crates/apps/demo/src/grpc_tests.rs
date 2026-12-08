use axum::body::Bytes;
use axum::http::StatusCode;
use prost::Message;

use super::{MAX_NAME, SayHelloRequest, SayHelloResponse, frame, messages};
use crate::testing::call;

async fn hello(name: &str) -> (Vec<String>, (String, String)) {
    let body = frame(&SayHelloRequest { name: name.to_owned() });
    let (status, replies, trailers) = call("/demo.v1.GreeterService/SayHello", "application/grpc", body).await;
    assert_eq!(status, StatusCode::OK);
    let read = |reply: &Vec<u8>| SayHelloResponse::decode(reply.as_slice()).unwrap().message;
    (replies.iter().map(read).collect(), trailers)
}

fn status(code: &str, text: &str) -> (String, String) {
    (code.to_owned(), text.to_owned())
}

#[tokio::test]
async fn say_hello_greets_the_trimmed_name() {
    assert_eq!(hello("  Ada ").await, (vec!["Hello, Ada!".to_owned()], status("0", "")));
}

#[tokio::test]
async fn an_empty_or_overlong_name_is_invalid_argument() {
    assert_eq!(hello(" ").await, (vec![], status("3", "name is required")));
    assert_eq!(hello(&"a".repeat(MAX_NAME)).await.1, status("0", ""));
    assert_eq!(hello(&"a".repeat(MAX_NAME + 1)).await, (vec![], status("3", "name is longer than 100 bytes")));
}

#[tokio::test]
async fn another_rpc_is_unimplemented() {
    let body = frame(&SayHelloRequest::default());
    let (_, replies, trailers) = call("/demo.v1.GreeterService/SayGoodbye", "application/grpc", body).await;
    assert_eq!((replies.len(), trailers), (0, status("12", "no such rpc")));
}

#[tokio::test]
async fn a_body_that_is_not_one_framed_request_or_not_grpc_is_internal() {
    let path = "/demo.v1.GreeterService/SayHello";
    let one = frame(&SayHelloRequest { name: "Ada".to_owned() });
    let expected = status("13", "the request is not one framed demo.v1.SayHelloRequest");
    for (content_type, body) in [
        ("application/json", one.clone()),
        ("application/grpc", Bytes::from([one.as_ref(), &one].concat())),
        ("application/grpc", one.slice(..4)),
        ("application/grpc", Bytes::from([&[1], &one[1..]].concat())),
    ] {
        assert_eq!(call(path, content_type, body).await.2, expected, "{content_type}");
    }
}

#[test]
fn a_frame_is_a_zero_flag_a_big_endian_length_and_the_message() {
    let framed = frame(&SayHelloRequest { name: "Ada".to_owned() });
    assert_eq!(framed.as_ref(), [0, 0, 0, 0, 5, 0x0a, 3, b'A', b'd', b'a']);
    assert_eq!(messages(&framed), Some(vec![&framed[5..]]));
    assert_eq!(messages(&[]), Some(vec![]));
}
