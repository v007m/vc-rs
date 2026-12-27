//! The runtime of a `grpc` api (D780): its JSON `body` is encoded by the rpc's input message,
//! framed and posted over HTTP/2; the response's one message is decoded by the output message
//! into JSON, and its status is the `grpc-status` code (D824, D825).

use std::fmt;
use std::sync::Arc;

use bytes::Bytes;
use http::header::{CONTENT_TYPE, TE};
use http::{HeaderName, HeaderValue, Uri};
use prost::Message;
use prost_reflect::{DynamicMessage, MessageDescriptor, MethodDescriptor, SerializeOptions};
use serde_json::{Value, json};
use vc_diagnostics::Code;
use vc_model::{Action, ActionId, Api, Exchange, Failure, Protocol, RenderedRequest, grpc_code_name};

use super::call::timeout;
use super::descriptors::DescriptorsAt;
use super::grpc_wire;
use super::protocol::{Bound, ProtocolRuntime};
use super::request;
use super::stream::{self, StreamRuntime};
use crate::Render;

/// The content type of a gRPC request with protobuf messages.
const GRPC: HeaderValue = HeaderValue::from_static("application/grpc");

/// The header a gRPC request sends so the server may answer with trailers.
const TRAILERS: HeaderValue = HeaderValue::from_static("trailers");

/// The header carrying the call's deadline.
const GRPC_TIMEOUT: HeaderName = HeaderName::from_static("grpc-timeout");

/// The URL schemes an api file's `baseUrl` may use, each with the gRPC scheme that sends it
/// through the HTTP/2-only client (D781, D787).
const SCHEMES: [(&str, &str); 2] = [("http", "grpc"), ("https", "grpcs")];

/// `grpc`: the rpc's request and response, encoded and decoded by its method's descriptors. The
/// standard registry holds it unbound; a call binds it to the api's rpc (D825).
#[derive(Default)]
pub struct GrpcRuntime {
    method: Option<MethodDescriptor>,
    /// The descriptors came from the server's reflection, so a body that does not fit them is
    /// V5135 rather than V5111 (D838).
    reflected: bool,
}

impl fmt::Debug for GrpcRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GrpcRuntime")
    }
}

impl ProtocolRuntime for GrpcRuntime {
    fn protocol(&self) -> Protocol {
        Protocol::Grpc
    }

    fn request(&self, render: &Render<'_>, api: &Api, call: (ActionId, &Action)) -> Result<RenderedRequest, Failure> {
        let method = self.bound()?;
        let mut request = request::rendered(render, api, call)?;
        request.uri = grpc_uri(request.uri)?;
        if !(method.is_client_streaming() && request.body.is_empty()) {
            let message = self.input(&request.body)?;
            request.body = Bytes::from(grpc_wire::framed(&message).map_err(|error| request::rendering(&error))?);
        }
        let deadline = grpc_wire::timeout_header(timeout(render.program(), api, call.1));
        let deadline = HeaderValue::try_from(deadline).map_err(|error| Failure::new(error.to_string()))?;
        drop(request.headers.insert(CONTENT_TYPE, GRPC));
        drop(request.headers.insert(TE, TRAILERS));
        drop(request.headers.insert(GRPC_TIMEOUT, deadline));
        Ok(request)
    }

    fn response(&self, exchange: &Exchange) -> Value {
        let streams = self.stream().is_some();
        let mut root = if streams { stream::received(exchange) } else { request::received(exchange) };
        let code = grpc_wire::status(exchange);
        let read = match &self.method {
            Some(_) if streams => Some(Value::Null),
            Some(method) => Some(decoded(&method.output(), &exchange.response.body)),
            None => None,
        };
        if let Some(object) = root.as_object_mut() {
            drop(
                object
                    .insert("status".to_owned(), grpc_code_name(code).map_or_else(|| json!(code), |name| json!(name))),
            );
            drop(object.insert("statusMessage".to_owned(), json!(grpc_wire::status_message(exchange))));
            drop(object.insert("trailers".to_owned(), request::header_map(&exchange.response.trailers)));
            drop(read.map(|body| object.insert("body".to_owned(), body)));
        }
        root
    }

