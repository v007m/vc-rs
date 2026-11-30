use async_trait::async_trait;
use bytes::Bytes;
use http::HeaderMap;
use vc_model::{Exchange, Protocol, RenderedRequest, StatusPattern};

use crate::{SendContext, TransportError};

/// Opens one streaming exchange: an SSE response body, a WebSocket (D382) or a gRPC call's
/// HTTP/2 stream (D829).
///
/// Like [`crate::Transport`] it knows nothing of auth, retries or per-host limits; the
/// executor's request pipeline wraps the open. The HTTP adapter implements both ports;
/// `vc-testkit` has a fake, and every implementation runs `stream_transport_suite` (D112).
#[async_trait]
pub trait StreamTransport: Send + Sync {
    /// Sends `request` and opens a stream only on an answer whose status is the `mode`'s
    /// [`StreamMode::opens_on`]. Any other answer is refused: a successful open with no stream,
    /// its body read in full and capped at `ctx.body_limit` as [`crate::Transport::send`] reads it.
    ///
    /// # Errors
    ///
    /// A [`TransportError`] when no complete response head arrived.
    async fn open(
        &self,
        request: RenderedRequest,
        mode: StreamMode,
        ctx: &SendContext,
    ) -> Result<Opened, TransportError>;
}

/// How the stream is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub enum StreamMode {
    /// The response body, as byte chunks (`sse`).
    Body,
    /// WebSocket frames after an HTTP/1.1 upgrade (`websocket`).
    WebSocket,
    /// A gRPC call's HTTP/2 stream (`grpc`, D829): the response body as byte chunks, then its
    /// trailers. With `sends`, the request body stays open after the rendered body, each
    /// [`MessageStream::send`] adds to it, and [`MessageStream::finish`] ends it (a half-close);
    /// without, the request is the rendered body alone.
    Grpc {
        /// Whether messages are sent after the stream opened.
        sends: bool,
    },
}

impl StreamMode {
    /// The status a stream of this mode opens on: the success status of the type it reads.
    #[must_use]
    pub const fn opens_on(self) -> StatusPattern {
        let protocol = match self {
            Self::Body => Protocol::Sse,
            Self::WebSocket => Protocol::Websocket,
            Self::Grpc { .. } => return StatusPattern::Code(200),
        };
        protocol.success_status()
    }
}

/// An opened stream: the opening response, and the stream when one opened.
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Opened {
    /// The opening response: the SSE response head, or the WebSocket handshake. Its body is
    /// empty when a stream opened.
    pub head: Exchange,
    /// The stream, or `None` when the answer opened none.
    pub stream: Option<Box<dyn MessageStream>>,
}

impl std::fmt::Debug for Opened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Opened").field("head", &self.head).field("stream", &self.stream.is_some()).finish()
    }
}

/// One open stream. The adapter answers pings itself; pings and pongs are never surfaced.
#[async_trait]
pub trait MessageStream: Send {
    /// Sends `frame` on a WebSocket, or a [`OutgoingFrame::Binary`] as more of a gRPC request
    /// body opened with `sends`. A close is sent only by [`MessageStream::close`].
    ///
    /// # Errors
    ///
    /// [`TransportError::InvalidRequest`] on a stream that cannot send this frame (a body
    /// stream, a gRPC stream without `sends` or after [`MessageStream::finish`]), a
    /// [`TransportError`], with nothing sent, once the stream ended (after [`MessageStream::close`],
    /// the server's `Close` or an `Err` from `next`), or one when the connection broke.
    async fn send(&mut self, frame: OutgoingFrame) -> Result<(), TransportError>;

    /// The next frame, or `None` once the stream ended; never `None` before then. While the stream
    /// is open and nothing arrives, it waits as a silent server would; the caller's timeout ends
    /// it. A server's WebSocket close is one final [`StreamFrame::Close`]; an `Err` ends the
    /// stream too. Nothing follows a `Close` or an `Err`: every later call returns `None`.
    ///
    /// Cancel-safe: a call dropped before it returns loses no frame, as a `select!` loop that
    /// also waits on something else drops it. A partly read frame stays in the stream and the
    /// next call goes on with it.
    async fn next(&mut self) -> Option<Result<StreamFrame, TransportError>>;

    /// Ends what the client sends and keeps reading: a gRPC stream half-closes its request
    /// body. Nothing else sends a half-close, so the default does nothing.
    ///
    /// # Errors
    ///
    /// A [`TransportError`] when the half-close could not be sent.
    async fn finish(&mut self) -> Result<(), TransportError> {
        Ok(())
    }

    /// Ends the stream: a WebSocket sends a close with `code` and waits for the server's; a body
    /// stream is dropped. Later calls to `next` return `None`, and to `send` an error.
    ///
    /// # Errors
    ///
    /// A [`TransportError`] when the close could not be sent or answered.
    async fn close(&mut self, code: u16) -> Result<(), TransportError>;
}

/// One frame a client sends on a WebSocket: data only, as [`MessageStream::close`] sends the
/// close.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub enum OutgoingFrame {
    /// A text frame.
    Text(String),
    /// A binary frame.
    Binary(Bytes),
}

impl From<OutgoingFrame> for StreamFrame {
    fn from(frame: OutgoingFrame) -> Self {
        match frame {
            OutgoingFrame::Text(text) => Self::Text(text),
            OutgoingFrame::Binary(bytes) => Self::Binary(bytes),
        }
    }
}

/// One unit read from a stream.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub enum StreamFrame {
    /// Bytes of a response body, split wherever the network split them.
    Chunk(Bytes),
    /// A WebSocket text frame.
    Text(String),
    /// A WebSocket binary frame.
    Binary(Bytes),
    /// The trailers ending a response body, as a gRPC call's status arrives.
    Trailers(HeaderMap),
    /// A WebSocket close.
    Close {
        /// The close code.
        code: u16,
        /// The close reason.
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use vc_model::StatusPattern;

    use super::{OutgoingFrame, StreamFrame, StreamMode};

    #[test]
    fn a_body_stream_opens_on_2xx_a_websocket_on_its_101_handshake_and_grpc_on_200() {
        let modes = [StreamMode::Body, StreamMode::WebSocket, StreamMode::Grpc { sends: true }];
        let codes = [StatusPattern::Class(2), StatusPattern::Code(101), StatusPattern::Code(200)];
        assert_eq!(modes.map(StreamMode::opens_on), codes);
        assert_eq!(StreamMode::Grpc { sends: false }.opens_on(), StatusPattern::Code(200));
    }

    #[test]
    fn an_outgoing_frame_reads_back_as_the_same_frame_received() {
        let text = StreamFrame::from(OutgoingFrame::Text("hi".to_owned()));
        let binary = StreamFrame::from(OutgoingFrame::Binary(bytes::Bytes::from_static(&[0, 255])));
        assert_eq!(
            (text, binary),
            (StreamFrame::Text("hi".to_owned()), StreamFrame::Binary(bytes::Bytes::from_static(&[0, 255])))
        );
    }
}
