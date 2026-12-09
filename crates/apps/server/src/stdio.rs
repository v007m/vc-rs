//! `vc sdk serve`: a service over stdin and stdout for the SDKs (D334), beside the Connect
//! transport. Each message is JSON-RPC 2.0 in the LSP framing plugins use, a `Content-Length`
//! header, a blank line and the JSON body, no larger than [`vc_contracts::MAX_FRAME`].
//!
//! The first request is `initialize` with the client's contract version; a client of another
//! major version is refused with a message naming both, and `data` that says so
//! (`{"kind": "contractVersion", "server", "client"}`), and the session ends. Then
//! `engine/<method>` calls the service's `<Method>` (`engine/compile` calls `Compile`) with
//! the params as its protobuf JSON request, and answers with its protobuf JSON response. A
//! stream sends each message as an `engine/<method>Event` notification (`engine/runEvent`)
//! whose params are `{handle, id, event}`: the request's `handle` (empty without one), the
//! request's id, and the message's protobuf JSON; the result, `null`, follows the last. Calls run side by side, at most 64
//! at once: stdin is always read, a request past them is answered busy (-32001), and
//! `engine/cancel` and `engine/release` always go through. The session ends at the end of
//! stdin or at a frame that is not one, once its calls end.
//!
//! The session's state stays in the task that reads stdin, and the writes in the one task that
//! owns stdout: they talk through a channel, and nothing is locked.

use bytes::Bytes;
use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufRead, AsyncWrite};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use vc_contracts::engine::v1 as wire;
use vc_contracts::{read_frame, write_frame};

use crate::envelope;
use crate::service::{ConnectService, Reply};

/// The engine.v1 contract version this server speaks; a client must share its major version.
pub const CONTRACT_VERSION: &str = "1.0.0";

/// The JSON-RPC error codes the session answers with.
const PARSE_ERROR: i64 = -32_700;
const INVALID_REQUEST: i64 = -32_600;
const NO_SUCH_METHOD: i64 = -32_601;
const INVALID_PARAMS: i64 = -32_602;
const NOT_INITIALIZED: i64 = -32_002;
const BUSY: i64 = -32_001;
const ENGINE_ERROR: i64 = -32_000;

/// The most calls that run at once; a request past them is answered busy, but for the methods
/// that end calls, which always go through.
const MOST_CALLS: usize = 64;
const ALWAYS_THROUGH: [&str; 2] = ["engine/cancel", "engine/release"];
/// Messages waiting for stdout, and stream messages waiting to be sent, before a sender waits.
const OUTBOX: usize = 256;
const EVENTS: usize = 64;
/// The longest method name or version named back in an error.
const LONGEST_NAMED: usize = 64;

/// How a session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SessionEnd {
    /// Stdin ended between messages.
    Closed,
    /// The client's contract has another major version.
    Refused,
    /// A frame on stdin was not a message.
    Broken,
}

/// The state of one session: the service, the way to stdout, and the calls running.
struct Session {
    service: ConnectService,
    out: mpsc::Sender<Value>,
    initialized: bool,
    calls: JoinSet<()>,
}

/// One request: its id, method and params.
struct Request {
    id: Value,
    method: String,
    params: Value,
}

/// Where a call's stream messages go: the notification method, and the `handle` and `id` each
/// one carries.
struct Events {
    method: String,
    handle: Value,
    id: Value,
}

/// Serves `service` to the client on `reader` and `writer` until the session ends, then waits
/// for its calls; a stream still running is told the session is stopping.
pub async fn serve_stdio<R, W>(service: ConnectService, (mut reader, writer): (R, W)) -> SessionEnd
where
    R: AsyncBufRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (stop, stopping) = watch::channel(false);
    let (out, outbox) = mpsc::channel(OUTBOX);
    let writing = tokio::spawn(write_out(writer, outbox));
    let mut session = Session { service: service.stopped_by(stopping), out, initialized: false, calls: JoinSet::new() };
    let end = session.serve(&mut reader).await;
    stop.send_replace(true);
    while session.calls.join_next().await.is_some() {}
    drop(session);
    writing.await.ok();
    end
}

/// Writes each message to `writer` until every sender has gone or `writer` fails.
async fn write_out<W: AsyncWrite + Unpin + Send>(mut writer: W, mut outbox: mpsc::Receiver<Value>) {
    while let Some(message) = outbox.recv().await {
        if write_frame(&mut writer, &message).await.is_err() {
            return;
        }
    }
}

