//! `vc sdk serve`'s side of tier-3 callbacks (D1072–D1074): each callback a run makes goes to the
//! SDK as a `callback.invoke` request, and the SDK's answer goes back to the run. One task owns
//! the calls waiting for an answer; a call the run stops waiting for is cancelled with
//! `$/cancelRequest`.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use vc_contracts::MAX_FRAME;
use vc_engine::{CallbackCall, CallbackError, CallbackInbox};

use crate::stdio_messages::Response;

/// How many callbacks may wait for the SDK at once; the rest wait for one of them to end.
const MOST_WAITING: usize = 64;

/// An answer, as the waiting call takes it.
type Answer = Result<Value, String>;

/// The task that sends callbacks to the SDK and routes its answers back.
struct Caller {
    waiting: HashMap<String, oneshot::Sender<Answer>>,
    sent: u64,
    permits: Arc<Semaphore>,
    out: mpsc::Sender<Value>,
    notes: mpsc::UnboundedSender<String>,
    calls: JoinSet<()>,
}

/// Spawns the task that sends `inbox`'s calls through `out` and takes the SDK's answers from the
/// sender it gives back. It ends once that sender is dropped: the session has ended.
pub fn spawn(
    inbox: CallbackInbox,
    (out, notes): (mpsc::Sender<Value>, mpsc::UnboundedSender<String>),
) -> (mpsc::UnboundedSender<Response>, JoinHandle<()>) {
    let (answers, answered) = mpsc::unbounded_channel();
    let permits = Arc::new(Semaphore::new(MOST_WAITING));
    let caller = Caller { waiting: HashMap::new(), sent: 0, permits, out, notes, calls: JoinSet::new() };
    (answers, tokio::spawn(caller.serve(inbox, answered)))
}

impl Caller {
    async fn serve(mut self, mut inbox: CallbackInbox, mut answered: mpsc::UnboundedReceiver<Response>) {
        loop {
            tokio::select! {
                Some(call) = inbox.recv() => self.start(call),
                answer = answered.recv() => match answer {
                    Some(answer) => self.settle(answer),
                    None => return,
                },
                Some(_) = self.calls.join_next(), if !self.calls.is_empty() => {}
            }
        }
    }

    /// Sends `call` to the SDK, unless its input is over the frame limit.
    fn start(&mut self, call: CallbackCall) {
        let size = call.input.to_string().len();
        if size > MAX_FRAME {
            let reason = format!("its input is {size} bytes, over the {MAX_FRAME}-byte message limit");
            call.reply.send(Err(CallbackError::Refused(reason))).ok();
            return;
        }
        self.waiting.retain(|_, answer| !answer.is_closed());
        self.sent += 1;
        let key = format!("vc:{}", self.sent);
        let (answer, answered) = oneshot::channel();
        self.waiting.insert(key.clone(), answer);
        let sending = (Arc::clone(&self.permits), self.out.clone());
        self.calls.spawn(invoke(call, (key, answered), sending));
    }

    /// Gives `answer` to the call it answers; one nothing waits for is noted and dropped.
    fn settle(&mut self, answer: Response) {
        let delivered = self.waiting.remove(&answer.id).is_some_and(|waiting| waiting.send(answer.outcome).is_ok());
        if !delivered {
            let note = "an answer came to a callback nothing waits for any more, so it was dropped";
            self.notes.send(note.to_owned()).ok();
        }
    }
}

/// Takes a slot once fewer than [`MOST_WAITING`] calls wait and tells the run (its wait starts
/// then), sends `call` as request `key`, then gives the run the SDK's answer, or cancels the
/// request once the run stops waiting. A run that stops waiting before the request goes out,
/// such as while stdout is full, sends nothing.
async fn invoke(
    mut call: CallbackCall,
    (key, answered): (String, oneshot::Receiver<Answer>),
    (permits, out): (Arc<Semaphore>, mpsc::Sender<Value>),
) {
    let Some(permit) = until_closed(&mut call, permits.acquire_owned()).await.and_then(Result::ok) else { return };
    call.taken();
    let request = json!({"jsonrpc": "2.0", "id": key, "method": "callback.invoke",
        "params": {"id": call.id, "input": call.input}});
    if until_closed(&mut call, out.send(request)).await.is_some_and(|sent| sent.is_ok()) {
        match until_closed(&mut call, answered).await.and_then(Result::ok) {
            Some(answer) => drop(call.reply.send(answer.map_err(CallbackError::Threw))),
            None => drop(out.send(json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": key}})).await),
        }
    }
    drop(permit);
}

/// What `waiting` gives, or `None` once the run stops waiting for `call`.
async fn until_closed<T>(call: &mut CallbackCall, waiting: impl Future<Output = T>) -> Option<T> {
    tokio::select! {
        done = waiting => Some(done),
        () = call.reply.closed() => None,
    }
}

#[cfg(test)]
#[path = "callbacks_tests.rs"]
mod tests;
