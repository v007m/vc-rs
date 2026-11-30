//! The streaming rpcs of the mock's `orders.v1.OrderService` (D829): a server stream, a client
//! stream read to its end before the one reply, and a bidirectional stream answering each
//! request as it arrives; plus `POST /grpc/echo`, which the stream transport contract reads.

use std::convert::Infallible;

use axum::body::{self, Body, Bytes};
use axum::extract::Request;
use axum::response::Response;
use axum::{Router, routing};
use futures_util::{Stream, StreamExt, stream};
use http_body_util::StreamBody;
use hyper::body::Frame;
use prost::Message;

use super::grpc::{BODY_LIMIT, GetOrderRequest, OK, ORDERS, Order, answer, framed, frames, headed, message, trailers};

/// The order states a watched order passes through: `PLACED`, `PACKED`, `SHIPPED`.
const STATES: [i32; 3] = [1, 2, 3];

/// What `PlaceOrders` answers: how many orders it read and their total.
#[derive(Clone, PartialEq, Eq, Message)]
struct OrderSummary {
    #[prost(int32, tag = "1")]
    count: i32,
    #[prost(int64, tag = "2")]
    total_cents: i64,
}

pub fn routes() -> Router {
    Router::new()
        .route("/orders.v1.OrderService/WatchOrder", routing::post(watch_order))
        .route("/orders.v1.OrderService/PlaceOrders", routing::post(place_orders))
        .route("/orders.v1.OrderService/TrackOrders", routing::post(track_orders))
        .route("/grpc/echo", routing::post(echo))
}

/// The order `order_id` names as it passes through each state, or `NOT_FOUND`.
async fn watch_order(request: Request) -> Response {
    let Some(asked) = message::<GetOrderRequest>(request).await else {
        return answer(None, (13, "the request is not one framed orders.v1.GetOrderRequest"));
    };
    let Some(&(id, _, total_cents)) = ORDERS.iter().find(|(id, ..)| *id == asked.order_id) else {
        return answer(None, (5, &format!("order {} not found", asked.order_id)));
    };
    let order = |state| framed(&Order { id: id.to_owned(), state, total_cents });
    answer(STATES.map(order), OK)
}

/// Reads every order the client sends until it half-closes, then answers their count and total.
async fn place_orders(request: Request) -> Response {
    let read = headed(&request).then_some(());
    let bytes = match read {
        Some(()) => body::to_bytes(request.into_body(), BODY_LIMIT).await.ok(),
        None => None,
    };
    let orders = bytes
        .as_deref()
        .and_then(frames)
        .and_then(|frames| frames.into_iter().map(|frame| Order::decode(frame).ok()).collect::<Option<Vec<_>>>());
    let Some(orders) = orders else {
        return answer(None, (13, "the request is not a run of framed orders.v1.Order"));
    };
    let count = i32::try_from(orders.len()).unwrap_or(i32::MAX);
    let total_cents = orders.iter().map(|order| order.total_cents).sum();
    answer(Some(framed(&OrderSummary { count, total_cents })), OK)
}

/// Answers each `GetOrderRequest` as it arrives with the order it names (an unknown one with
/// only its id), and ends OK when the client half-closes.
async fn track_orders(request: Request) -> Response {
    let requests = whole_frames(request.into_body().into_data_stream());
    let replies = requests.map(|frame| {
        let id = GetOrderRequest::decode(frame.as_ref()).map(|asked| asked.order_id).unwrap_or_default();
        let known = ORDERS.iter().find(|(order, ..)| *order == id);
        let (state, total_cents) = known.map_or((0, 0), |&(_, state, total)| (state, total));
        Frame::data(Bytes::from(framed(&Order { id, state, total_cents })))
    });
    streamed(replies)
}

/// Sends back every byte the client sends as it arrives, then ends OK when the client
/// half-closes.
async fn echo(request: Request) -> Response {
    let chunks = request.into_body().into_data_stream().filter_map(|chunk| async move { chunk.ok() });
    streamed(chunks.map(Frame::data))
}

/// An HTTP 200 gRPC answer whose headers go out at once: `frames`, then the OK trailers.
fn streamed(frames: impl Stream<Item = Frame<Bytes>> + Send + 'static) -> Response {
    let ended = stream::once(async { Frame::trailers(trailers(OK)) });
    let body = Body::new(StreamBody::new(frames.chain(ended).map(Ok::<_, Infallible>)));
    super::grpc::respond(body)
}

/// The messages of `chunks`, each as soon as its whole frame has arrived; ends at the first
/// error, a compressed frame, or the end of `chunks`.
fn whole_frames<E>(chunks: impl Stream<Item = Result<Bytes, E>> + Send + Unpin) -> impl Stream<Item = Bytes> + Send {
    stream::unfold((chunks, Vec::new()), |(mut chunks, mut buffer)| async move {
        loop {
            match take_frame(&mut buffer) {
                Taken::Message(message) => return Some((message, (chunks, buffer))),
                Taken::Compressed => return None,
                Taken::Partial => {}
            }
            buffer.extend_from_slice(&chunks.next().await?.ok()?);
        }
    })
}

/// What the front of a buffer of request bytes holds.
#[derive(Debug, PartialEq, Eq)]
enum Taken {
    /// A whole frame's message, removed from the buffer.
    Message(Bytes),
    /// A whole compressed frame, which the mock does not read.
    Compressed,
    /// No whole frame yet.
    Partial,
}

/// The whole frame at the front of `buffer`, removed from it.
fn take_frame(buffer: &mut Vec<u8>) -> Taken {
    let Some((&[flag, a, b, c, d], rest)) = buffer.split_first_chunk::<5>() else { return Taken::Partial };
    let Ok(length) = usize::try_from(u32::from_be_bytes([a, b, c, d])) else { return Taken::Compressed };
    let Some(message) = rest.get(..length).map(Bytes::copy_from_slice) else { return Taken::Partial };
    drop(buffer.drain(..5 + length));
    if flag == 0 { Taken::Message(message) } else { Taken::Compressed }
}

#[cfg(test)]
mod tests {
    use super::{Taken, take_frame};

    #[test]
    fn a_frame_is_taken_once_whole_and_the_rest_stays() {
        let mut buffer = vec![0, 0, 0, 0, 2, b'h'];
        assert_eq!(take_frame(&mut buffer), Taken::Partial, "the message is not all here");
        buffer.extend_from_slice(&[b'i', 0, 0]);
        assert_eq!(take_frame(&mut buffer), Taken::Message(axum::body::Bytes::from_static(b"hi")));
        assert_eq!(buffer, [0, 0], "the next frame's start stays");
        let mut compressed = vec![1, 0, 0, 0, 0];
        assert_eq!(take_frame(&mut compressed), Taken::Compressed);
    }
}
