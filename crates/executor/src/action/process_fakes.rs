//! A scripted background program and a runner that starts it, for the tests of background
//! `command:` steps. Nothing runs: each look at the program moves its script on by one.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use vc_interfaces::{CommandError, CommandOutput, CommandRunner, CommandSpec, RunningProcess};

/// A background program that says `up` and listens from look `up_at` on, and exits with
/// `exits` at look `exits_at`.
#[derive(Default)]
pub struct FakeProcess {
    /// The look from which it is ready; `None` never.
    pub up_at: Option<usize>,
    /// The look at which it exits, and how; `None` never.
    pub exits_at: Option<(usize, i32)>,
    /// Whether its stop fails.
    pub stuck: bool,
    /// How many times it was looked at.
    pub looks: AtomicUsize,
    /// How many times it was stopped.
    pub stops: AtomicUsize,
    /// Whether a stop ended it.
    pub stopped: AtomicBool,
}

impl FakeProcess {
    /// How many times it was stopped.
    pub fn stops(&self) -> usize {
        self.stops.load(Ordering::SeqCst)
    }

    fn up(&self) -> bool {
        self.up_at.is_some_and(|at| self.looks.load(Ordering::SeqCst) >= at)
    }

    fn ended(&self) -> bool {
        let looks = self.looks.load(Ordering::SeqCst);
        self.exits_at.is_some_and(|(at, _)| looks >= at) || self.stopped.load(Ordering::SeqCst)
    }
}

impl fmt::Debug for FakeProcess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FakeProcess").finish_non_exhaustive()
    }
}

#[async_trait]
impl RunningProcess for FakeProcess {
    fn so_far(&self) -> CommandOutput {
        let mut output = CommandOutput::new(None, if self.up() { "booting\nup on 8080\n" } else { "booting\n" });
        output.stderr = b"warming\n".to_vec();
        if self.ended() {
            output.status = self.exits_at.map(|(_, code)| code);
        }
        output
    }

    fn running(&self) -> bool {
        self.looks.fetch_add(1, Ordering::SeqCst);
        !self.ended()
    }

    async fn listening(&self, port: u16) -> bool {
        port == 8080 && self.up()
    }

    async fn stop(&self, _grace: Duration) -> Result<CommandOutput, CommandError> {
        self.stops.fetch_add(1, Ordering::SeqCst);
        if self.stuck {
            return Err(CommandError::Failed { program: "serve".into(), reason: "it would not die".into() });
        }
        self.stopped.store(true, Ordering::SeqCst);
        Ok(self.so_far())
    }
}

/// A runner whose `spawn` hands out `process`, and that keeps the last spec it was given.
#[derive(Debug)]
pub struct Spawner {
    pub process: Arc<FakeProcess>,
    pub specs: std::sync::mpsc::Sender<CommandSpec>,
}

#[async_trait]
impl CommandRunner for Spawner {
    async fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, CommandError> {
        Err(CommandError::NotFound { program: spec.program.clone() })
    }

    async fn spawn(&self, spec: &CommandSpec) -> Result<Arc<dyn RunningProcess>, CommandError> {
        self.specs.send(spec.clone()).ok();
        Ok(Arc::clone(&self.process) as Arc<dyn RunningProcess>)
    }
}
