//! A streaming rpc's call (D829): its `send` items as framed input messages, each framed reply
//! as one message `{data}` in proto3 JSON, and the trailers read once the exchange is done.

use bytes::{Bytes, BytesMut};
use http::header::CONTENT_TYPE;
use prost_reflect::{MessageDescriptor, MethodDescriptor};
use serde_json::Value;
use vc_interfaces::{OutgoingFrame, StreamFrame, StreamMode};
use vc_model::{Exchange, Failure, StreamMessage};

use super::super::request;
use super::super::stream::{self, Decoder, StreamRuntime};
use super::{GrpcRuntime, encoded, grpc_wire, json_of};

/// The content type a gRPC answer is written in, `+proto` or another suffix after it.
const GRPC: &str = "application/grpc";

impl StreamRuntime for GrpcRuntime {
    /// A bidirectional rpc sends while it reads; a client stream's messages all go in the
    /// opening request, as its server answers only once the client half-closed.
    fn mode(&self) -> StreamMode {
        let both = |method: &MethodDescriptor| method.is_client_streaming() && method.is_server_streaming();
        StreamMode::Grpc { sends: self.method.as_ref().is_some_and(both) }
    }

    fn decoder(&self) -> Box<dyn Decoder> {
        let output = self.method.as_ref().map(MethodDescriptor::output);
        Box::new(Replies { output, buffer: BytesMut::new(), broken: false })
    }

    /// `value` as one framed input message; one that does not fit it is V5111.
    fn encode(&self, value: &Value) -> Result<OutgoingFrame, Failure> {
        let method = self.method.as_ref().ok_or_else(|| Failure::new("the gRPC runtime is not bound to an rpc"))?;
        let json = serde_json::to_vec(value).map_err(|error| Failure::new(error.to_string()))?;
        let message = encoded(&method.input(), &json)?;
        let frame = grpc_wire::framed(&message).map_err(|error| request::rendering(&error))?;
        Ok(OutgoingFrame::Binary(Bytes::from(frame)))
    }

    /// A streaming client's leading sends are its opening request body: a server may answer
    /// nothing before it read them.
    fn folds(&self) -> bool {
        self.method.as_ref().is_some_and(MethodDescriptor::is_client_streaming)
    }

    fn drains(&self) -> bool {
        true
    }

    fn opened(&self, head: &Exchange) -> Result<(), String> {
        let written = head.response.headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok());
        if written.is_some_and(|value| value.get(..GRPC.len()).is_some_and(|start| start.eq_ignore_ascii_case(GRPC))) {
            return Ok(());
        }
        let what = written.map_or_else(|| "has no content type".to_owned(), |value| format!("is `{value}`"));
        Err(format!("the response {what}, not `{GRPC}`"))
    }
}

/// Reads a reply stream's frames as they arrive, a message `{data}` for each whole one. The
/// first frame it cannot read is a message `{error}`, and nothing after it is read.
struct Replies {
    output: Option<MessageDescriptor>,
    buffer: BytesMut,
    broken: bool,
}

impl Decoder for Replies {
    fn push(&mut self, frame: StreamFrame) -> Vec<StreamMessage> {
        let StreamFrame::Chunk(bytes) = frame else { return Vec::new() };
        if self.broken {
            return Vec::new();
        }
        self.buffer.extend_from_slice(&bytes);
        let mut messages = Vec::new();
        while let Some(taken) = grpc_wire::take_frame(&mut self.buffer) {
            let read = taken.and_then(|message| self.read(&message));
            self.broken = read.is_err();
            messages.push(match read {
                Ok(data) => stream::message([("data", data)]),
                Err(why) => stream::message([("error", Value::String(why))]),
            });
            if self.broken {
                break;
            }
        }
        messages
    }
}

impl Replies {
    /// `message` in proto3 JSON, as the rpc's output.
    fn read(&self, message: &[u8]) -> Result<Value, String> {
        let output = self.output.as_ref().ok_or("the gRPC runtime is not bound to an rpc")?;
        json_of(output, message)
    }
}

#[cfg(test)]
#[path = "grpc_stream_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "grpc_stream_call_tests.rs"]
mod call_tests;
