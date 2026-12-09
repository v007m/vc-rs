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
//! request's id, and the message's protobuf JSON; the result, `null`, follows the last. A
//! stream message that is not JSON is skipped, with a line on stderr. Calls run side by side, at
//! most 64 at once: stdin is always read, a request past them is answered busy (-32001), and
//! `engine/cancel` and `engine/release` always go through and do not count. Every method is a
//! request: a notification (no `id`) is not run, and stderr gets a line naming it. The session
//! ends at the end of stdin or at a frame that is not one, once its calls end.
//!
//! The session's state stays in the task that reads stdin, and the writes in the one task that
//! owns stdout: they talk through two channels, and nothing is locked. The answers the reader
//! makes itself (errors, busy, `initialize`) go on an unbounded lane the writer serves first, so
//! a client that stops reading stdout never stops stdin being read; it holds one answer per
//! request the client sent. Stream messages and calls' answers go on a bounded lane.

use bytes::Bytes;
use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufRead, AsyncWrite, AsyncWriteExt as _};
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

/// The state of one session: the service, the lanes to stdout and stderr, and the calls
/// running, those that end calls apart.
struct Session {
    service: ConnectService,
    out: mpsc::Sender<Value>,
    answers: mpsc::UnboundedSender<Value>,
    notes: mpsc::UnboundedSender<String>,
    initialized: bool,
    calls: JoinSet<()>,
    enders: JoinSet<()>,
}

/// One message read: a request, or a notification of the method it names.
enum Parsed {
    Request(Request),
    Notification(String),
}

/// One request: its id, method and params.
struct Request {
    id: Value,
    method: String,
    params: Value,
}

/// Where a call's stream messages go: the notification method, the `handle` and `id` each
/// one carries, and stderr for one that is skipped.
struct Events {
    method: String,
    handle: Value,
    id: Value,
    notes: mpsc::UnboundedSender<String>,
}

/// Serves `service` to the client on `reader` and `writer` until the session ends.
///
/// Each message skipped gets a line on `errors`. Once the session ends it waits for its calls; a
/// stream still running is told the session is stopping.
pub async fn serve_stdio<R, W, E>(service: ConnectService, (mut reader, writer, errors): (R, W, E)) -> SessionEnd
where
    R: AsyncBufRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send + 'static,
    E: AsyncWrite + Unpin + Send + 'static,
{
    let (stop, stopping) = watch::channel(false);
    let ((out, outbox), (answers, answered)) = (mpsc::channel(OUTBOX), mpsc::unbounded_channel());
    let (notes, to_stderr) = mpsc::unbounded_channel();
    let (writing, noting) =
        (tokio::spawn(write_out(writer, (answered, outbox))), tokio::spawn(write_notes(errors, to_stderr)));
    let service = service.stopped_by(stopping);
    let (calls, enders) = (JoinSet::new(), JoinSet::new());
    let mut session = Session { service, out, answers, notes, initialized: false, calls, enders };
    let end = session.serve(&mut reader).await;
    stop.send_replace(true);
    while session.calls.join_next().await.is_some() {}
    while session.enders.join_next().await.is_some() {}
    drop(session);
    writing.await.ok();
    noting.await.ok();
    end
}

/// Writes each message to `writer`, the reader's own answers first, until every sender has gone
/// or `writer` fails.
async fn write_out<W: AsyncWrite + Unpin + Send>(
    mut writer: W,
    (mut answers, mut outbox): (mpsc::UnboundedReceiver<Value>, mpsc::Receiver<Value>),
) {
    loop {
        let message = tokio::select! {
            biased;
            Some(message) = answers.recv() => message,
            Some(message) = outbox.recv() => message,
            else => return,
        };
        if write_frame(&mut writer, &message).await.is_err() {
            return;
        }
    }
}

