//! Tier-3 callbacks (D340, D1072–D1074): a `callback:<id>` hook is sent to the SDK that wrote it,
//! through the [`Callbacks`] channel `vc sdk serve` holds the other end of, and its answer is read
//! as a hook's. Every other hook goes to the hook runner.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use vc_interfaces::{HookCall, HookError, HookOutput, HookRunner, Limit};
use vc_model::{CALLBACK_ELSEWHERE, CALLBACK_WAIT};

/// How many calls may wait in the channel before the server takes them.
const CHANNEL: usize = 64;
/// The most characters of a callback's error message the engine keeps.
const MOST_MESSAGE: usize = 4096;

/// Why a callback gave no value.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CallbackError {
    /// The SDK answered with an error: the function threw or returned a value that is not JSON.
    Threw(String),
    /// The call was never sent, such as an input over the frame limit; the reason says why.
    Refused(String),
}

/// One call of a callback, for the server to send and answer through `reply`.
#[derive(Debug)]
#[non_exhaustive]
pub struct CallbackCall {
    /// The callback's id, as the SDK allocated it (`cb1`).
    pub id: String,
    /// What a hook file's function would get in the same place.
    pub input: Value,
    /// Where the answer goes; it is closed once the engine stops waiting.
    pub reply: oneshot::Sender<Result<Value, CallbackError>>,
    /// Told when the request has gone out: the call's wait starts then.
    gone: Option<oneshot::Sender<()>>,
}

/// Where a call's answer comes.
pub type CallbackAnswer = oneshot::Receiver<Result<Value, CallbackError>>;

impl CallbackCall {
    /// A call of callback `id` with `input`, and where its answer comes.
    #[must_use]
    pub fn new(id: &str, input: Value) -> (Self, CallbackAnswer) {
        let (call, answer, _) = Self::tracked(id, input);
        (call, answer)
    }

    /// Marks the request as gone out to the SDK: the engine's wait for the answer starts now,
    /// not while the call queued for one of the calls the SDK may have waiting at once.
    pub fn sent(&mut self) {
        if let Some(gone) = self.gone.take() {
            gone.send(()).ok();
        }
    }

    /// [`CallbackCall::new`], and where [`CallbackCall::sent`] is told.
    fn tracked(id: &str, input: Value) -> (Self, CallbackAnswer, oneshot::Receiver<()>) {
        let (reply, answer) = oneshot::channel();
        let (gone, sent) = oneshot::channel();
        (Self { id: id.to_owned(), input, reply, gone: Some(gone) }, answer, sent)
    }
}

/// What the server receives a run's callback calls from.
pub type CallbackInbox = mpsc::Receiver<CallbackCall>;

/// The engine's end of a session's callback channel: a run of a program holding it sends each
/// callback through it.
#[derive(Clone)]
pub struct Callbacks {
    calls: mpsc::Sender<CallbackCall>,
}

impl Callbacks {
    /// A channel: the engine's end, and the inbox the server answers from.
    #[must_use]
    pub fn channel() -> (Self, CallbackInbox) {
        let (calls, inbox) = mpsc::channel(CHANNEL);
        (Self { calls }, inbox)
    }

    /// The answer of callback `id` with `input`. Its request must go out within `wait` (30
    /// seconds when zero), and its answer then come within `wait` of that, so the time it queues
    /// is not taken from the answer's, and an SDK that stops reading still ends the call.
    async fn invoke(&self, id: &str, input: Value, wait: Duration) -> Result<Value, HookError> {
        let (call, mut answer, sent) = CallbackCall::tracked(id, input);
        let wait = if wait.is_zero() { CALLBACK_WAIT } else { wait };
        let going = async {
            self.calls.send(call).await.map_err(|_| ended())?;
            tokio::select! {
                biased;
                replied = &mut answer => Ok(Some(read(replied))),
                _ = sent => Ok(None),
            }
        };
        let went = tokio::time::timeout(wait, going).await.map_err(|_| overran())?;
        match went? {
            Some(done) => done,
            None => tokio::time::timeout(wait, answer).await.map_or_else(|_| Err(overran()), read),
        }
    }
}

/// The error of a call that went past its wait.
const fn overran() -> HookError {
    HookError::Overran { limit: Limit::Time, line: None }
}

/// The hook's value, or its error, from what the server `replied`.
fn read(replied: Result<Result<Value, CallbackError>, oneshot::error::RecvError>) -> Result<Value, HookError> {
    match replied {
        Err(_) => Err(ended()),
        Ok(Ok(value)) => Ok(value),
        Ok(Err(CallbackError::Threw(message))) => Err(HookError::Threw { message: cut(message), line: None }),
        Ok(Err(CallbackError::Refused(reason))) => Err(HookError::Unavailable { reason }),
    }
}

impl fmt::Debug for Callbacks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Callbacks").finish_non_exhaustive()
    }
}

/// The same channel.
impl PartialEq for Callbacks {
    fn eq(&self, other: &Self) -> bool {
        self.calls.same_channel(&other.calls)
    }
}

impl Eq for Callbacks {}

/// The error of a callback whose session has ended.
fn ended() -> HookError {
    HookError::Unavailable { reason: "the SDK session that holds the callback has ended".to_owned() }
}

/// `message`, at most [`MOST_MESSAGE`] characters of it.
fn cut(message: String) -> String {
    match message.char_indices().nth(MOST_MESSAGE) {
        Some((end, _)) => message[..end].to_owned(),
        None => message,
    }
}

/// A hook runner that sends a `callback:` hook through `callbacks` and every other hook to
/// `runner`. Without `callbacks` a callback fails V5115: only the SDK that wrote it can run it.
struct Routed {
    runner: Option<Arc<dyn HookRunner>>,
    callbacks: Option<Callbacks>,
}

#[async_trait]
impl HookRunner for Routed {
    async fn call(&self, call: HookCall) -> Result<HookOutput, HookError> {
        let Some(id) = call.hook.callback_id() else {
            let Some(runner) = &self.runner else {
                return Err(HookError::Unavailable { reason: "this run has no hook runner".to_owned() });
            };
            return runner.call(call).await;
        };
        let Some(callbacks) = &self.callbacks else {
            return Err(HookError::Unavailable { reason: CALLBACK_ELSEWHERE.to_owned() });
        };
        callbacks.invoke(id, call.input.clone(), call.budget.time).await.map(HookOutput::new)
    }
}

/// `runner`, with each `callback:` hook sent through `callbacks` instead; `None` when there is
/// neither, so the run has no hook runner and the executors say so.
pub fn routed(runner: Option<Arc<dyn HookRunner>>, callbacks: Option<Callbacks>) -> Option<Arc<dyn HookRunner>> {
    if runner.is_none() && callbacks.is_none() {
        return None;
    }
    Some(Arc::new(Routed { runner, callbacks }))
}

#[cfg(test)]
#[path = "callbacks_tests.rs"]
mod tests;
