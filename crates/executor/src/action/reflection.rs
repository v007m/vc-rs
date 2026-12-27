//! gRPC server reflection (D782, D836, D837): the descriptors of a `reflection: true` api's service,
//! asked of the server through `grpc.reflection.v1`, else `v1alpha`, once per service per server
//! per run (D1761).
//! The messages are written by hand, with only the fields vc asks and reads. `vc import grpc`
//! lists a server's services through the same service (see `reflection_list`).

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
use vc_model::{Action, Api, Exchange, Failure, GrpcCall, RenderedRequest, grpc_code_name};

use super::call::{CallExecutor, Rewritten, called, timeout};
use super::grpc::grpc_uri;
use super::reflection_list::ListServiceResponse;
use super::{ActionRequest, auth, descriptors, grpc_wire, request};
use crate::{Call, Pipeline, Render};

/// The reflection services asked, newest first.
pub(super) const VERSIONS: [&str; 2] = ["v1", "v1alpha"];

/// The most rounds of asks for the files the answers import.
const ROUNDS: usize = 8;

/// gRPC's `UNIMPLEMENTED`, which an HTTP 404 also maps to.
const UNIMPLEMENTED: u8 = 12;

/// A `ServerReflectionRequest`. Its `message_request` oneof is written as the three optional
/// fields vc sets, one at a time, which is the same on the wire.
#[derive(Clone, PartialEq, Eq, Message)]
pub(super) struct ReflectionRequest {
    #[prost(string, optional, tag = "3")]
    pub(super) file_by_filename: Option<String>,
    #[prost(string, optional, tag = "4")]
    pub(super) file_containing_symbol: Option<String>,
    #[prost(string, optional, tag = "7")]
    pub(super) list_services: Option<String>,
}

/// What a reflection request asks for.
pub(super) enum Ask {
    FileByFilename(String),
    FileContainingSymbol(String),
    ListServices,
}

