//! Server reflection for the demo's `demo.v1.GreeterService` (D843): `grpc.reflection.v1` lists
//! the services and sends the file of any `demo.v1` symbol, or of `demo/v1/greeter.proto`;
//! anything else is `NOT_FOUND`. There is no `v1alpha`; a client falls back to it on its own.

use axum::extract::Request;
use axum::response::Response;
use axum::{Router, routing};
use prost::Message;
use protox::Compiler;
use protox::file::{File, FileResolver};

use crate::grpc::{INTERNAL, OK, PROTO, frame, read, reply};

/// The service's `.proto`, by the name a client imports it as.
const FILE: &str = "demo/v1/greeter.proto";

/// The services listed.
const SERVICES: [&str; 2] = ["demo.v1.GreeterService", "grpc.reflection.v1.ServerReflection"];

/// gRPC's `NOT_FOUND`, sent in an `ErrorResponse`.
const NOT_FOUND: i32 = 5;

/// A `ServerReflectionRequest`, with the asks the demo answers.
#[derive(Clone, PartialEq, Eq, Message)]
struct Ask {
    #[prost(string, tag = "1")]
    host: String,
    #[prost(string, optional, tag = "3")]
    file_by_filename: Option<String>,
    #[prost(string, optional, tag = "4")]
    file_containing_symbol: Option<String>,
    #[prost(string, optional, tag = "7")]
    list_services: Option<String>,
}

/// A `ServerReflectionResponse`.
#[derive(Clone, PartialEq, Eq, Message)]
struct Answer {
    #[prost(string, tag = "1")]
    valid_host: String,
    #[prost(message, optional, tag = "2")]
    original_request: Option<Ask>,
    #[prost(message, optional, tag = "4")]
    file_descriptor_response: Option<Files>,
    #[prost(message, optional, tag = "6")]
    list_services_response: Option<Services>,
    #[prost(message, optional, tag = "7")]
    error_response: Option<Refusal>,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct Files {
    #[prost(bytes = "vec", repeated, tag = "1")]
    file_descriptor_proto: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct Services {
    #[prost(message, repeated, tag = "1")]
    service: Vec<Named>,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct Named {
    #[prost(string, tag = "1")]
    name: String,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct Refusal {
    #[prost(int32, tag = "1")]
    error_code: i32,
    #[prost(string, tag = "2")]
    error_message: String,
}

/// `POST /grpc.reflection.v1.ServerReflection/ServerReflectionInfo`.
pub fn routes() -> Router {
    Router::new().route("/grpc.reflection.v1.ServerReflection/ServerReflectionInfo", routing::post(reflect))
}

/// One answer for each ask the client sent before it half-closed.
async fn reflect(request: Request) -> Response {
    let Some(asks) = read::<Ask>(request).await else {
        return reply(Vec::new(), INTERNAL, "the request is not a run of framed reflection requests");
    };
    reply(asks.into_iter().map(|ask| frame(&answered(ask))).collect(), OK, "")
}

/// The answer to `ask`, which it echoes.
fn answered(ask: Ask) -> Answer {
    let mut answer = Answer { valid_host: ask.host.clone(), ..Answer::default() };
    if ask.list_services.is_some() {
        let service = SERVICES.map(|name| Named { name: name.to_owned() }).into();
        answer.list_services_response = Some(Services { service });
    } else if let Some(file) = described(&ask) {
        answer.file_descriptor_response = Some(Files { file_descriptor_proto: vec![file] });
    } else {
        let asked = ask.file_containing_symbol.as_ref().or(ask.file_by_filename.as_ref());
        let error_message = format!("{} not found", asked.map_or("", String::as_str));
        answer.error_response = Some(Refusal { error_code: NOT_FOUND, error_message });
    }
    answer.original_request = Some(ask);
    answer
}

/// The encoded descriptor of [`FILE`], when `ask` names it or one of its symbols.
fn described(ask: &Ask) -> Option<Vec<u8>> {
    let symbol = ask.file_containing_symbol.as_deref().is_some_and(|symbol| symbol.starts_with("demo.v1."));
    let named = ask.file_by_filename.as_deref() == Some(FILE);
    (symbol || named).then(descriptor).flatten()
}

/// [`PROTO`], compiled.
fn descriptor() -> Option<Vec<u8>> {
    let mut compiler = Compiler::with_file_resolver(Greeter);
    let _ = compiler.open_file(FILE).ok()?;
    compiler.file_descriptor_set().file.first().map(Message::encode_to_vec)
}

/// Resolves [`FILE`] alone.
struct Greeter;

impl FileResolver for Greeter {
    fn open_file(&self, name: &str) -> Result<File, protox::Error> {
        if name == FILE { File::from_source(name, PROTO) } else { Err(protox::Error::file_not_found(name)) }
    }
}

#[cfg(test)]
#[path = "grpc_reflection_tests.rs"]
mod tests;
