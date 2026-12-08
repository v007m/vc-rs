//! The demo's gRPC `demo.v1.GreeterService` (D843): `SayHello` answers `Hello, <name>!`, and an
//! empty or overlong name is `INVALID_ARGUMENT`. Only the binary serves it, over h2c: the
//! playground's in-process router has no HTTP/2 connection to send trailers on. Reflection is in
//! [`crate::grpc_reflection`].

use std::convert::Infallible;
use std::iter;

use axum::body::{self, Body, Bytes};
use axum::extract::Request;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::Response;
use axum::{Router, routing};
use futures_util::stream;
use http_body_util::StreamBody;
use hyper::body::Frame;
use prost::Message;

/// The service's `.proto`, as a client compiles it: `demo/v1/greeter.proto`.
pub const PROTO: &str = include_str!("../proto/demo/v1/greeter.proto");

/// The longest name `SayHello` greets, in bytes.
pub const MAX_NAME: usize = 100;

/// The largest request body read.
const BODY_LIMIT: usize = 64 * 1024;

const GRPC: &str = "application/grpc";

/// gRPC's status codes the demo answers with.
pub const OK: u16 = 0;
const INVALID_ARGUMENT: u16 = 3;
const UNIMPLEMENTED: u16 = 12;
pub const INTERNAL: u16 = 13;

#[derive(Clone, PartialEq, Eq, Message)]
struct SayHelloRequest {
    #[prost(string, tag = "1")]
    name: String,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct SayHelloResponse {
    #[prost(string, tag = "1")]
    message: String,
}

/// `POST /demo.v1.GreeterService/SayHello`, and `UNIMPLEMENTED` for any other rpc of it.
pub fn routes() -> Router {
    Router::new()
        .route("/demo.v1.GreeterService/SayHello", routing::post(say_hello))
        .route("/demo.v1.GreeterService/{rpc}", routing::post(async || reply(Vec::new(), UNIMPLEMENTED, "no such rpc")))
}

async fn say_hello(request: Request) -> Response {
    let asked = read::<SayHelloRequest>(request).await;
    let Some([hello]) = asked.as_deref() else {
        return reply(Vec::new(), INTERNAL, "the request is not one framed demo.v1.SayHelloRequest");
    };
    let name = hello.name.trim();
    if name.is_empty() {
        return reply(Vec::new(), INVALID_ARGUMENT, "name is required");
    }
    if name.len() > MAX_NAME {
        return reply(Vec::new(), INVALID_ARGUMENT, "name is longer than 100 bytes");
    }
    reply(vec![frame(&SayHelloResponse { message: format!("Hello, {name}!") })], OK, "")
}

/// Every message of a gRPC request's body; `None` when its content type is not gRPC's, or its
/// body is not a run of whole uncompressed frames of `M`.
pub async fn read<M: Message + Default>(request: Request) -> Option<Vec<M>> {
    let typed = request.headers().get(CONTENT_TYPE).is_some_and(|value| value.as_bytes().starts_with(GRPC.as_bytes()));
    let bytes = body::to_bytes(request.into_body(), BODY_LIMIT).await.ok().filter(|_| typed)?;
    messages(&bytes)?.into_iter().map(|message| M::decode(message).ok()).collect()
}

/// The messages of `bytes`: each a zero flag, a big-endian `u32` length, then that many bytes.
pub fn messages(mut bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut found = Vec::new();
    while let Some((head, rest)) = bytes.split_first_chunk::<5>() {
        let [0, length @ ..] = *head else { return None };
        let (message, after) = rest.split_at_checked(usize::try_from(u32::from_be_bytes(length)).ok()?)?;
        found.push(message);
        bytes = after;
    }
    bytes.is_empty().then_some(found)
}

/// `message`, framed.
pub fn frame(message: &impl Message) -> Bytes {
    let encoded = message.encode_to_vec();
    let length = u32::try_from(encoded.len()).unwrap_or(u32::MAX).to_be_bytes();
    Bytes::from([&[0], length.as_slice(), &encoded].concat())
}

/// HTTP 200 with the `frames`, then the trailers: `code`, and `text` unless it is empty. Every
/// `text` is plain ASCII, so it needs no percent-encoding.
pub fn reply(frames: Vec<Bytes>, code: u16, text: &'static str) -> Response {
    let mut trailers = HeaderMap::new();
    drop(trailers.insert("grpc-status", HeaderValue::from(code)));
    if !text.is_empty() {
        drop(trailers.insert("grpc-message", HeaderValue::from_static(text)));
    }
    let frames = frames.into_iter().map(Frame::data).chain(iter::once(Frame::trailers(trailers)));
    let body = Body::new(StreamBody::new(stream::iter(frames.map(Ok::<_, Infallible>))));
    let mut response = Response::new(body);
    drop(response.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static(GRPC)));
    response
}

#[cfg(test)]
#[path = "grpc_tests.rs"]
mod tests;