/// Writes each note to `errors` as one line, until every sender has gone or `errors` fails.
async fn write_notes<E: AsyncWrite + Unpin + Send>(mut errors: E, mut noted: mpsc::UnboundedReceiver<String>) {
    while let Some(note) = noted.recv().await {
        let line = format!("vc sdk serve: {note}\n");
        if errors.write_all(line.as_bytes()).await.is_err() || errors.flush().await.is_err() {
            return;
        }
    }
}

impl Session {
    /// Answers each message on `reader` until the session ends.
    async fn serve<R: AsyncBufRead + Unpin + Send>(&mut self, reader: &mut R) -> SessionEnd {
        loop {
            self.reap();
            let body = match read_frame(reader).await {
                Ok(Some(body)) => body,
                Ok(None) => return SessionEnd::Closed,
                Err(reason) => {
                    self.send(failure(&Value::Null, PARSE_ERROR, &format!("{reason}; the session ends")));
                    return SessionEnd::Broken;
                }
            };
            if let Some(end) = self.answer(&body) {
                return end;
            }
        }
    }

    /// Answers one message; the end of the session when it ends it.
    fn answer(&mut self, body: &[u8]) -> Option<SessionEnd> {
        let request = match parse(body) {
            Ok(Parsed::Request(request)) => request,
            Ok(Parsed::Notification(method)) => {
                self.notes.send(not_a_request(&method)).ok();
                return None;
            }
            Err(refused) => {
                self.send(refused);
                return None;
            }
        };
        if request.method == "initialize" {
            return self.initialize(&request);
        }
        if self.initialized {
            self.dispatch(request);
        } else {
            self.send(failure(&request.id, NOT_INITIALIZED, "send `initialize` first"));
        }
        None
    }

    /// Answers `initialize`: the server's versions, or the refusal of another major version,
    /// which ends the session.
    fn initialize(&mut self, request: &Request) -> Option<SessionEnd> {
        if self.initialized {
            self.send(failure(&request.id, INVALID_REQUEST, "the session is initialized already"));
            return None;
        }
        let given = serde_json::from_value::<wire::InitializeRequest>(request.params.clone()).ok();
        let Some(given) = given.map(|given| given.contract_version).filter(|version| major(version).is_some()) else {
            let reason = format!("`initialize` takes `contractVersion`, such as \"{CONTRACT_VERSION}\"");
            self.send(failure(&request.id, INVALID_PARAMS, &reason));
            return None;
        };
        if major(&given) != major(CONTRACT_VERSION) {
            let mut refusal = failure(&request.id, INVALID_PARAMS, &other_major(&given));
            refusal["error"]["data"] = json!({"kind": "contractVersion", "server": CONTRACT_VERSION, "client": given});
            self.send(refusal);
            return Some(SessionEnd::Refused);
        }
        self.initialized = true;
        let versions = wire::InitializeResponse {
            contract_version: CONTRACT_VERSION.to_owned(),
            vc_version: env!("CARGO_PKG_VERSION").to_owned(),
        };
        self.send(json!({"jsonrpc": "2.0", "id": request.id, "result": versions}));
        None
    }

    /// Starts the call `request` names, which answers when it ends.
    fn dispatch(&mut self, request: Request) {
        let params = match request.params {
            Value::Null => Value::Object(Map::new()),
            params @ Value::Object(_) => params,
            _ => return self.send(failure(&request.id, INVALID_PARAMS, "params must be an object")),
        };
        self.reap();
        let ender = ALWAYS_THROUGH.contains(&request.method.as_str());
        if self.calls.len() >= MOST_CALLS && !ender {
            let reason = format!("the server is busy: {MOST_CALLS} calls are running; send this one once one ends");
            return self.send(failure(&request.id, BUSY, &reason));
        }
        let (sender, feed) = mpsc::channel(EVENTS);
        let body = Bytes::from(params.to_string());
        let reply = rpc_name(&request.method).and_then(|rpc| self.service.call(&rpc, body, sender));
        let Some(reply) = reply else {
            return self.send(failure(&request.id, NO_SUCH_METHOD, &no_such_method(&request.method)));
        };
        let handle = params.get("handle").filter(|handle| handle.is_string()).cloned().unwrap_or_else(|| json!(""));
        let (method, notes) = (format!("{}Event", request.method), self.notes.clone());
        let call = answer_call(reply, feed, (Events { method, handle, id: request.id, notes }, self.out.clone()));
        drop(if ender { &mut self.enders } else { &mut self.calls }.spawn(call));
    }