impl Session {
    /// Answers each message on `reader` until the session ends.
    async fn serve<R: AsyncBufRead + Unpin + Send>(&mut self, reader: &mut R) -> SessionEnd {
        loop {
            while self.calls.try_join_next().is_some() {}
            let body = match read_frame(reader).await {
                Ok(Some(body)) => body,
                Ok(None) => return SessionEnd::Closed,
                Err(reason) => {
                    self.send(failure(&Value::Null, PARSE_ERROR, &format!("{reason}; the session ends"))).await;
                    return SessionEnd::Broken;
                }
            };
            if let Some(end) = self.answer(&body).await {
                return end;
            }
        }
    }

    /// Answers one message; the end of the session when it ends it.
    async fn answer(&mut self, body: &[u8]) -> Option<SessionEnd> {
        let request = match parse(body) {
            Ok(Some(request)) => request,
            Ok(None) => return None,
            Err(refused) => {
                self.send(refused).await;
                return None;
            }
        };
        if request.method == "initialize" {
            return self.initialize(&request).await;
        }
        if self.initialized {
            self.dispatch(request).await;
        } else {
            self.send(failure(&request.id, NOT_INITIALIZED, "send `initialize` first")).await;
        }
        None
    }

    /// Answers `initialize`: the server's versions, or the refusal of another major version,
    /// which ends the session.
    async fn initialize(&mut self, request: &Request) -> Option<SessionEnd> {
        if self.initialized {
            self.send(failure(&request.id, INVALID_REQUEST, "the session is initialized already")).await;
            return None;
        }
        let given = serde_json::from_value::<wire::InitializeRequest>(request.params.clone()).ok();
        let Some(given) = given.map(|given| given.contract_version).filter(|version| major(version).is_some()) else {
            let reason = format!("`initialize` takes `contractVersion`, such as \"{CONTRACT_VERSION}\"");
            self.send(failure(&request.id, INVALID_PARAMS, &reason)).await;
            return None;
        };
        if major(&given) != major(CONTRACT_VERSION) {
            let mut refusal = failure(&request.id, INVALID_PARAMS, &other_major(&given));
            refusal["error"]["data"] = json!({"kind": "contractVersion", "server": CONTRACT_VERSION, "client": given});
            self.send(refusal).await;
            return Some(SessionEnd::Refused);
        }
        self.initialized = true;
        let versions = wire::InitializeResponse {
            contract_version: CONTRACT_VERSION.to_owned(),
            vc_version: env!("CARGO_PKG_VERSION").to_owned(),
        };
        self.send(json!({"jsonrpc": "2.0", "id": request.id, "result": versions})).await;
        None
    }

    /// Starts the call `request` names, which answers when it ends.
    async fn dispatch(&mut self, request: Request) {
        let params = match request.params {
            Value::Null => Value::Object(Map::new()),
            params @ Value::Object(_) => params,
            _ => return self.send(failure(&request.id, INVALID_PARAMS, "params must be an object")).await,
        };
        while self.calls.try_join_next().is_some() {}
        if self.calls.len() >= MOST_CALLS && !ALWAYS_THROUGH.contains(&request.method.as_str()) {
            let reason = format!("the server is busy: {MOST_CALLS} calls are running; send this one once one ends");
            return self.send(failure(&request.id, BUSY, &reason)).await;
        }
        let (sender, feed) = mpsc::channel(EVENTS);
        let body = Bytes::from(params.to_string());
        let reply = rpc_name(&request.method).and_then(|rpc| self.service.call(&rpc, body, sender));
        let Some(reply) = reply else {
            return self.send(failure(&request.id, NO_SUCH_METHOD, &no_such_method(&request.method))).await;
        };
        let handle = params.get("handle").filter(|handle| handle.is_string()).cloned().unwrap_or_else(|| json!(""));
        let events = Events { method: format!("{}Event", request.method), handle, id: request.id };
        drop(self.calls.spawn(answer_call(reply, feed, (events, self.out.clone()))));
    }

    /// Sends `message` to stdout; dropped once stdout has gone.
    async fn send(&self, message: Value) {
        self.out.send(message).await.ok();
    }
}

