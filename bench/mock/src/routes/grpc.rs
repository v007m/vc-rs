//! `orders.v1.OrderService` over gRPC (D787): the unary `GetOrder`, framed and trailed by hand
//! on axum's HTTP/2 server, which a cleartext client reaches by prior knowledge (h2c).

use std::convert::Infallible;
use std::iter;

use axum::body::{self, Body};
use axum::extract::{Path, Request};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Router, routing};
use futures_util::stream;
use http_body_util::StreamBody;
use hyper::body::Frame;
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use prost::Message;

/// The service's `.proto`, as a client compiles it: `orders/v1/orders.proto`.
pub const PROTO: &str = include_str!("../../proto/orders/v1/orders.proto");

const GRPC: &str = "application/grpc";

/// The largest request body read.
const BODY_LIMIT: usize = 4 * 1024 * 1024;

/// What `grpc-message` percent-encodes: controls, non-ASCII bytes and `%`.
const MESSAGE: &AsciiSet = &CONTROLS.add(b'%');

/// The orders `GetOrder` knows: id, state (`orders.v1.State`) and total in cents.
const ORDERS: [(&str, i32, i64); 2] = [("o-1", 3, 1999), ("o-2", 2, 500)];

/// A gRPC status: its code and message.
type Status<'a> = (u8, &'a str);

const OK: Status<'static> = (0, "");

#[derive(Clone, PartialEq, Eq, Message)]
struct GetOrderRequest {
    #[prost(string, tag = "1")]
    order_id: String,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct Order {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(int32, tag = "2")]
    state: i32,
    #[prost(int64, tag = "3")]
    total_cents: i64,
}

/// `POST /orders.v1.OrderService/GetOrder`; any other rpc of the service is UNIMPLEMENTED.
pub fn routes() -> Router {
    Router::new()
        .route("/orders.v1.OrderService/GetOrder", routing::post(get_order))
        .route("/orders.v1.OrderService/{rpc}", routing::post(unimplemented))
}

async fn get_order(request: Request) -> Response {
    let Some(asked) = message::<GetOrderRequest>(request).await else {
        return answer(None, (13, "the request is not one framed orders.v1.GetOrderRequest"));
    };
    let found = ORDERS.iter().find(|(id, ..)| *id == asked.order_id);
    let Some(&(id, state, total_cents)) = found else {
        return answer(None, (5, &format!("order {} not found", asked.order_id)));
    };
    answer(Some(framed(&Order { id: id.to_owned(), state, total_cents })), OK)
}

async fn unimplemented(Path(rpc): Path<String>) -> Response {
    answer(None, (12, &format!("orders.v1.OrderService has no rpc {rpc}")))
}

/// The one message a unary request carries; `None` for a body that is not one uncompressed
/// framed `M`, or a request whose content type is not gRPC's.
async fn message<M: Message + Default>(request: Request) -> Option<M> {
    let content_type = request.headers().get(CONTENT_TYPE)?.to_str().ok()?;
    if !content_type.starts_with(GRPC) {
        return None;
    }
    let bytes = body::to_bytes(request.into_body(), BODY_LIMIT).await.ok()?;
    M::decode(unframed(&bytes)?).ok()
}

/// The message of one 5-byte length-prefixed frame that is `bytes` whole.
fn unframed(bytes: &[u8]) -> Option<&[u8]> {
    let (head, message) = bytes.split_first_chunk::<5>()?;
    let [compressed, length @ ..] = *head;
    let length = usize::try_from(u32::from_be_bytes(length)).ok()?;
    (compressed == 0 && message.len() == length).then_some(message)
}

/// `message` as one uncompressed frame.
fn framed(message: &impl Message) -> Vec<u8> {
    let encoded = message.encode_to_vec();
    let length = u32::try_from(encoded.len()).unwrap_or(u32::MAX);
    iter::once(0).chain(length.to_be_bytes()).chain(encoded).collect()
}

/// A gRPC answer: HTTP 200, the `reply` frame if any, then the trailers with `status` and an
/// `x-request-id`.
fn answer(reply: Option<Vec<u8>>, (code, text): Status<'_>) -> Response {
    let mut trailers = HeaderMap::new();
    trailers.insert("grpc-status", HeaderValue::from(u16::from(code)));
    let encoded = utf8_percent_encode(text, MESSAGE).to_string();
    if let Some(value) = HeaderValue::from_str(&encoded).ok().filter(|_| !text.is_empty()) {
        trailers.insert("grpc-message", value);
    }
    trailers.insert("x-request-id", HeaderValue::from_static("mock-request-1"));
    let data = reply.map(|reply| Frame::data(body::Bytes::from(reply)));
    let frames = data.into_iter().chain(iter::once(Frame::trailers(trailers)));
    let body = Body::new(StreamBody::new(stream::iter(frames.map(Ok::<_, Infallible>))));
    (StatusCode::OK, [(CONTENT_TYPE, GRPC)], body).into_response()
}

#[cfg(test)]
mod tests {
    use super::{GetOrderRequest, Message, framed, unframed};

    #[test]
    fn a_frame_is_a_flag_a_big_endian_length_and_the_message() {
        let request = GetOrderRequest { order_id: "o-1".to_owned() };
        let frame = framed(&request);
        assert_eq!(frame, [0, 0, 0, 0, 5, 0x0a, 3, b'o', b'-', b'1']);
        assert_eq!(unframed(&frame), Some(&frame[5..]));
    }

    #[test]
    fn a_short_compressed_or_padded_frame_is_refused() {
        let frame = framed(&GetOrderRequest { order_id: "o-1".to_owned() });
        assert_eq!(unframed(&frame[..4]), None, "no full head");
        assert_eq!(unframed(&frame[..9]), None, "the message is cut short");
        let mut compressed = frame.clone();
        compressed[0] = 1;
        assert_eq!(unframed(&compressed), None);
        let padded = [frame.as_slice(), &[0]].concat();
        assert_eq!(unframed(&padded), None);
        assert!(GetOrderRequest::decode(&frame[5..]).is_ok());
    }
}
