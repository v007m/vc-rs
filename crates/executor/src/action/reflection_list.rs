//! The descriptors of every service a server lists through gRPC reflection (D841): what
//! `vc import grpc grpc://host:port` drafts from.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use http::header::{CONTENT_TYPE, TE};
use http::{HeaderValue, Method, Uri};
use prost::Message;
use vc_interfaces::{SendContext, Transport};
use vc_model::{Failure, RenderedRequest};

use super::grpc::grpc_uri;
use super::reflection::{Ask, VERSIONS, asked, files, mismatch, pooled, reflection_uri, replies, sent, unsupported};
use crate::{Call, HostLimits, Pipeline, PipelineParts};

/// The limit on each ask.
const ASK_TIMEOUT: Duration = Duration::from_secs(30);

/// The services of the server's own reflection, which are not drafted.
const REFLECTION: &str = "grpc.reflection.";

/// A `ListServiceResponse`.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct ListServiceResponse {
    #[prost(message, repeated, tag = "1")]
    service: Vec<ServiceResponse>,
}

#[derive(Clone, PartialEq, Eq, Message)]
struct ServiceResponse {
    #[prost(string, tag = "1")]
    name: String,
}

/// The encoded `FileDescriptorSet` of every service the gRPC server at `url` lists.
///
/// It asks through reflection, `grpc.reflection.v1` else `v1alpha`, and gets every file the
/// services import; the server's reflection services are left out.
///
/// # Errors
///
/// V5136 when the server has no reflection service, V5135 when its answers do not read or
/// load, and the transport's failure when an ask was not answered.
pub async fn reflected_descriptors(transport: Arc<dyn Transport>, url: &str) -> Result<Vec<u8>, Failure> {
    let uri = url.parse::<Uri>().map_err(|error| Failure::new(format!("the server URL does not parse: {error}")))?;
    let base = asking(grpc_uri(uri)?);
    let pipeline = crate::pipeline(PipelineParts::new(transport, HostLimits::spawn(1)));
    let prefix = base.request.uri.path().trim_end_matches('/').to_owned();
    for version in VERSIONS {
        let mut ask = base.clone();
        ask.request.uri = reflection_uri(&base.request.uri, &prefix, version)?;
        if let Some(services) = listed(&pipeline, ask.clone()).await? {
            return described(&pipeline, ask, &services).await;
        }
    }
    Err(unsupported(&base.request.uri, "import its `.proto` instead"))
}

/// A reflection call to the server `uri`, with no body yet.
fn asking(uri: Uri) -> Call {
    let mut request = RenderedRequest::new(Method::POST, uri);
    drop(request.headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/grpc")));
    drop(request.headers.insert(TE, HeaderValue::from_static("trailers")));
    Call { request, timeout: ASK_TIMEOUT, ctx: SendContext::default() }
}

/// The services the reflection service `ask` goes to lists, but its own; `None` when the server
/// has no such reflection service.
async fn listed(pipeline: &Pipeline, mut ask: Call) -> Result<Option<Vec<String>>, Failure> {
    ask.request.body = asked(vec![Ask::ListServices])?;
    let Some(replies) = replies(&sent(pipeline, ask).await?)? else { return Ok(None) };
    let mut services = Vec::new();
    for reply in replies {
        if let Some(error) = reply.error_response {
            let why = error.error_message;
            return Err(mismatch(format!("the server's reflection could not list its services: {why}")));
        }
        let listed = reply.list_services_response.unwrap_or_default().service;
        services.extend(listed.into_iter().map(|service| service.name).filter(|name| !name.starts_with(REFLECTION)));
    }
    Ok(Some(services))
}

/// The encoded descriptors of `services` and every file they import.
async fn described(pipeline: &Pipeline, ask: Call, services: &[String]) -> Result<Vec<u8>, Failure> {
    let mut all = BTreeMap::new();
    for service in services {
        let Some(sent) = files(pipeline, ask.clone(), service).await? else {
            return Err(mismatch(format!("the server's reflection listed `{service}` but would not describe it")));
        };
        all.extend(sent.into_iter().map(|file| (file.name().to_owned(), file)));
    }
    Ok(pooled(all.into_values().collect(), "its services")?.encode_to_vec())
}

#[cfg(test)]
#[path = "reflection_list_tests.rs"]
mod tests;