/// A `ServerReflectionResponse`, with the three members of its `message_response` oneof vc reads.
#[derive(Clone, PartialEq, Eq, Message)]
#[expect(clippy::struct_field_names, reason = "the field names of the reflection proto")]
pub(super) struct ReflectionResponse {
    #[prost(message, optional, tag = "4")]
    pub(super) file_descriptor_response: Option<FileDescriptorResponse>,
    #[prost(message, optional, tag = "6")]
    pub(super) list_services_response: Option<ListServiceResponse>,
    #[prost(message, optional, tag = "7")]
    pub(super) error_response: Option<ErrorResponse>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub(super) struct FileDescriptorResponse {
    #[prost(bytes = "vec", repeated, tag = "1")]
    pub(super) file_descriptor_proto: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub(super) struct ErrorResponse {
    #[prost(int32, tag = "1")]
    pub(super) error_code: i32,
    #[prost(string, tag = "2")]
    pub(super) error_message: String,
}

impl CallExecutor {
    /// Asks the server `request`'s call goes to for the descriptors of its api when it sets
    /// `reflection: true` and the run has not got them from that server yet (D1761). Concurrent
    /// calls to one server wait for one ask; a failed ask is not kept, so a later call asks again.
    /// The call's URL is rendered once, here, with `rewritten`'s answers and fake values, and
    /// kept in it with the values the render drew: the call binds and sends to it (D1770, D1771).
    /// Only the URL is rendered to find the server's slot; the ask's headers, body and auth are
    /// rendered only when the slot holds no descriptors, from a render that reads the kept URL's
    /// draws and keeps none of its own (D1806). Nothing is kept for an api that does not reflect.
    ///
    /// # Errors
    ///
    /// V5136 when the server has no reflection service, V5135 when its answer has no such
    /// service or does not load, and the transport's failure when the ask was not answered.
    pub(super) async fn reflected(&self, request: &ActionRequest, rewritten: &mut Rewritten) -> Result<(), Failure> {
        let Some(action) = request.cx.action(request.action) else { return Ok(()) };
        let Some(api) = called(&request.cx.program, action) else { return Ok(()) };
        let Some(call) = api.grpc.as_ref().filter(|call| call.proto.is_none()) else { return Ok(()) };
        let render = rewritten.render(request)?;
        let url = request::uri(&render, api, action)?;
        let server = request.cx.descriptors().server(api, &url);
        rewritten.keep(render, url.clone());
        let Some(servers) = request.cx.descriptors().reflected(&call.service) else { return Ok(()) };
        if servers.get(&server).is_some() {
            return Ok(());
        }
        let (pipeline, asking) = self.asking((request, &mut rewritten.render(request)?), (api, action, &url))?;
        servers.get_or_ask(&server, || reflect(&pipeline, asking.clone(), call)).await?;
        Ok(())
    }

    /// The pipeline the ask goes through, with the api's auth but not its hooks, and the call
    /// whose headers it starts from, rendered by `render` and sent to `url`, the call's own.
    fn asking(
        &self,
        (request, render): (&ActionRequest, &mut Render<'_>),
        (api, action, url): (&Api, &Action, &Uri),
    ) -> Result<(Pipeline, Call), Failure> {
        let mut rendered = request::rendered(render, api, (request.action, action))?;
        rendered.uri = grpc_uri(url.clone())?;
        drop(rendered.headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/grpc")));
        drop(rendered.headers.insert(TE, HeaderValue::from_static("trailers")));
        let client_cert = auth::cert_choice(&request.cx.program, request.cx.client_certs(), (api, action))?;
        let prepared = auth::prepare(&request.cx, render, (api, action))?;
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
    Err(unsupported(&base.request.uri, "name the `.proto` with `proto:` instead"))
}

/// V5136: the server `uri` goes to has no reflection service; `instead` says what to do.
pub(super) fn unsupported(uri: &Uri, instead: &str) -> Failure {
    let host = uri.host().unwrap_or_default();
    let server = uri.port().map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"));
    let why = format!(
        "the server {server} does not support gRPC reflection (neither `grpc.reflection.v1` nor `v1alpha`); {instead}"
    );
    Failure::new(why).with_code(Code::V5136.to_string())
}

/// The files the reflection service `asking` goes to sends for `service` and what they import;
/// `None` when the server has no such reflection service.
pub(super) async fn files(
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
        asks = missing(&files);
        if asks.is_empty() && !files.is_empty() {
            return Ok(Some(files.into_values().collect()));
        }
        if files.len() == before {
            return Err(mismatch(format!("the server's reflection sent none of the files `{service}` needs")));
        }
    }
    Err(mismatch(format!("the server had not sent every file `{service}` imports after {ROUNDS} asks")))
}

/// The URL of the reflection service `version` on the server `rpc` (an rpc's URL) is on: its
/// path's `/<service>/<rpc>` replaced, any prefix before it kept.
fn at(rpc: &Uri, call: &GrpcCall, version: &str) -> Result<Uri, Failure> {
    reflection_uri(rpc, descriptors::prefix(rpc, call), version)
}

/// The URL the call `action` makes to `api` goes to, before any hook, when `api` reflects its
/// rpc: it names the server whose descriptors the call reads (D1761). `pinned`, the one the call
/// rendered when it asked, when it did, so the URL is rendered once a call (D1770); a call whose
/// asking pipes are collected before it asks renders its own. `None` for any other api.
///
/// # Errors
///
/// The URL does not render.
pub(super) fn url(
    render: &Render<'_>,
    (api, action): (&Api, &Action),
    pinned: Option<&Uri>,
) -> Result<Option<Uri>, Failure> {
    let reflects = api.grpc.as_ref().is_some_and(|call| call.proto.is_none());
    if !reflects {
        return Ok(None);
    }
    pinned.map_or_else(|| request::uri(render, api, action).map(Some), |url| Ok(Some(url.clone())))
}

/// `request` sent to `url`, when the call has one from [`url`], as the gRPC URL (D1770).
///
/// # Errors
///
/// The gRPC URL does not build.
pub(super) fn sent_to(mut request: RenderedRequest, url: Option<&Uri>) -> Result<RenderedRequest, Failure> {
    if let Some(url) = url {
        request.uri = grpc_uri(url.clone())?;
    }
    Ok(request)
}

/// The URL of the reflection service `version` on the server `uri` is on, under the path `prefix`.
pub(super) fn reflection_uri(uri: &Uri, prefix: &str, version: &str) -> Result<Uri, Failure> {
    let path = format!("{prefix}/grpc.reflection.{version}.ServerReflection/ServerReflectionInfo");
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = Some(PathAndQuery::try_from(path).map_err(|error| Failure::new(error.to_string()))?);
    Uri::from_parts(parts).map_err(|error| Failure::new(format!("the reflection URL does not build: {error}")))
}

/// A body asking `asks`, one framed request each.
pub(super) fn asked(asks: Vec<Ask>) -> Result<Bytes, Failure> {
    let mut body = Vec::new();
    for ask in asks {
        let request = match ask {
            Ask::FileByFilename(file) => {
                ReflectionRequest { file_by_filename: Some(file), ..ReflectionRequest::default() }
            }
            Ask::FileContainingSymbol(symbol) => {
                ReflectionRequest { file_containing_symbol: Some(symbol), ..ReflectionRequest::default() }
            }
            Ask::ListServices => {
                ReflectionRequest { list_services: Some(String::new()), ..ReflectionRequest::default() }
            }
        };
        body.extend(grpc_wire::framed(&request.encode_to_vec()).map_err(Failure::new)?);
    }
    Ok(Bytes::from(body))
}

pub(super) async fn sent(pipeline: &Pipeline, call: Call) -> Result<Exchange, Failure> {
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
    let Some(replies) = replies(exchange)? else { return Ok(None) };
    let mut files = Vec::new();
    for reply in replies {
        if let Some(error) = reply.error_response {
            let why = error.error_message;
            return Err(mismatch(format!("the server's reflection could not describe `{service}`: {why}")));
        }
        files.extend(decoded(&reply.file_descriptor_response.unwrap_or_default())?);
    }
    Ok(Some(files))
}

/// The answers `exchange` sent; `None` when its status is UNIMPLEMENTED.
///
/// # Errors
///
/// Another status, or a body that does not read (V5135).
pub(super) fn replies(exchange: &Exchange) -> Result<Option<Vec<ReflectionResponse>>, Failure> {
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
    let decode = |frame| ReflectionResponse::decode(frame).map_err(|error| mismatch(error.to_string()));
    frames.into_iter().map(decode).collect::<Result<_, _>>().map(Some)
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

pub(super) fn pooled(files: Vec<FileDescriptorProto>, service: &str) -> Result<DescriptorPool, Failure> {
    let mut pool = DescriptorPool::new();
    let why = |error| mismatch(format!("the descriptors the server reflected for `{service}` do not load: {error}"));
    pool.add_file_descriptor_protos(files).map_err(why)?;
    Ok(pool)
}

pub(super) fn mismatch(why: String) -> Failure {
    Failure::new(why).with_code(Code::V5135.to_string())
}

#[cfg(test)]
#[path = "reflection_tests.rs"]
mod tests;
