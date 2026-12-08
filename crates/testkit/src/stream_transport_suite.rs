use http::header::CONTENT_TYPE;
use http::{HeaderValue, Method, StatusCode, Uri};
use vc_interfaces::{
    MessageStream, Opened, OutgoingFrame, SendContext, StreamFrame, StreamMode, StreamTransport, TransportError,
};
use vc_model::{RenderedRequest, Size};

/// The contract every [`StreamTransport`] meets (D112).
///
/// `base` is a URL without a trailing slash whose server speaks the stream contract of
/// `vc-mock-server`: `GET /events?count={n}` answers 200 `text/event-stream` with the events
/// `id: {i}\ndata: {i}\n\n` for `i` from 1 to `n`, starting after a `last-event-id` header's
/// number when there is one, then ends, or with `drop=true` drops the connection instead of
/// ending, which the stream yields as an error; `GET /ws` is a WebSocket that echoes text and binary
/// frames and answers the text `bye` with a close 1000 `bye`; `GET /status/{code}` answers with
/// that status and the JSON body `{"status":{code}}`; `POST /grpc/echo`, over HTTP/2 by the
/// `grpc` scheme, answers 200 `application/grpc`, gives back the request body and each message
/// sent as it arrives, and ends with the trailer `grpc-status: 0` once the client half-closed.
/// [`crate::FakeStreamTransport::contract`] speaks it without a network.
///
/// # Panics
///
/// When the transport breaks the contract.
pub async fn stream_transport_suite(transport: &dyn StreamTransport, base: &str) {
    body_stream_suite(transport, base).await;
    websockets(transport, base).await;
    echoes_a_grpc_stream_until_it_half_closes(transport, base).await;
    sends_only_the_rendered_body_on_a_grpc_stream_that_does_not_send(transport, base).await;
}

/// The body-stream half of [`stream_transport_suite`], for a transport with no WebSocket yet:
/// `GET /events` and `GET /status/{code}` of the same contract.
///
/// # Panics
///
/// When the transport breaks the contract.
pub async fn body_stream_suite(transport: &dyn StreamTransport, base: &str) {
    reads_an_event_stream_to_its_end(transport, base).await;
    resumes_after_the_last_event_id(transport, base).await;
    opens_no_stream_on_an_answer_that_is_not_a_success(transport, base).await;
    caps_a_refused_answer_s_body_at_the_limit(transport, base).await;
    refuses_to_send_on_a_body_stream(transport, base).await;
    ends_at_its_first_error(transport, base).await;
}

async fn websockets(transport: &dyn StreamTransport, base: &str) {
    opens_a_websocket_on_its_handshake_only(transport, base).await;
    opens_no_websocket_on_a_200(transport, base).await;
    hands_the_server_s_close_over_as_a_last_frame(transport, base).await;
    if let Some(stream) =
        open(transport, request(base, "/ws"), StreamMode::WebSocket).await.and_then(|opened| opened.stream)
    {
        message_stream_suite(stream).await;
    }
}

/// The contract every open WebSocket [`MessageStream`] to an echo server meets: it sends and
/// receives text and binary frames in order, and ends after the client closes, refusing to send
/// after it.
///
/// # Panics
///
/// When the stream breaks the contract.
pub async fn message_stream_suite(mut stream: Box<dyn MessageStream>) {
    let frames = [OutgoingFrame::Text("hi".to_owned()), OutgoingFrame::Binary(bytes::Bytes::from_static(&[0, 255]))];
    for frame in frames {
        assert_eq!(stream.send(frame.clone()).await, Ok(()), "sending {frame:?}");
        assert_eq!(stream.next().await, Some(Ok(frame.into())), "the echo comes back as sent");
    }
    ends_after_closing(stream.as_mut()).await;
}

async fn ends_after_closing(stream: &mut dyn MessageStream) {
    assert_eq!(stream.close(1000).await, Ok(()));
    let sent = stream.send(OutgoingFrame::Text("late".to_owned())).await;
    assert!(sent.is_err(), "a closed stream refuses to send, not {sent:?}");
    assert_eq!(stream.next().await, None, "a closed stream ends");
}

/// Opens `request`; asserts the open succeeds, so `None` never reaches a caller.
async fn open(transport: &dyn StreamTransport, request: RenderedRequest, mode: StreamMode) -> Option<Opened> {
    let target = request.uri.clone();
    let result = transport.open(request, mode, &SendContext::default()).await;
    assert_eq!(result.as_ref().err(), None, "opening {target} as {mode:?} failed");
    result.ok()
}

fn request(base: &str, path: &str) -> RenderedRequest {
    RenderedRequest::new(Method::GET, Uri::try_from(format!("{base}{path}")).unwrap_or_default())
}

