//! The stream port over HTTP (D427): a body stream is the answer's body, handed over chunk by
//! chunk as it arrives, then its trailers; a gRPC stream that sends also keeps its request body
//! open (D829); a WebSocket is the connection its 101 answer upgrades ([`crate::websocket`], D460).

use async_trait::async_trait;
use bytes::Bytes;
use http::Request;
use http_body_util::channel::{Channel, Sender};
use http_body_util::{BodyExt, Either};
use hyper::body::{Frame, Incoming};
use vc_interfaces::{
    MessageStream, Opened, OutgoingFrame, SendContext, StreamFrame, StreamMode, StreamTransport, TransportError,
};
use vc_model::RenderedRequest;

use crate::transport::WireBody;
use crate::{HttpTransport, body, websocket};

/// How many written messages a gRPC request body holds before a send waits for the wire.
const BUFFERED: usize = 16;

#[async_trait]
impl StreamTransport for HttpTransport {
    async fn open(
        &self,
        request: RenderedRequest,
        mode: StreamMode,
        ctx: &SendContext,
    ) -> Result<Opened, TransportError> {
        match mode {
            StreamMode::WebSocket => websocket::open(self, request, ctx).await,
            StreamMode::Body | StreamMode::Grpc { .. } => self.body_stream(request, (mode, ctx)).await,
        }
    }
}

impl HttpTransport {
    /// Opens `request` as a body stream. An answer whose status is the `mode`'s
    /// [`StreamMode::opens_on`] streams its body as it comes; any other answer opens no stream,
    /// its body read in full under `ctx.body_limit`. The request is sent as rendered, with no
    /// `accept-encoding` added, and a streamed body that is encoded anyway is refused, since it
    /// cannot be decoded a chunk at a time.
    async fn body_stream(
        &self,
        request: RenderedRequest,
        (mode, ctx): (StreamMode, &SendContext),
    ) -> Result<Opened, TransportError> {
        let mut wire = self.wire_request(&request, false)?;
        let sends = mode == StreamMode::Grpc { sends: true };
        let sender = if sends { Some(kept_open(&mut wire, request.body.clone())?) } else { None };
        let answered = self.answer(wire, ctx).await?;
        if !mode.opens_on().matches(answered.parts.status.as_u16()) {
            drop(sender);
            return Ok(Opened { head: answered.read(request, ctx.body_limit).await?, stream: None });
        }
        if let Some(encoding) = body::encodings(&answered.parts.headers).into_iter().next() {
            let reason = "a stream is read as it arrives, so its body cannot be encoded".to_owned();
            return Err(TransportError::Decode { encoding, reason });
        }
        let (head, body) = answered.streamed(request);
        Ok(Opened { head, stream: Some(Box::new(BodyStream { body: Some(body), sender })) })
    }
}

/// Makes `wire`'s body one kept open after its `rendered` bytes, and the sender that writes the
/// rest of it.
fn kept_open(wire: &mut Request<WireBody>, rendered: Bytes) -> Result<Sender<Bytes>, TransportError> {
    let (mut sender, channel) = Channel::new(BUFFERED);
    if !rendered.is_empty() {
        let full = |_| TransportError::InvalidRequest { reason: "the request body did not fit its buffer".to_owned() };
        sender.try_send(Frame::data(rendered)).map_err(full)?;
    }
    *wire.body_mut() = Either::Right(channel);
    Ok(sender)
}

/// An answer's body as a stream: each data frame is a [`StreamFrame::Chunk`] and its trailers a
/// [`StreamFrame::Trailers`]; it ends at the body's end, its first error or
/// [`MessageStream::close`]. With a `sender`, a gRPC request body is still being written.
struct BodyStream {
    body: Option<Incoming>,
    sender: Option<Sender<Bytes>>,
}

#[async_trait]
impl MessageStream for BodyStream {
    async fn send(&mut self, frame: OutgoingFrame) -> Result<(), TransportError> {
        let (Some(sender), OutgoingFrame::Binary(bytes)) = (self.sender.as_mut(), frame) else {
            let reason = "this stream sends no message: a body stream only reads, and a gRPC stream sends \
                          binary messages until it half-closes";
            return Err(TransportError::InvalidRequest { reason: reason.to_owned() });
        };
        let sent = sender.send_data(bytes).await;
        sent.map_err(|error| {
            self.sender = None;
            TransportError::Protocol { reason: format!("the request body closed: {error}") }
        })
    }

    // Cancel-safe, as the trait asks: its one await is `BodyExt::frame`, whose future only
    // polls `Incoming::poll_frame`; hyper keeps what is not yet a whole frame in the body, and a
    // frame is returned in the same poll that took it.
    async fn next(&mut self) -> Option<Result<StreamFrame, TransportError>> {
        let body = self.body.as_mut()?;
        loop {
            let Some(frame) = body.frame().await else { break };
            match frame.map(Frame::into_data) {
                Ok(Ok(data)) if !data.is_empty() => return Some(Ok(StreamFrame::Chunk(data))),
                Ok(Ok(_)) => {}
                Ok(Err(frame)) => {
                    if let Ok(trailers) = frame.into_trailers() {
                        return Some(Ok(StreamFrame::Trailers(trailers)));
                    }
                }
                Err(error) => {
                    self.body = None;
                    return Some(Err(TransportError::Protocol { reason: error.to_string() }));
                }
            }
        }
        self.body = None;
        None
    }

    async fn finish(&mut self) -> Result<(), TransportError> {
        self.sender = None;
        Ok(())
    }

    async fn close(&mut self, code: u16) -> Result<(), TransportError> {
        let _ = code;
        (self.body, self.sender) = (None, None);
        Ok(())
    }
}