    /// None: a non-`OK` status is the status check's to judge. A body that is not a run of the
    /// output message's frames (the text [`Self::response`] put there) is V5124, unless the
    /// output message's own JSON form is text (`google.protobuf.StringValue` and the like).
    fn errors(&self, response: &Value) -> Result<Vec<Value>, Failure> {
        let text_message = |method: &MethodDescriptor| TEXT_MESSAGES.contains(&method.output().full_name());
        match response.get("body").and_then(Value::as_str) {
            Some(why) if self.method.as_ref().is_some_and(|method| !text_message(method)) => {
                Err(Failure::new(format!("The response is not a gRPC response: {why}"))
                    .with_code(Code::V5124.to_string()))
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Itself on a streaming rpc (D829); a unary one reads no stream.
    fn stream(&self) -> Option<&dyn StreamRuntime> {
        let streams = |method: &MethodDescriptor| method.is_client_streaming() || method.is_server_streaming();
        self.method.as_ref().is_some_and(streams).then_some(self)
    }

    fn status(&self, exchange: &Exchange) -> u16 {
        u16::from(grpc_wire::status(exchange))
    }

    fn bind(&self, (descriptors, url): DescriptorsAt<'_>, api: &Api) -> Result<Option<Bound>, Failure> {
        let call = api.grpc.as_ref().ok_or_else(|| Failure::new("the `grpc` api names no rpc"))?;
        let reflected = call.proto.is_none();
        let unfit =
            |why| if reflected { Failure::new(why).with_code(Code::V5135.to_string()) } else { Failure::new(why) };
        let server = url.map(|url| descriptors.server(api, url));
        let method = descriptors.method(call, server.as_deref()).map_err(unfit)?;
        Ok(Some(Arc::new(Self { method: Some(method), reflected })))
    }
}

impl GrpcRuntime {
    /// The rpc this runtime is bound to.
    fn bound(&self) -> Result<&MethodDescriptor, Failure> {
        self.method.as_ref().ok_or_else(|| Failure::new("the gRPC runtime is not bound to an rpc"))
    }

    /// The JSON `body` as the rpc's input message: V5111 when it does not fit, or V5135 when the
    /// message came from the server's reflection (D838).
    fn input(&self, body: &[u8]) -> Result<Vec<u8>, Failure> {
        let unfit = |failure: Failure| {
            if self.reflected { failure.with_code(Code::V5135.to_string()) } else { failure }
        };
        encoded(&self.bound()?.input(), body).map_err(unfit)
    }
}

/// `uri` with its scheme the gRPC one, so the transport sends it over HTTP/2 only.
pub(super) fn grpc_uri(uri: Uri) -> Result<Uri, Failure> {
    let scheme = uri.scheme_str().unwrap_or_default();
    let Some(&(_, grpc)) = SCHEMES.iter().find(|&&(http, _)| http == scheme) else { return Ok(uri) };
    let mut parts = uri.into_parts();
    parts.scheme = Some(grpc.parse().map_err(|_| Failure::new(format!("`{grpc}` is not a URL scheme")))?);
    Uri::from_parts(parts).map_err(|error| request::rendering(&format!("the gRPC URL does not build: {error}")))
}

/// The rendered JSON `body` as the `input` message's protobuf bytes; no body is the message
/// with every field at its default.
fn encoded(input: &MessageDescriptor, body: &[u8]) -> Result<Vec<u8>, Failure> {
    if body.is_empty() {
        return Ok(DynamicMessage::new(input.clone()).encode_to_vec());
    }
    let mut json = serde_json::Deserializer::from_slice(body);
    let message = DynamicMessage::deserialize(input.clone(), &mut json).and_then(|message| {
        json.end()?;
        Ok(message)
    });
    let fits = |error| request::rendering(&format!("the body is not a `{}` message: {error}", input.full_name()));
    message.map(|message| message.encode_to_vec()).map_err(fits)
}

/// The messages of `body`, each decoded by `output` into proto3 JSON with every field shown: the
/// one message of a unary call, `null` for none, a list for several, and the reason as text for
/// a body that does not decode.
fn decoded(output: &MessageDescriptor, body: &[u8]) -> Value {
    let read = grpc_wire::unframed(body).and_then(|messages| {
        let values = messages.into_iter().map(|message| json_of(output, message));
        values.collect::<Result<Vec<_>, _>>()
    });
    match read {
        Ok(mut values) if values.len() <= 1 => values.pop().unwrap_or(Value::Null),
        Ok(values) => Value::Array(values),
        Err(why) => Value::String(why),
    }
}

/// One `message` decoded by `output`, as JSON.
fn json_of(output: &MessageDescriptor, message: &[u8]) -> Result<Value, String> {
    let named = output.full_name();
    let message = DynamicMessage::decode(output.clone(), message)
        .map_err(|error| format!("a message is not a `{named}`: {error}"))?;
    let options = SerializeOptions::new().skip_default_fields(false);
    message
        .serialize_with_options(serde_json::value::Serializer, &options)
        .map_err(|error| format!("a `{named}` message has no JSON form: {error}"))
}

/// The well-known messages whose proto3 JSON form is a string (or any value), so a reply of one
/// has a text `body` that is not a decode failure.
const TEXT_MESSAGES: [&str; 8] = [
    "google.protobuf.StringValue",
    "google.protobuf.BytesValue",
    "google.protobuf.Int64Value",
    "google.protobuf.UInt64Value",
    "google.protobuf.Timestamp",
    "google.protobuf.Duration",
    "google.protobuf.FieldMask",
    "google.protobuf.Value",
];

#[path = "grpc_stream.rs"]
mod streaming;

#[cfg(test)]
#[path = "grpc_tests.rs"]
mod tests;