/// The stream `opened` holds; asserts there is one, so `None` never reaches a caller.
fn streamed(opened: Opened) -> Option<Box<dyn MessageStream>> {
    let status = opened.head.response.status;
    assert!(opened.stream.is_some(), "a {status} answer opens a stream");
    opened.stream
}

/// Every chunk the stream yields until it ends, as text.
async fn read_to_end(stream: &mut dyn MessageStream) -> String {
    let mut text = String::new();
    while let Some(frame) = stream.next().await {
        assert!(matches!(frame, Ok(StreamFrame::Chunk(_))), "a body stream yields chunks, not {frame:?}");
        if let Ok(StreamFrame::Chunk(chunk)) = frame {
            text.push_str(&String::from_utf8_lossy(&chunk));
        }
    }
    text
}

async fn reads_an_event_stream_to_its_end(transport: &dyn StreamTransport, base: &str) {
    let Some(opened) = open(transport, request(base, "/events?count=2"), StreamMode::Body).await else { return };
    assert_eq!(opened.head.response.status, StatusCode::OK);
    let kind = opened.head.response.headers.get(CONTENT_TYPE).map(HeaderValue::as_bytes);
    assert!(kind.is_some_and(|kind| kind.starts_with(b"text/event-stream")), "{kind:?}");
    let Some(mut stream) = streamed(opened) else { return };
    assert_eq!(read_to_end(stream.as_mut()).await, "id: 1\ndata: 1\n\nid: 2\ndata: 2\n\n");
}

async fn resumes_after_the_last_event_id(transport: &dyn StreamTransport, base: &str) {
    let mut resumed = request(base, "/events?count=3");
    resumed.headers.insert("last-event-id", HeaderValue::from_static("1"));
    let Some(opened) = open(transport, resumed, StreamMode::Body).await else { return };
    let Some(mut stream) = streamed(opened) else { return };
    assert_eq!(read_to_end(stream.as_mut()).await, "id: 2\ndata: 2\n\nid: 3\ndata: 3\n\n");
}

async fn opens_no_stream_on_an_answer_that_is_not_a_success(transport: &dyn StreamTransport, base: &str) {
    refuses_to_open_on(transport, (base, StreamMode::Body, 503)).await;
}

async fn refuses_to_open_on(transport: &dyn StreamTransport, (base, mode, code): (&str, StreamMode, u16)) {
    let Some(opened) = open(transport, request(base, &format!("/status/{code}")), mode).await else { return };
    assert_eq!(opened.head.response.status.as_u16(), code, "{mode:?}");
    assert!(opened.stream.is_none(), "{mode:?}: a {code} answer opens no stream");
}

async fn opens_a_websocket_on_its_handshake_only(transport: &dyn StreamTransport, base: &str) {
    refuses_to_open_on(transport, (base, StreamMode::WebSocket, 404)).await;
    let Some(opened) = open(transport, request(base, "/ws"), StreamMode::WebSocket).await else { return };
    assert_eq!(opened.head.response.status, StatusCode::SWITCHING_PROTOCOLS);
}

async fn opens_no_websocket_on_a_200(transport: &dyn StreamTransport, base: &str) {
    let Some(opened) = open(transport, request(base, "/status/200"), StreamMode::WebSocket).await else { return };
    assert_eq!(opened.head.response.status, StatusCode::OK);
    assert!(opened.stream.is_none(), "a WebSocket opens only on its 101 handshake");
}

