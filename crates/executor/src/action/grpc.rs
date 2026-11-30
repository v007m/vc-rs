//! The runtime of a `grpc` api (D780): its call is framed and sent over HTTP/2 with the rpc's
//! descriptors. Until that lands, a call fails with a message rather than sending JSON.

use serde_json::Value;
use vc_model::{Action, ActionId, Api, Exchange, Failure, Protocol, RenderedRequest};

use super::protocol::ProtocolRuntime;
use super::request;
use crate::Render;

/// `grpc`: the rpc's request, encoded by the descriptors the compile read.
#[derive(Debug)]
pub struct GrpcRuntime;

impl ProtocolRuntime for GrpcRuntime {
    fn protocol(&self) -> Protocol {
        Protocol::Grpc
    }

    fn request(&self, _: &Render<'_>, api: &Api, _: (ActionId, &Action)) -> Result<RenderedRequest, Failure> {
        let path = api.grpc.as_ref().map_or_else(String::new, vc_model::GrpcCall::path);
        Err(Failure::new(format!("gRPC calls are not sent yet ({path})")))
    }

    fn response(&self, exchange: &Exchange) -> Value {
        request::received(exchange)
    }
}

#[cfg(test)]
#[path = "grpc_tests.rs"]
mod tests;
