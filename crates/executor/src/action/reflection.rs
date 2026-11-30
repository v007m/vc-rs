//! gRPC server reflection (D782, D836, D837): the descriptors of a `reflection: true` api's service,
//! asked of the server through `grpc.reflection.v1`, else `v1alpha`, once per service per run.
//! The messages are written by hand, with only the fields vc asks and reads.

use std::collections::{BTreeMap, BTreeSet};

use bytes::Bytes;
use http::header::{CONTENT_TYPE, TE};
use http::uri::PathAndQuery;
use http::{HeaderValue, Uri};
use prost::Message;
use prost_reflect::DescriptorPool;
use prost_reflect::prost_types::FileDescriptorProto;
use tower::ServiceExt;
use vc_diagnostics::Code;
use vc_interfaces::SendContext;
use vc_model::{Action, Api, Exchange, Failure, GrpcCall, grpc_code_name};

use super::call::{CallExecutor, called, timeout};
use super::grpc::grpc_uri;
use super::{ActionRequest, auth, grpc_wire, request};
use crate::{Call, Pipeline, Render};

/// The reflection services asked, newest first.
const VERSIONS: [&str; 2] = ["v1", "v1alpha"];

/// The most rounds of asks for the files the answers import.
const ROUNDS: usize = 8;

/// gRPC's `UNIMPLEMENTED`, which an HTTP 404 also maps to.
const UNIMPLEMENTED: u8 = 12;

/// A `ServerReflectionRequest`. Its `message_request` oneof is written as the two optional
/// fields vc sets, one at a time, which is the same on the wire.
#[derive(Clone, PartialEq, Eq, Message)]
struct ReflectionRequest {
    #[prost(string, optional, tag = "3")]
    file_by_filename: Option<String>,
    #[prost(string, optional, tag = "4")]
    file_containing_symbol: Option<String>,
}

/// What a reflection request asks for.
enum Ask {
    FileByFilename(String),
    FileContainingSymbol(String),
}