async fn caps_a_refused_answer_s_body_at_the_limit(transport: &dyn StreamTransport, base: &str) {
    let limit = Size::from_bytes(8);
    let ctx = SendContext { body_limit: limit, ..SendContext::default() };
    let refused = transport.open(request(base, "/status/503"), StreamMode::Body, &ctx).await;
    assert_eq!(refused.err(), Some(TransportError::BodyTooLarge { limit }), "a refused body over the limit");
    let Some(opened) = open(transport, request(base, "/status/503"), StreamMode::Body).await else { return };
    assert_eq!(opened.head.response.body.as_ref(), br#"{"status":503}"#, "a refused body is read in full");
}

async fn refuses_to_send_on_a_body_stream(transport: &dyn StreamTransport, base: &str) {
    let Some(opened) = open(transport, request(base, "/events?count=1"), StreamMode::Body).await else { return };
    let Some(mut stream) = streamed(opened) else { return };
    let sent = stream.send(OutgoingFrame::Text("hi".to_owned())).await;
    assert!(matches!(sent, Err(TransportError::InvalidRequest { .. })), "{sent:?}");
}

async fn hands_the_server_s_close_over_as_a_last_frame(transport: &dyn StreamTransport, base: &str) {
    let Some(opened) = open(transport, request(base, "/ws"), StreamMode::WebSocket).await else { return };
    let Some(mut stream) = streamed(opened) else { return };
    assert_eq!(stream.send(OutgoingFrame::Text("bye".to_owned())).await, Ok(()));
    assert_eq!(stream.next().await, Some(Ok(StreamFrame::Close { code: 1000, reason: "bye".to_owned() })));
    let sent = stream.send(OutgoingFrame::Text("hi".to_owned())).await;
    assert!(sent.is_err(), "sending after the server's close: {sent:?}");
    for _ in 0..2 {
        assert_eq!(stream.next().await, None, "nothing follows the server's close");
    }
}

/// A `POST` of `body` to `path` over the `grpc` scheme, as a gRPC call is sent.
fn grpc_request(base: &str, path: &str, body: &'static [u8]) -> RenderedRequest {
    let base = base.replacen("http://", "grpc://", 1);
    let mut request = RenderedRequest::new(Method::POST, Uri::try_from(format!("{base}{path}")).unwrap_or_default());
    request.headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/grpc"));
    request.headers.insert("te", HeaderValue::from_static("trailers"));
    request.body = bytes::Bytes::from_static(body);
    request
}

/// The next `count` bytes the stream yields, however the network split them.
async fn read_bytes(stream: &mut dyn MessageStream, count: usize) -> Vec<u8> {
    let mut read = Vec::new();
    while read.len() < count {
        let frame = stream.next().await;
        assert!(matches!(frame, Some(Ok(StreamFrame::Chunk(_)))), "expected more bytes, got {frame:?}");
        let Some(Ok(StreamFrame::Chunk(chunk))) = frame else { break };
        read.extend_from_slice(&chunk);
    }
    read
}

/// The stream's last frame: the OK trailers, then nothing.
async fn ends_with_ok_trailers(stream: &mut dyn MessageStream) {
    let ended = stream.next().await;
    assert!(matches!(ended, Some(Ok(StreamFrame::Trailers(_)))), "trailers end a gRPC stream, not {ended:?}");
    let Some(Ok(StreamFrame::Trailers(trailers))) = ended else { return };
    assert_eq!(trailers.get("grpc-status").map(HeaderValue::as_bytes), Some(&b"0"[..]));
    assert_eq!(stream.next().await, None, "nothing follows the trailers");
}

/// The request body comes back first, then a message sent as it arrives.
async fn echoes_each_message(stream: &mut dyn MessageStream) {
    assert_eq!(read_bytes(stream, 2).await, b"ab", "the request body goes out first");
    let sent = stream.send(OutgoingFrame::Binary(bytes::Bytes::from_static(b"cd"))).await;
    assert_eq!(sent, Ok(()));
    assert_eq!(read_bytes(stream, 2).await, b"cd", "a message sent is read back as it arrives");
}

async fn echoes_a_grpc_stream_until_it_half_closes(transport: &dyn StreamTransport, base: &str) {
    let request = grpc_request(base, "/grpc/echo", b"ab");
    let Some(opened) = open(transport, request, StreamMode::Grpc { sends: true }).await else { return };
    assert_eq!(opened.head.response.status, StatusCode::OK);
    let Some(mut stream) = streamed(opened) else { return };
    echoes_each_message(stream.as_mut()).await;
    assert_eq!(stream.finish().await, Ok(()));
    let late = stream.send(OutgoingFrame::Binary(bytes::Bytes::from_static(b"ef"))).await;
    assert!(matches!(late, Err(TransportError::InvalidRequest { .. })), "sending after the half-close: {late:?}");
    ends_with_ok_trailers(stream.as_mut()).await;
}

async fn sends_only_the_rendered_body_on_a_grpc_stream_that_does_not_send(transport: &dyn StreamTransport, base: &str) {
    let request = grpc_request(base, "/grpc/echo", b"ab");
    let Some(opened) = open(transport, request, StreamMode::Grpc { sends: false }).await else { return };
    let Some(mut stream) = streamed(opened) else { return };
    let sent = stream.send(OutgoingFrame::Binary(bytes::Bytes::from_static(b"cd"))).await;
    assert!(matches!(sent, Err(TransportError::InvalidRequest { .. })), "{sent:?}");
    assert_eq!(read_bytes(stream.as_mut(), 2).await, b"ab");
    ends_with_ok_trailers(stream.as_mut()).await;
}

async fn ends_at_its_first_error(transport: &dyn StreamTransport, base: &str) {
    let path = "/events?count=1&drop=true";
    let Some(opened) = open(transport, request(base, path), StreamMode::Body).await else { return };
    let Some(mut stream) = streamed(opened) else { return };
    assert_eq!(stream.next().await, Some(Ok(StreamFrame::Chunk(bytes::Bytes::from_static(b"id: 1\ndata: 1\n\n")))));
    let dropped = stream.next().await;
    assert!(matches!(dropped, Some(Err(_))), "a dropped connection is an error, not {dropped:?}");
    for _ in 0..2 {
        assert_eq!(stream.next().await, None, "an error ends the stream");
    }
}
