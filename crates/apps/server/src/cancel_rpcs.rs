//! `Cancel` (D551–D553): stops a running `Run` that the client named with its `handle`. `stop`
//! is one Ctrl-C: work in flight gets its grace period and the cleanups run (a second `stop`
//! ends the grace period). `abandon` is the third Ctrl-C at once: the cleanups still to run
//! are abandoned. The running runs are known by their handles, which a task of their own keeps
//! and looks up, so no state is shared; a run that has returned is forgotten at the next ask. A
//! cancel sent together with its run can reach the keeper first: it waits up to [`OPENING`]
//! for the run to open (D1066). A cancel for a handle whose run has returned is `not_found` at
//! once, so a late cancel never stops a later run that reuses the handle (D1068).

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use vc_contracts::engine::v1 as wire;
use vc_engine::Interrupter;

use crate::engine_api::{EngineApi, Rpcs};
use crate::{Code, ConnectError};

/// The longest handle a run takes.
const LONGEST: usize = 64;
/// How long a cancel waits for a run with its handle to open, and how many cancels may wait.
const OPENING: Duration = Duration::from_secs(1);
const WAITING: usize = 64;
/// How many handles of runs that have returned the keeper remembers.
const RETURNED: usize = 256;

/// Serves `Cancel`.
pub fn register(rpcs: Rpcs) -> Rpcs {
    rpcs.unary("Cancel", cancel)
}

/// The running runs, by handle, which a task of their own keeps.
pub struct Runs {
    asks: mpsc::UnboundedSender<Ask>,
}

/// What the keeper of the runs is asked.
enum Ask {
    /// Keep a new run's interrupter under this handle; whether the handle was free.
    Open(String, Interrupter, oneshot::Sender<bool>),
    /// The run with this handle, while it runs, or once it opens.
    Find(String, oneshot::Sender<Interrupter>),
}

impl Runs {
    /// The runs, kept by a task on `runtime`; once it stops, no run is kept.
    pub fn spawn(runtime: &Handle) -> Self {
        let (asks, inbox) = mpsc::unbounded_channel();
        drop(runtime.spawn(keep(inbox)));
        Self { asks }
    }

    /// Keeps `interrupter` as the run `handle`'s until the run returns; an empty handle is not
    /// kept, so only closing its stream stops that run. A handle that is not one, or that a
    /// running run already holds, is refused.
    pub(crate) async fn open(&self, handle: &str, interrupter: &Interrupter) -> Result<(), ConnectError> {
        if handle.is_empty() {
            return Ok(());
        }
        named(handle)?;
        let unavailable = || ConnectError::new(Code::Unavailable, "the server keeps no runs to cancel");
        let (reply, free) = oneshot::channel();
        self.asks.send(Ask::Open(handle.to_owned(), interrupter.clone(), reply)).map_err(|_| unavailable())?;
        if free.await.map_err(|_| unavailable())? {
            return Ok(());
        }
        Err(ConnectError::new(Code::AlreadyExists, format!("a run `{handle}` is already running")))
    }

    /// The running run `handle`, or the one that opens with it within [`OPENING`]; none at once
    /// for a handle whose run has returned.
    async fn find(&self, handle: String) -> Option<Interrupter> {
        if handle.is_empty() {
            return None;
        }
        let (reply, found) = oneshot::channel();
        self.asks.send(Ask::Find(handle, reply)).ok()?;
        tokio::time::timeout(OPENING, found).await.ok()?.ok()
    }
}

/// Refuses a handle that is longer than [`LONGEST`] or holds more than ASCII letters, digits,
/// `-` and `_`.
fn named(handle: &str) -> Result<(), ConnectError> {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    if handle.len() <= LONGEST && handle.bytes().all(allowed) {
        return Ok(());
    }
    let reason = format!("a run's `handle` is at most {LONGEST} ASCII letters, digits, `-` and `_`");
    Err(ConnectError::new(Code::InvalidArgument, reason))
}

/// Answers `asks` until the API that asks them has gone.
async fn keep(mut asks: mpsc::UnboundedReceiver<Ask>) {
    let mut kept = Kept::default();
    while let Some(ask) = asks.recv().await {
        kept.answer(ask);
    }
}

/// The running runs by handle, the finds waiting for a run to open and the handles of the runs
/// that have returned since, the oldest first.
#[derive(Default)]
struct Kept {
    running: HashMap<String, Interrupter>,
    waiting: VecDeque<(String, oneshot::Sender<Interrupter>)>,
    returned: VecDeque<String>,
}

impl Kept {
    /// Answers `ask`, once the runs that have returned and the finds that gave up are dropped.
    fn answer(&mut self, ask: Ask) {
        self.forget_returned();
        self.waiting.retain(|(_, reply)| !reply.is_closed());
        match ask {
            Ask::Open(handle, run, reply) => {
                reply.send(self.open(handle, run)).ok();
            }
            Ask::Find(handle, reply) => self.find(handle, reply),
        }
    }

    /// Drops the runs that have returned and remembers their handles; past [`RETURNED`], the
    /// oldest is forgotten.
    fn forget_returned(&mut self) {
        for (handle, _) in self.running.extract_if(|_, run| run.is_finished()) {
            if self.returned.len() == RETURNED {
                drop(self.returned.pop_front());
            }
            self.returned.push_back(handle);
        }
    }

    /// Keeps `run` as `handle`'s and hands it to the finds waiting for it; whether `handle` was
    /// free.
    fn open(&mut self, handle: String, run: Interrupter) -> bool {
        if self.running.contains_key(&handle) {
            return false;
        }
        self.returned.retain(|named| *named != handle);
        let (waited, others) = std::mem::take(&mut self.waiting).into_iter().partition(|(named, _)| *named == handle);
        self.waiting = others;
        for (_, reply) in waited {
            reply.send(run.clone()).ok();
        }
        drop(self.running.insert(handle, run));
        true
    }

    /// Answers with the running run `handle`, or keeps `reply` until one opens; a handle whose
    /// run has returned is answered at once with none. Past [`WAITING`] finds, the oldest gives
    /// up.
    fn find(&mut self, handle: String, reply: oneshot::Sender<Interrupter>) {
        if let Some(run) = self.running.get(&handle) {
            reply.send(run.clone()).ok();
            return;
        }
        if self.returned.contains(&handle) {
            return;
        }
        if self.waiting.len() == WAITING {
            drop(self.waiting.pop_front());
        }
        self.waiting.push_back((handle, reply));
    }
}

/// Stops the running run `request.run`, or the one that opens with it within [`OPENING`], at
/// `request.level`; the run's own stream tells how it ended.
async fn cancel(api: Arc<EngineApi>, request: wire::CancelRequest) -> Result<wire::CancelResponse, ConnectError> {
    let level = request.level();
    if level == wire::CancelLevel::Unspecified {
        return Err(ConnectError::new(Code::InvalidArgument, "say `level`: `stop` or `abandon`"));
    }
    named(&request.run)?;
    let gone = ConnectError::new(Code::NotFound, format!("no run `{}` is running", request.run));
    let run = api.runs().find(request.run).await.ok_or(gone)?;
    if level == wire::CancelLevel::Abandon {
        run.abandon();
    } else {
        run.interrupt();
    }
    Ok(wire::CancelResponse {})
}

#[cfg(test)]
#[path = "cancel_rpcs_tests.rs"]
mod tests;
