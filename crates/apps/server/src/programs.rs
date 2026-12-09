//! The programs one `vc sdk serve` session compiled, by handle (D334). One task owns them and is
//! asked through a channel, so no lock guards them. A compile without errors replaces the
//! programs that are not pinned, as a watch-mode compile replaces the last one; a pinned one
//! stays until it is released. The session holds at most [`MOST_PINNED`] pinned programs.

use std::collections::HashMap;

use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use vc_engine::CompiledProgram;

use crate::{Code, ConnectError};

/// The most pinned programs a session holds.
pub const MOST_PINNED: usize = 64;

/// The longest handle named back in an error: `p` and a `u64`.
const LONGEST: usize = 21;

/// The session's programs: a handle to the task that owns them.
#[derive(Clone)]
pub struct Programs {
    asks: mpsc::UnboundedSender<Ask>,
}

/// What the owner is asked.
enum Ask {
    Keep(CompiledProgram, bool, oneshot::Sender<Option<String>>),
    Find(String, oneshot::Sender<Option<CompiledProgram>>),
    Release(String, oneshot::Sender<bool>),
}

/// The owner's state: each program by handle, with whether it is pinned.
#[derive(Default)]
struct Held {
    next: u64,
    programs: HashMap<String, (CompiledProgram, bool)>,
}

impl Programs {
    /// Starts the owner on `runtime`; once that runtime stops, every ask is `unavailable`.
    pub fn spawn(runtime: &Handle) -> Self {
        let (asks, inbox) = mpsc::unbounded_channel();
        drop(runtime.spawn(own(inbox)));
        Self { asks }
    }

    /// Keeps `program`, pinned or not, and gives its handle. The programs that are not pinned
    /// are dropped first.
    pub async fn keep(&self, program: CompiledProgram, pin: bool) -> Result<String, ConnectError> {
        let (reply, handle) = oneshot::channel();
        self.asks.send(Ask::Keep(program, pin, reply)).map_err(|_| unavailable())?;
        handle.await.map_err(|_| unavailable())?.ok_or_else(|| {
            let reason = format!("the session holds {MOST_PINNED} pinned programs; release one first");
            ConnectError::new(Code::ResourceExhausted, reason)
        })
    }

    /// The program `handle` names.
    pub async fn find(&self, handle: &str) -> Result<CompiledProgram, ConnectError> {
        let (reply, found) = oneshot::channel();
        self.asks.send(Ask::Find(handle.to_owned(), reply)).map_err(|_| unavailable())?;
        found.await.map_err(|_| unavailable())?.ok_or_else(|| unknown(handle))
    }

    /// Drops the program `handle` names.
    pub async fn release(&self, handle: &str) -> Result<(), ConnectError> {
        let (reply, released) = oneshot::channel();
        self.asks.send(Ask::Release(handle.to_owned(), reply)).map_err(|_| unavailable())?;
        if released.await.map_err(|_| unavailable())? { Ok(()) } else { Err(unknown(handle)) }
    }
}

/// The owner: answers each ask in turn until every [`Programs`] is dropped.
async fn own(mut asks: mpsc::UnboundedReceiver<Ask>) {
    let mut held = Held::default();
    while let Some(ask) = asks.recv().await {
        match ask {
            Ask::Keep(program, pin, reply) => drop(reply.send(held.keep(program, pin))),
            Ask::Find(handle, reply) => drop(reply.send(held.find(&handle))),
            Ask::Release(handle, reply) => drop(reply.send(held.programs.remove(&handle).is_some())),
        }
    }
}

impl Held {
    /// The program `handle` names.
    fn find(&self, handle: &str) -> Option<CompiledProgram> {
        self.programs.get(handle).map(|(program, _)| program.clone())
    }

    /// The handle of `program`, kept in place of the programs not pinned; `None` when it is to
    /// be pinned and [`MOST_PINNED`] are.
    fn keep(&mut self, program: CompiledProgram, pin: bool) -> Option<String> {
        if pin && self.programs.values().filter(|(_, pinned)| *pinned).count() >= MOST_PINNED {
            return None;
        }
        self.programs.retain(|_, (_, pinned)| *pinned);
        self.next += 1;
        let handle = format!("p{}", self.next);
        drop(self.programs.insert(handle.clone(), (program, pin)));
        Some(handle)
    }
}

/// The error for a handle the session does not hold, naming it only when it is shaped like one.
fn unknown(handle: &str) -> ConnectError {
    let shaped = handle.len() <= LONGEST
        && handle
            .strip_prefix('p')
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
    let named = if shaped { format!("program `{handle}`") } else { "program".to_owned() };
    ConnectError::new(Code::NotFound, format!("this session holds no {named}; compile it again"))
}

/// The error when the owner has stopped.
fn unavailable() -> ConnectError {
    ConnectError::new(Code::Unavailable, "the session keeps no programs")
}

#[cfg(test)]
#[path = "programs_tests.rs"]
mod tests;
