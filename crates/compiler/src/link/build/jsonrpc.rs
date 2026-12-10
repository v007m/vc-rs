//! The compile rules of a `jsonrpc` api (D1143): it sends `POST` with the `method` and `params`
//! of its `jsonrpc` block, to its own `path`, else its file's `jsonrpc.path`, else `/`.

use vc_model::{BodySpec, JsonrpcBody, Method, Part, Protocol, Template};
use vc_parser::Node;

use super::protocol::ProtocolRules;
use super::read;
use crate::link::data::Data;
use crate::link::project::{self, Source};

/// The api's and its file's block.
const BLOCK: &str = "jsonrpc";

/// The `path` of a `jsonrpc` api when neither it nor its file's `jsonrpc.path` sets one.
const DEFAULT_PATH: &str = "/";

/// The block's keys that are templates: the `method` is sent as written.
const TEMPLATED: &[&str] = &["params"];

/// `jsonrpc`: always `POST`; the method is read as written, never as a template.
pub struct JsonrpcRules;

impl ProtocolRules for JsonrpcRules {
    fn protocol(&self) -> Protocol {
        Protocol::Jsonrpc
    }

    fn method(&self, _: &Node) -> Method {
        Method::Post
    }

    fn body(&self, (source, _): (&Source<'_>, &Data<'_>), api: &Node) -> BodySpec {
        let Some(block) = api.get(BLOCK) else { return BodySpec::None };
        let Some(method) = project::text(block, "method") else { return BodySpec::None };
        let params = block.get("params").and_then(|params| read::value(source, params));
        BodySpec::Jsonrpc(JsonrpcBody { method: method.to_owned(), params })
    }

    fn path(&self, source: &Source<'_>, api: &Node) -> Option<Template> {
        let filed = source.root.get(BLOCK).and_then(|jsonrpc| jsonrpc.get("path"));
        let written = api.get("path").or(filed).and_then(|path| read::template(source, path));
        Some(written.unwrap_or_else(|| Template { parts: vec![Part::Literal(DEFAULT_PATH.to_owned())] }))
    }

    fn templated_body_keys(&self) -> Option<&'static [&'static str]> {
        Some(TEMPLATED)
    }
}

#[cfg(test)]
#[path = "jsonrpc_tests.rs"]
mod tests;