    /// Forgets the calls that have ended.
    fn reap(&mut self) {
        while self.calls.try_join_next().is_some() {}
        while self.enders.try_join_next().is_some() {}
    }

    /// Sends `message`, an answer the reader makes itself, to stdout on the lane it never waits
    /// on; dropped once stdout has gone.
    fn send(&self, message: Value) {
        self.answers.send(message).ok();
    }
}

/// Sends each stream message `reply` gives as a notification, then its result or error.
async fn answer_call(reply: Reply, mut feed: mpsc::Receiver<Bytes>, (events, out): (Events, mpsc::Sender<Value>)) {
    let relay = async {
        while let Some(frame) = feed.recv().await {
            if let Some(notification) = events.notification(&envelope::payload(&frame)) {
                out.send(notification).await.ok();
            }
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
    /// `event` so none of its fields is taken for the call's `handle` or `id` (D1044); `None`,
    /// with a line on stderr, when it is not JSON, so no event is made up.
    fn notification(&self, payload: &[u8]) -> Option<Value> {
        let Ok(event) = serde_json::from_slice::<Value>(payload) else {
            let note = format!("a `{}` message from the engine is not JSON, so it was skipped", self.method);
            self.notes.send(note).ok();
            return None;
        };
        let params = json!({"handle": self.handle, "id": self.id, "event": event});
        Some(json!({"jsonrpc": "2.0", "method": self.method, "params": params}))
    }
}

/// The request in `body`, or the method of a notification, which is not answered; the error
/// answer for a body that is not a JSON-RPC 2.0 request.
fn parse(body: &[u8]) -> Result<Parsed, Value> {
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
        (None, Some(Value::String(method))) if shaped => Ok(Parsed::Notification(method)),
        (Some(id @ (Value::String(_) | Value::Number(_))), Some(Value::String(method))) if shaped => {
            Ok(Parsed::Request(Request { id, method, params }))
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

/// The major version of `version`, a version such as `1.0.0`: numbers and dots, then perhaps a
/// `-` or `+` suffix of letters, digits, dots, `-` and `+` (`1.0.0-rc.1`, `1.0.0+abc`).
fn major(version: &str) -> Option<u64> {
    let allowed = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '.' | '-' | '+');
    if version.len() > LONGEST_NAMED || !version.chars().all(allowed) {
        return None;
    }
    let core = version.split(['-', '+']).next()?;
    let numbers = core.split('.').all(|part| !part.is_empty() && part.bytes().all(|digit| digit.is_ascii_digit()));
    numbers.then(|| core.split('.').next()?.parse().ok()).flatten()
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
    if shaped_method(method) { format!("there is no method `{method}`") } else { "there is no such method".to_owned() }
}

/// Why the notification of `method` was not run, naming it only when it is shaped like a method.
fn not_a_request(method: &str) -> String {
    let named = if shaped_method(method) { format!("`{method}`") } else { "a method".to_owned() };
    format!("{named} came as a notification, with no `id`, and was not run: every method is a request")
}

/// Whether `method` is short and only letters, digits and `/`, so it can be named back.
fn shaped_method(method: &str) -> bool {
    method.len() <= LONGEST_NAMED && method.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '/')
}

/// The error answer to request `id`.
fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

#[cfg(test)]
#[path = "stdio_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stdio_calls_tests.rs"]
mod calls_tests;
