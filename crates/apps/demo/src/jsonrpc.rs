//! `POST /rpc` (D1140): JSON-RPC 2.0 over the users store of [`crate::users`], with the methods
//! `users.get`, `users.list` and `users.create` of [`crate::calls`]. It answers as the spec says:
//! a batch in request order, nothing for a notification (`204` when nothing is left to answer),
//! and every error in the body of a `200`, coded `-32700` (not JSON), `-32600` (not a request),
//! `-32601` (no such method), `-32602` (params it cannot take) or `-32001` (no such user).

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Map, Value, json};

use crate::calls::{self, Call, Fault};
use crate::users::Users;

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
/// The demo's own code, from the range the spec leaves to servers.
const NO_SUCH_USER: i64 = -32001;

/// The methods, by name.
const METHODS: [(&str, Call); 3] =
    [("users.get", Call::Get), ("users.list", Call::List), ("users.create", Call::Create)];

/// The route, over the store `/users` uses too.
pub fn routes(users: Users) -> Router {
    Router::new().route("/rpc", post(serve)).with_state(users)
}

async fn serve(State(users): State<Users>, body: Bytes) -> Response {
    let answer = match serde_json::from_slice::<Value>(&body) {
        Err(_) => Some(failed(Value::Null, error(PARSE_ERROR, "Parse error", None))),
        Ok(Value::Array(batch)) => run_batch(&users, batch).await,
        Ok(single) => run(&users, single).await,
    };
    answer.map_or_else(|| StatusCode::NO_CONTENT.into_response(), |answer| Json(answer).into_response())
}

/// The answers to a batch's requests, in order; none when all of them were notifications.
async fn run_batch(users: &Users, batch: Vec<Value>) -> Option<Value> {
    if batch.is_empty() {
        return Some(invalid_request(Value::Null));
    }
    let mut answers = Vec::new();
    for request in batch {
        answers.extend(run(users, request).await);
    }
    (!answers.is_empty()).then_some(Value::Array(answers))
}

/// The answer to one request; none for a notification, which still runs.
async fn run(users: &Users, request: Value) -> Option<Value> {
    let request = match Request::read(request) {
        Ok(request) => request,
        Err(id) => return Some(invalid_request(id)),
    };
    let outcome = dispatch(users, &request.method, request.params).await;
    let id = request.id?;
    Some(match outcome {
        Ok(result) => json!({"jsonrpc": "2.0", "result": result, "id": id}),
        Err(error) => failed(id, error),
    })
}

/// A valid request object; `id` is none for a notification.
struct Request {
    id: Option<Value>,
    method: String,
    params: Option<Value>,
}

impl Request {
    /// The request `value` is, or the ID to answer its `-32600` with: its own when that is a
    /// valid one, else `null`.
    fn read(value: Value) -> Result<Self, Value> {
        let Value::Object(mut object) = value else {
            return Err(Value::Null);
        };
        let id = object.remove("id");
        let answer_to = id.clone().filter(is_id).unwrap_or(Value::Null);
        if !id.as_ref().is_none_or(is_id) || !is_request(&object) {
            return Err(answer_to);
        }
        let Some(Value::String(method)) = object.remove("method") else {
            return Err(answer_to);
        };
        Ok(Self { id, method, params: object.remove("params") })
    }
}

/// An ID is text, a number or `null`.
const fn is_id(id: &Value) -> bool {
    matches!(id, Value::String(_) | Value::Number(_) | Value::Null)
}

/// The request says `jsonrpc: "2.0"`, and its `params`, when given, are an object or an array.
fn is_request(object: &Map<String, Value>) -> bool {
    let structured = |params: &Value| params.is_object() || params.is_array();
    object.get("jsonrpc").is_some_and(|version| version == "2.0") && object.get("params").is_none_or(structured)
}

/// The result of `method` with `params`, or the error object it answers.
async fn dispatch(users: &Users, method: &str, params: Option<Value>) -> Result<Value, Value> {
    let Some((_, call)) = METHODS.iter().find(|(name, _)| *name == method) else {
        return Err(error(METHOD_NOT_FOUND, "Method not found", Some(json!({"method": method}))));
    };
    calls::run(users, *call, params).await.map_err(|fault| match fault {
        Fault::Invalid(reason) => error(INVALID_PARAMS, "Invalid params", Some(json!({"reason": reason}))),
        Fault::Missing(id) => error(NO_SUCH_USER, "No such user", Some(json!({"id": id}))),
    })
}

/// An error object; `data` is left out when there is none.
fn error(code: i64, message: &str, data: Option<Value>) -> Value {
    let mut error = json!({"code": code, "message": message});
    if let Some(data) = data {
        error["data"] = data;
    }
    error
}

/// The answer to request `id` with `error`.
fn failed(id: Value, error: Value) -> Value {
    let mut answer = json!({"jsonrpc": "2.0"});
    answer["error"] = error;
    answer["id"] = id;
    answer
}

fn invalid_request(id: Value) -> Value {
    failed(id, error(INVALID_REQUEST, "Invalid Request", None))
}

#[cfg(test)]
#[path = "jsonrpc_tests.rs"]
mod tests;
