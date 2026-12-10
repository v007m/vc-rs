//! `/trpc/{procedure}` (D1141): tRPC's HTTP shape (v10 and v11, no transformer, no batching) over
//! the users store of [`crate::users`], with the calls of [`crate::calls`]. The queries
//! `users.byId` and `users.list` are `GET`s with the input as URL-encoded JSON in `?input=`; the
//! mutation `users.create` is a `POST` with the input as its JSON body. A value answers `200`
//! `{"result":{"data":…}}`; an error answers `{"error":{"message","code","data":{"code",
//! "httpStatus","path"}}}` with that status: `404` `NOT_FOUND` for no such procedure or user, `400`
//! `BAD_REQUEST` for an input it cannot take, `405` `METHOD_NOT_SUPPORTED` for the wrong method.

use axum::body::{self, Body, Bytes};
use axum::extract::{Path, Query, Request, State};
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::calls::{self, Call, Fault};
use crate::scripted::{Params, Segment};
use crate::users::Users;

/// The largest body read as a mutation's input.
const BODY_LIMIT: usize = 1024 * 1024;

#[derive(Clone, Copy)]
enum Kind {
    Query,
    Mutation,
}

impl Kind {
    /// The method it is sent with, and its name in an error.
    const fn sent_as(self) -> (Method, &'static str) {
        match self {
            Self::Query => (Method::GET, "query"),
            Self::Mutation => (Method::POST, "mutation"),
        }
    }
}

struct Procedure {
    path: &'static str,
    kind: Kind,
    call: Call,
}

const PROCEDURES: [Procedure; 3] = [
    Procedure { path: "users.byId", kind: Kind::Query, call: Call::Get },
    Procedure { path: "users.list", kind: Kind::Query, call: Call::List },
    Procedure { path: "users.create", kind: Kind::Mutation, call: Call::Create },
];

/// A tRPC error code: its name, its JSON-RPC code and its HTTP status.
#[derive(Clone, Copy)]
struct Code {
    name: &'static str,
    rpc: i64,
    status: StatusCode,
}

const BAD_REQUEST: Code = Code { name: "BAD_REQUEST", rpc: -32600, status: StatusCode::BAD_REQUEST };
const NOT_FOUND: Code = Code { name: "NOT_FOUND", rpc: -32004, status: StatusCode::NOT_FOUND };
const METHOD_NOT_SUPPORTED: Code =
    Code { name: "METHOD_NOT_SUPPORTED", rpc: -32005, status: StatusCode::METHOD_NOT_ALLOWED };

/// The route, over the store `/users` uses too.
pub fn routes(users: Users) -> Router {
    Router::new().route("/trpc/{procedure}", any(serve)).with_state(users)
}

async fn serve(State(users): State<Users>, procedure: Segment, request: Request) -> Response {
    let path = procedure.map(|Path(path)| path).unwrap_or_default();
    match answer(&users, &path, request).await {
        Ok(data) => Json(json!({"result": {"data": data}})).into_response(),
        Err(failure) => failure.answer(&path),
    }
}

async fn answer(users: &Users, path: &str, request: Request) -> Result<Value, Failure> {
    let unknown = || Failure::new(NOT_FOUND, format!("No procedure found on path \"{path}\""));
    let procedure = PROCEDURES.iter().find(|procedure| procedure.path == path).ok_or_else(unknown)?;
    let (parts, body) = request.into_parts();
    let (method, kind) = procedure.kind.sent_as();
    if parts.method != method {
        let message = format!("Unsupported {}-request to {kind} procedure at path \"{path}\"", parts.method);
        return Err(Failure::new(METHOD_NOT_SUPPORTED, message));
    }
    let input = match procedure.kind {
        Kind::Query => query_input(&parts.uri)?,
        Kind::Mutation => body_input(body).await?,
    };
    calls::run(users, procedure.call, input).await.map_err(Failure::from)
}

/// A query's input: the JSON in `?input=`, or none.
fn query_input(uri: &Uri) -> Result<Option<Value>, Failure> {
    let Query(params) = Query::<Params>::try_from_uri(uri).map_err(|_| bad("the query string is not readable"))?;
    params.get("input").map(|input| serde_json::from_str(input).map_err(|_| bad("`input` is not JSON"))).transpose()
}

/// A mutation's input: its JSON body, or none when the body is empty.
async fn body_input(body: Body) -> Result<Option<Value>, Failure> {
    let bytes: Bytes = body::to_bytes(body, BODY_LIMIT).await.map_err(|_| bad("the body is at most 1 MiB"))?;
    if bytes.is_empty() {
        return Ok(None);
    }
    serde_json::from_slice(&bytes).map(Some).map_err(|_| bad("the body is not JSON"))
}

fn bad(message: &str) -> Failure {
    Failure::new(BAD_REQUEST, message.to_owned())
}

/// A call answered with an error.
struct Failure {
    code: Code,
    message: String,
}

impl Failure {
    const fn new(code: Code, message: String) -> Self {
        Self { code, message }
    }

    /// The error answer, for the procedure at `path`.
    fn answer(self, path: &str) -> Response {
        let Code { name, rpc, status } = self.code;
        let data = json!({"code": name, "httpStatus": status.as_u16(), "path": path});
        (status, Json(json!({"error": {"message": self.message, "code": rpc, "data": data}}))).into_response()
    }
}

impl From<Fault> for Failure {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Invalid(reason) => Self::new(BAD_REQUEST, reason),
            Fault::Missing(_) => Self::new(NOT_FOUND, "No such user".to_owned()),
        }
    }
}

#[cfg(test)]
#[path = "trpc_tests.rs"]
mod tests;