/// A `ServerReflectionResponse`, with the two members of its `message_response` oneof vc reads.
#[derive(Clone, PartialEq, Eq, Message)]
struct ReflectionResponse {
    #[prost(message, optional, tag = "4")]
    file_descriptor_response: Option<FileDescriptorResponse>,
    #[prost(message, optional, tag = "7")]
    error_response: Option<ErrorResponse>,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct FileDescriptorResponse {
    #[prost(bytes = "vec", repeated, tag = "1")]
    file_descriptor_proto: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct ErrorResponse {
    #[prost(int32, tag = "1")]
    error_code: i32,
    #[prost(string, tag = "2")]
    error_message: String,
}

impl CallExecutor {
    /// Asks the server for the descriptors of `request`'s api when it sets `reflection: true`
    /// and the run has not got them yet. Concurrent calls wait for one ask; a failed ask is
    /// not kept, so a later call asks again.
    ///
    /// # Errors
    ///
    /// V5136 when the server has no reflection service, V5135 when its answer has no such
    /// service or does not load, and the transport's failure when the ask was not answered.
    pub(super) async fn reflected(&self, request: &ActionRequest) -> Result<(), Failure> {
        let Some(action) = request.cx.action(request.action) else { return Ok(()) };
        let Some(api) = called(&request.cx.program, action) else { return Ok(()) };
        let Some(call) = api.grpc.as_ref().filter(|call| call.proto.is_none()) else { return Ok(()) };
        let Some(slot) = request.cx.descriptors().slot(&call.service) else { return Ok(()) };
        let ask = || async {
            let (pipeline, asking) = self.asking(request, (api, action))?;
            reflect(&pipeline, asking, call).await
        };
        slot.get_or_try_init(ask).await.map(drop)
    }

    /// The pipeline the ask goes through, with the api's auth but not its hooks, and the call
    /// whose URL and headers it starts from.
    fn asking(&self, request: &ActionRequest, (api, action): (&Api, &Action)) -> Result<(Pipeline, Call), Failure> {
        let mut render = Render::new(request).map_err(request::failed)?;
        let mut rendered = request::rendered(&render, api, (request.action, action))?;
        rendered.uri = grpc_uri(rendered.uri)?;
        drop(rendered.headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/grpc")));
        drop(rendered.headers.insert(TE, HeaderValue::from_static("trailers")));
        let client_cert = auth::cert_choice(&request.cx.program, request.cx.client_certs(), (api, action))?;
        let prepared = auth::prepare(request, &mut render, (api, action))?;
        let parts = auth::added(self.parts.clone(), &request.cx, prepared);
        let ctx = SendContext { client_cert, ..SendContext::default() };
        let call = Call { request: rendered, timeout: timeout(render.program(), api, action), ctx };
        Ok((crate::pipeline(parts), call))
    }
}

/// The descriptors the server `base` goes to reflects for `call`'s service, and every file they
/// import.
async fn reflect(pipeline: &Pipeline, base: Call, call: &GrpcCall) -> Result<DescriptorPool, Failure> {
    for version in VERSIONS {
        let mut asking = base.clone();
        asking.request.uri = at(&base.request.uri, call, version)?;
        if let Some(files) = files(pipeline, asking, &call.service).await? {
            return pooled(files, &call.service);
        }
    }
    let server = base.request.uri.authority().map_or_else(String::new, ToString::to_string);
    let why = format!(
        "the server {server} does not support gRPC reflection (neither `grpc.reflection.v1` nor `v1alpha`); \
         name the `.proto` with `proto:` instead"
    );
    Err(Failure::new(why).with_code(Code::V5136.to_string()))
}

/// The files the reflection service `asking` goes to sends for `service` and what they import;
/// `None` when the server has no such reflection service.
async fn files(
    pipeline: &Pipeline,
    mut asking: Call,
    service: &str,
) -> Result<Option<Vec<FileDescriptorProto>>, Failure> {
    let mut files = BTreeMap::new();
    let mut asks = vec![Ask::FileContainingSymbol(service.to_owned())];
    for _ in 0..ROUNDS {
        asking.request.body = asked(asks)?;
        let Some(sent) = told(&sent(pipeline, asking.clone()).await?, service)? else { return Ok(None) };
        let before = files.len();
        files.extend(sent.into_iter().map(|file| (file.name().to_owned(), file)));
        if files.len() == before {
            return Err(mismatch(format!("the server's reflection sent none of the files {service} needs")));
        }
        asks = missing(&files);
        if asks.is_empty() {
            return Ok(Some(files.into_values().collect()));
        }
    }
    Err(mismatch(format!("the server had not sent every file {service} imports after {ROUNDS} asks")))
}

/// The URL of the reflection service `version` on the server `rpc` (an rpc's URL) is on: its
/// path's `/<service>/<rpc>` replaced, any prefix before it kept.
fn at(rpc: &Uri, call: &GrpcCall, version: &str) -> Result<Uri, Failure> {
    let prefix = rpc.path().strip_suffix(&call.path()).unwrap_or_default();
    let path = format!("{prefix}/grpc.reflection.{version}.ServerReflection/ServerReflectionInfo");
    let mut parts = rpc.clone().into_parts();
    parts.path_and_query = Some(PathAndQuery::try_from(path).map_err(|error| Failure::new(error.to_string()))?);
    Uri::from_parts(parts).map_err(|error| Failure::new(format!("the reflection URL does not build: {error}")))
}

/// A body asking `asks`, one framed request each.
fn asked(asks: Vec<Ask>) -> Result<Bytes, Failure> {
    let mut body = Vec::new();
    for ask in asks {
        let request = match ask {
            Ask::FileByFilename(file) => {
                ReflectionRequest { file_by_filename: Some(file), ..ReflectionRequest::default() }
            }
            Ask::FileContainingSymbol(symbol) => {
                ReflectionRequest { file_containing_symbol: Some(symbol), ..ReflectionRequest::default() }
            }
        };
        body.extend(grpc_wire::framed(&request.encode_to_vec()).map_err(Failure::new)?);
    }
    Ok(Bytes::from(body))
}

async fn sent(pipeline: &Pipeline, call: Call) -> Result<Exchange, Failure> {
    let delivery = match pipeline.clone().oneshot(call).await {
        Ok(delivery) => delivery,
        Err(never) => match never {},
    };
    delivery.result.map_err(|error| Failure::new(error.to_string()).with_code(error.code().to_string()))
}

/// The files `exchange` sent; `None` when its status is UNIMPLEMENTED.
///
/// # Errors
///
/// Another status, a body that does not read, or an error answer (V5135 for the last two).
fn told(exchange: &Exchange, service: &str) -> Result<Option<Vec<FileDescriptorProto>>, Failure> {
    match grpc_wire::status(exchange) {
        0 => {}
        UNIMPLEMENTED => return Ok(None),
        code => {
            let named = grpc_code_name(code).map_or_else(|| code.to_string(), str::to_owned);
            let message = grpc_wire::status_message(exchange);
            let said = if message.is_empty() { String::new() } else { format!(": {message}") };
            return Err(Failure::new(format!("the server's reflection answered {named}{said}")));
        }
    }
    let frames = grpc_wire::unframed(&exchange.response.body).map_err(mismatch)?;
    let mut files = Vec::new();
    for frame in frames {
        let reply = ReflectionResponse::decode(frame).map_err(|error| mismatch(error.to_string()))?;
        if let Some(error) = reply.error_response {
            let why = error.error_message;
            return Err(mismatch(format!("the server's reflection could not describe {service}: {why}")));
        }
        files.extend(decoded(&reply.file_descriptor_response.unwrap_or_default())?);
    }
    Ok(Some(files))
}

fn decoded(sent: &FileDescriptorResponse) -> Result<Vec<FileDescriptorProto>, Failure> {
    let file = |bytes: &Vec<u8>| FileDescriptorProto::decode(bytes.as_slice());
    sent.file_descriptor_proto.iter().map(file).collect::<Result<_, _>>().map_err(|error| mismatch(error.to_string()))
}

/// An ask for each file one of `files` imports that is not among them.
fn missing(files: &BTreeMap<String, FileDescriptorProto>) -> Vec<Ask> {
    let imports = files.values().flat_map(|file| &file.dependency);
    let missing: BTreeSet<_> = imports.filter(|import| !files.contains_key(*import)).collect();
    missing.into_iter().map(|import| Ask::FileByFilename(import.clone())).collect()
}

fn pooled(files: Vec<FileDescriptorProto>, service: &str) -> Result<DescriptorPool, Failure> {
    let mut pool = DescriptorPool::new();
    let why = |error| mismatch(format!("the descriptors the server reflected for {service} do not load: {error}"));
    pool.add_file_descriptor_protos(files).map_err(why)?;
    Ok(pool)
}

fn mismatch(why: String) -> Failure {
    Failure::new(why).with_code(Code::V5135.to_string())
}

#[cfg(test)]
#[path = "reflection_tests.rs"]
mod tests;
