//! The runtime of a `jsonrpc` api (D1143): a JSON `POST` of the JSON-RPC 2.0 envelope `{jsonrpc,
//! method, params, id}`, its `id` counted per run. The response stays the HTTP one; an answer's
//! `error` member is its error, and a 2xx answer that is not JSON-RPC fails the call (V5139,
//! D1144).

use http::HeaderValue;
use http::header::ACCEPT;
use serde_json::{Map, Value};
use vc_diagnostics::Code;
use vc_model::{Action, ActionId, Api, Exchange, Failure, JsonrpcBody, Protocol, RenderedRequest};

use super::protocol::ProtocolRuntime;
use super::request;
use crate::Render;

/// The JSON-RPC version every request and answer names.
const VERSION: &str = "2.0";

/// `jsonrpc`: the request [`request::rendered`] builds, with `accept: application/json` unless a
/// level writes `accept`; a null that removes it wins.
#[derive(Debug)]
pub struct JsonrpcRuntime;

impl ProtocolRuntime for JsonrpcRuntime {
    fn protocol(&self) -> Protocol {
        Protocol::Jsonrpc
    }

    fn request(&self, render: &Render<'_>, api: &Api, call: (ActionId, &Action)) -> Result<RenderedRequest, Failure> {
        let mut request = request::rendered(render, api, call)?;
        if !request::mentions(render, (api, call.1), &ACCEPT) {
            drop(request.headers.insert(ACCEPT, HeaderValue::from_static(request::JSON)));
        }
        Ok(request)
    }

    fn response(&self, exchange: &Exchange) -> Value {
        request::received(exchange)
    }

    /// The answer's `error`, as its one error. A 2xx body that is not a JSON-RPC 2.0 answer is
    /// V5139; any other status is left to the status check.
    fn errors(&self, response: &Value) -> Result<Vec<Value>, Failure> {
        let status = response.get("status").and_then(Value::as_u64).unwrap_or_default();
        match read(response.get("body")) {
            Ok(error) => Ok(error.into_iter().collect()),
            Err(_) if !(200..300).contains(&status) => Ok(Vec::new()),
            Err(what) => {
                Err(Failure::new(format!("The answer is not a JSON-RPC answer: {what}"))
                    .with_code(Code::V5139.to_string()))
            }
        }
    }
}

/// The `error` of a JSON-RPC answer `body`, if it has one; an `error: null` is none.
fn read(body: Option<&Value>) -> Result<Option<Value>, &'static str> {
    let Some(answer) = body.and_then(Value::as_object) else {
        return Err("the body is not a JSON object");
    };
    if answer.get("jsonrpc").and_then(Value::as_str) != Some(VERSION) {
        return Err("the body has no `jsonrpc: \"2.0\"`");
    }
    match (answer.get("result"), answer.get("error").filter(|error| !error.is_null())) {
        (_, Some(error)) if error.is_object() => Ok(Some(error.clone())),
        (_, Some(_)) => Err("its `error` is not an object"),
        (Some(_), None) => Ok(None),
        (None, None) => Err("the body has neither a `result` nor an `error`"),
    }
}

/// `params` as JSON-RPC 2.0 allows them, an object or a list; anything else fails the call
/// before it is sent (V5111, D1143).
pub fn params(params: Value) -> Result<Value, Failure> {
    if params.is_object() || params.is_array() {
        return Ok(params);
    }
    Err(Failure::new("`jsonrpc.params` is neither a map nor a list").with_code(Code::V5111.to_string()))
}

/// The JSON a `jsonrpc` api sends: the envelope with its method as written, the rendered `params`
/// when it sets them, and the request's `id`.
pub fn payload(body: &JsonrpcBody, params: Option<Value>, id: u64) -> Value {
    let mut payload = Map::new();
    drop(payload.insert("jsonrpc".to_owned(), Value::String(VERSION.to_owned())));
    drop(payload.insert("method".to_owned(), Value::String(body.method.clone())));
    if let Some(params) = params {
        drop(payload.insert("params".to_owned(), params));
    }
    drop(payload.insert("id".to_owned(), Value::from(id)));
    Value::Object(payload)
}

#[cfg(test)]
#[path = "jsonrpc_tests.rs"]
mod tests;
