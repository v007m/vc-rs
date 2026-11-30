//! gRPC server reflection for the mock's `orders.v1.OrderService` (D839): `grpc.reflection.v1`,
//! read and answered by its own `.proto`, lists the services, answers the file of any `orders.v1`
//! symbol and the file `orders/v1/orders.proto`, and `NOT_FOUND` for anything else. Like a real
//! server, each answer names the host and echoes the request. There is no `v1alpha`; a client
//! falls back to it on its own.

use axum::body;
use axum::extract::Request;
use axum::response::Response;
use axum::{Router, routing};
use prost_reflect::{DescriptorPool, DynamicMessage, Value};
use protox::Compiler;
use protox::file::{File, FileResolver};

use super::grpc::{BODY_LIMIT, OK, PROTO, answer, framed, frames, headed};

/// The service's `.proto`, as a client that compiled it would ask for it.
const FILE: &str = "orders/v1/orders.proto";

/// The reflection service's own `.proto`.
const REFLECTION: (&str, &str) =
    ("grpc/reflection/v1/reflection.proto", include_str!("../../proto/grpc/reflection/v1/reflection.proto"));

/// The package every symbol of [`FILE`] is under.
const PACKAGE: &str = "orders.v1.";

/// The services `list_services` names.
const SERVICES: [&str; 2] = ["orders.v1.OrderService", "grpc.reflection.v1.ServerReflection"];

/// gRPC's `NOT_FOUND`, sent in an `ErrorResponse`.
const NOT_FOUND: i32 = 5;

/// `POST /grpc.reflection.v1.ServerReflection/ServerReflectionInfo`.
pub fn routes() -> Router {
    Router::new().route("/grpc.reflection.v1.ServerReflection/ServerReflectionInfo", routing::post(reflect))
}

/// One answer for each ask the client sent before it half-closed.
async fn reflect(request: Request) -> Response {
    let bytes = if headed(&request) { body::to_bytes(request.into_body(), BODY_LIMIT).await.ok() } else { None };
    let replies = compiled().zip(bytes).and_then(|(pool, bytes)| replies(&pool, &bytes));
    let Some(replies) = replies else {
        return answer(None, (13, "the request is not a run of framed reflection requests"));
    };
    answer(replies.iter().map(framed), OK)
}

/// The answer to each framed request in `bytes`; `None` when one does not decode.
fn replies(pool: &DescriptorPool, bytes: &[u8]) -> Option<Vec<DynamicMessage>> {
    let request = pool.get_message_by_name("grpc.reflection.v1.ServerReflectionRequest")?;
    let decode = |frame| DynamicMessage::decode(request.clone(), frame).ok();
    let asks = frames(bytes)?.into_iter().map(decode).collect::<Option<Vec<_>>>()?;
    asks.into_iter().map(|ask| answered(pool, ask)).collect()
}

/// The answer to `ask`, echoing it.
fn answered(pool: &DescriptorPool, ask: DynamicMessage) -> Option<DynamicMessage> {
    let (field, answer) = if text(&ask, "list_services").is_some() {
        ("list_services_response", listed(pool)?)
    } else if let Some(file) = found(pool, &ask) {
        ("file_descriptor_response", message(pool, "FileDescriptorResponse", vec![file_descriptors(file)])?)
    } else {
        ("error_response", not_found(pool, &ask)?)
    };
    let host = text(&ask, "host").unwrap_or_default();
    let fields = vec![
        ("valid_host", Value::String(host)),
        ("original_request", Value::Message(ask)),
        (field, Value::Message(answer)),
    ];
    message(pool, "ServerReflectionResponse", fields)
}

/// [`FILE`], encoded, when `ask` names it or one of its symbols.
fn found(pool: &DescriptorPool, ask: &DynamicMessage) -> Option<Vec<u8>> {
    let symbol = text(ask, "file_containing_symbol").filter(|symbol| symbol.starts_with(PACKAGE));
    let named = text(ask, "file_by_filename").filter(|name| name == FILE);
    symbol.or(named).and_then(|_| pool.get_file_by_name(FILE)).map(|file| file.encode_to_vec())
}

fn file_descriptors(file: Vec<u8>) -> (&'static str, Value) {
    ("file_descriptor_proto", Value::List(vec![Value::Bytes(file.into())]))
}

/// A `ListServiceResponse` naming [`SERVICES`].
fn listed(pool: &DescriptorPool) -> Option<DynamicMessage> {
    let service = |name: &str| message(pool, "ServiceResponse", vec![("name", Value::String(name.to_owned()))]);
    let services = SERVICES.into_iter().map(|name| service(name).map(Value::Message)).collect::<Option<_>>()?;
    message(pool, "ListServiceResponse", vec![("service", Value::List(services))])
}

/// An `ErrorResponse` saying what `ask` named was not found.
fn not_found(pool: &DescriptorPool, ask: &DynamicMessage) -> Option<DynamicMessage> {
    let asked = text(ask, "file_containing_symbol").or_else(|| text(ask, "file_by_filename")).unwrap_or_default();
    let fields =
        vec![("error_code", Value::I32(NOT_FOUND)), ("error_message", Value::String(format!("{asked} not found")))];
    message(pool, "ErrorResponse", fields)
}

/// The `grpc.reflection.v1` message `name` with `fields` set.
fn message(pool: &DescriptorPool, name: &str, fields: Vec<(&str, Value)>) -> Option<DynamicMessage> {
    let mut message = DynamicMessage::new(pool.get_message_by_name(&format!("grpc.reflection.v1.{name}"))?);
    for (field, value) in fields {
        message.try_set_field_by_name(field, value).ok()?;
    }
    Some(message)
}

/// The text field `name` of `message`, when it is set.
fn text(message: &DynamicMessage, name: &str) -> Option<String> {
    let value = message.has_field_by_name(name).then(|| message.get_field_by_name(name)).flatten()?;
    value.as_str().map(str::to_owned)
}

/// [`PROTO`] and the reflection `.proto`, compiled.
fn compiled() -> Option<DescriptorPool> {
    let mut compiler = Compiler::with_file_resolver(Sources);
    compiler.open_files([FILE, REFLECTION.0]).ok()?;
    Some(compiler.descriptor_pool())
}

/// Resolves [`FILE`] and the reflection `.proto`, and nothing else.
struct Sources;

impl FileResolver for Sources {
    fn open_file(&self, name: &str) -> Result<File, protox::Error> {
        match name {
            FILE => File::from_source(name, PROTO),
            _ if name == REFLECTION.0 => File::from_source(name, REFLECTION.1),
            _ => Err(protox::Error::file_not_found(name)),
        }
    }
}

#[cfg(test)]
#[path = "grpc_reflection_tests.rs"]
mod tests;
