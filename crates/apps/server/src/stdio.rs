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
//! ends at the end of stdin or at a frame that is not one, once its calls end; those still
//! running 5 seconds later, such as one waiting on a client that no longer reads stdout, are cut
//! off. The writes get a second more past the calls' end, so the last answers still go out.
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
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Duration, Instant};
use vc_contracts::engine::v1 as wire;
use vc_contracts::{read_frame, write_frame};

use crate::callbacks;
use crate::envelope;
use crate::service::{ConnectService, Reply};
use crate::stdio_messages::{
    BUSY, ENGINE_ERROR, INVALID_PARAMS, INVALID_REQUEST, NO_SUCH_METHOD, NOT_A_REQUEST, NOT_INITIALIZED, PARSE_ERROR,
    Parsed, Request, Response, failure, major, no_such_method, not_a_request, parse, rpc_name,
};

/// The engine.v1 contract version this server speaks; a client must share its major version.
pub const CONTRACT_VERSION: &str = "1.0.0";

/// The most calls that run at once; a request past them is answered busy, but for the methods
/// that end calls, which always go through.
const MOST_CALLS: usize = 64;
const ALWAYS_THROUGH: [&str; 2] = ["engine/cancel", "engine/release"];
/// Messages waiting for stdout, and stream messages waiting to be sent, before a sender waits.
const OUTBOX: usize = 256;
const EVENTS: usize = 64;
/// How long calls and writes may take to end once the session has, before they are cut off.
const GRACE: Duration = Duration::from_secs(5);
/// How long the writes may take past the calls' end, so the answers the last calls made go out.
const FLUSH: Duration = Duration::from_secs(1);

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
    /// Where the client's answers to `callback.invoke` go, when the service makes callbacks.
    responses: Option<mpsc::UnboundedSender<Response>>,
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
/// Each message skipped gets a line on `errors`. Once the session ends it waits for its calls up
/// to [`GRACE`], and for its writes up to [`FLUSH`] past that wait, or to the end of the grace
/// when later; a stream still running is told the session is stopping, and what is left is cut
/// off.
pub async fn serve_stdio<R, W, E>(mut service: ConnectService, (mut reader, writer, errors): (R, W, E)) -> SessionEnd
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
    let calling = service.take_callbacks().map(|inbox| callbacks::spawn(inbox, (out.clone(), notes.clone())));
    let (responses, caller) = calling.unzip();
    let service = service.stopped_by(stopping);
    let (calls, enders) = (JoinSet::new(), JoinSet::new());
    let mut session = Session { service, out, answers, notes, initialized: false, calls, enders, responses };
    let end = session.serve(&mut reader).await;
    stop.send_replace(true);
    let deadline = Instant::now() + GRACE;
    session.wind_down(deadline).await;
    drop(session);
    let flushed = deadline.max(Instant::now() + FLUSH);
    if let Some(caller) = caller {
        finish(caller, flushed).await;
    }
    finish(writing, flushed).await;
    finish(noting, flushed).await;
    end
}

/// Waits for `task` until `deadline`, then cuts it off.
async fn finish(mut task: JoinHandle<()>, deadline: Instant) {
    if tokio::time::timeout_at(deadline, &mut task).await.is_err() {
        task.abort();
    }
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
            Ok(Parsed::Response(response)) => {
                self.take_answer(response);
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

    /// Waits for the calls until `deadline`, then cuts off those still running, such as one
    /// waiting on a client that no longer reads stdout.
    async fn wind_down(&mut self, deadline: Instant) {
        let (calls, enders) = (&mut self.calls, &mut self.enders);
        let ended = tokio::time::timeout_at(deadline, async {
            while calls.join_next().await.is_some() {}
            while enders.join_next().await.is_some() {}
        });
        if ended.await.is_err() {
            self.calls.abort_all();
            self.enders.abort_all();
        }
    }

    /// Gives the client's answer to the callbacks task; a server that makes no callbacks sent no
    /// request, so it refuses the message as it refuses any other without a method.
    fn take_answer(&self, response: Response) {
        match &self.responses {
            Some(responses) => drop(responses.send(response)),
            None => self.send(failure(&json!(response.id), INVALID_REQUEST, NOT_A_REQUEST)),
        }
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

/// Why a client of contract `given`, of another major version, is refused.
fn other_major(given: &str) -> String {
    format!(
        "this vc speaks engine contract {CONTRACT_VERSION} and the client {given}: their major versions differ, \
         so install the SDK release made for this vc, or the vc its SDK names"
    )
}

#[cfg(test)]
#[path = "stdio_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stdio_calls_tests.rs"]
mod calls_tests;

#[cfg(test)]
#[path = "stdio_callbacks_tests.rs"]
mod callbacks_tests;