/// Sends each stream message `reply` gives as a notification, then its result or error.
async fn answer_call(reply: Reply, mut feed: mpsc::Receiver<Bytes>, (events, out): (Events, mpsc::Sender<Value>)) {
    let relay = async {
        while let Some(frame) = feed.recv().await {
            out.send(events.notification(&envelope::payload(&frame))).await.ok();
        }
    };
    let (outcome, ()) = tokio::join!(reply, relay);
    let answer = match outcome {
        Ok(Some(message)) => serde_json::from_slice::<Value>(&message).map_or_else(
            |_| failure(&events.id, ENGINE_ERROR, "the response is not JSON"),
            |result| json!({"jsonrpc": "2.0", "id": events.id, "result": result}),
        ),
        Ok(None) => json!({"jsonrpc": "2.0", "id": events.id, "result": null}),
        Err(error) => {
            let data = json!({"code": error.code.wire().0});
            json!({"jsonrpc": "2.0", "id": events.id, "error": {"code": ENGINE_ERROR, "message": error.message, "data": data}})
        }
    };
    out.send(answer).await.ok();
}

impl Events {
    /// The notification of one stream message, `payload` its protobuf JSON, nested whole under
    /// `event` so none of its fields is taken for the call's `handle` or `id` (D1044).
    fn notification(&self, payload: &[u8]) -> Value {
        let event = serde_json::from_slice(payload).unwrap_or_else(|_| json!({}));
        let params = json!({"handle": self.handle, "id": self.id, "event": event});
        json!({"jsonrpc": "2.0", "method": self.method, "params": params})
    }
}

/// The request in `body`: `None` for a notification, which is not answered; the error answer
/// for a body that is not a JSON-RPC 2.0 request.
fn parse(body: &[u8]) -> Result<Option<Request>, Value> {
    let Ok(message) = serde_json::from_slice::<Value>(body) else {
        return Err(failure(&Value::Null, PARSE_ERROR, "a message is not JSON"));
    };
    let Value::Object(mut message) = message else {
        return Err(failure(&Value::Null, INVALID_REQUEST, "a message must be a JSON-RPC 2.0 object"));
    };
    let shaped = message.get("jsonrpc").and_then(Value::as_str) == Some("2.0");
    let (id, method) = (message.remove("id"), message.remove("method"));
    let params = message.remove("params").unwrap_or(Value::Null);
    match (id, method) {
        (None, Some(Value::String(_))) if shaped => Ok(None),
        (Some(id @ (Value::String(_) | Value::Number(_))), Some(Value::String(method))) if shaped => {
            Ok(Some(Request { id, method, params }))
        }
        (id, _) => {
            let id = id.filter(|id| id.is_string() || id.is_number()).unwrap_or(Value::Null);
            Err(failure(&id, INVALID_REQUEST, "a request needs `jsonrpc: \"2.0\"`, a `method` and an `id`"))
        }
    }
}

/// The service method `method` calls: `engine/compile` calls `Compile`.
fn rpc_name(method: &str) -> Option<String> {
    let name = method.strip_prefix("engine/")?;
    let mut letters = name.chars();
    let first = letters.next().filter(char::is_ascii_lowercase)?;
    letters
        .clone()
        .all(|letter| letter.is_ascii_alphanumeric())
        .then(|| format!("{}{}", first.to_ascii_uppercase(), letters.as_str()))
}

/// The major version of `version`, a version such as `1.0.0`.
fn major(version: &str) -> Option<u64> {
    let shaped = version.len() <= LONGEST_NAMED && version.split('.').all(|part| part.parse::<u64>().is_ok());
    shaped.then(|| version.split('.').next()?.parse().ok()).flatten()
}

/// Why a client of contract `given`, of another major version, is refused.
fn other_major(given: &str) -> String {
    format!(
        "this vc speaks engine contract {CONTRACT_VERSION} and the client {given}: their major versions differ, \
         so install the SDK release made for this vc, or the vc its SDK names"
    )
}

/// Why `method` is not served, naming it only when it is shaped like a method.
fn no_such_method(method: &str) -> String {
    let shaped =
        method.len() <= LONGEST_NAMED && method.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '/');
    if shaped { format!("there is no method `{method}`") } else { "there is no such method".to_owned() }
}

/// The error answer to request `id`.
fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

#[cfg(test)]
#[path = "stdio_tests.rs"]
mod tests;
