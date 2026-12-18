//! Background `command:` steps (D1149): the program starts, the step waits until it is ready,
//! and the owner's cleanup stops it. Not ready in time, or gone before it is, the step fails and
//! the program is stopped at once.

use std::time::Duration;

use tokio::time::Instant;
use vc_diagnostics::Code;
use vc_interfaces::{CommandOutput, CommandRunner, CommandSpec, RunningProcess};
use vc_model::{ActionId, Failure};

use super::command::{ended, not_run, tail};
use crate::{ActionReport, PendingCleanup, Redactor, Stopper};

#[cfg(test)]
#[path = "process_fakes.rs"]
mod process_fakes;
#[path = "ready.rs"]
mod ready;

pub use ready::{Readiness, readiness};

/// How often the step looks again whether the program is ready.
const POLL: Duration = Duration::from_millis(100);

/// How long a stop waits after `SIGTERM` before it kills; also how far past `within` the step
/// may run while a look at its readiness hangs.
pub const GRACE: Duration = Duration::from_secs(5);

/// What a background start waits for, and how its failures read.
pub struct Wait<'a> {
    /// What tells it is ready.
    pub ready: Box<dyn Readiness>,
    /// How long it may take.
    pub within: Duration,
    /// The command as written in failures, masked.
    pub shown: String,
    /// Masks what the program wrote before a failure shows it.
    pub redactor: &'a Redactor,
}

/// How a wait for readiness ended.
enum Waited {
    Ready,
    Exited,
    Late,
}

/// Starts `spec` with `runner` and waits until it is ready; the report registers its stop as
/// `action`'s cleanup. Not ready within the limit it is stopped (V5104); gone before it is
/// ready, it fails with its exit (V5110).
pub async fn start(
    runner: &dyn CommandRunner,
    (spec, action): (&CommandSpec, ActionId),
    wait: Wait<'_>,
) -> ActionReport {
    let process = match runner.spawn(spec).await {
        Ok(process) => process,
        Err(error) => return ActionReport::failed(not_run(&error)),
    };
    let looked = tokio::time::timeout(wait.within + GRACE, waiting(&*process, &*wait.ready, wait.within)).await;
    match looked.unwrap_or(Waited::Late) {
        Waited::Ready => {
            ActionReport { cleanups: vec![PendingCleanup::stopping(action, process)], ..ActionReport::passed() }
        }
        Waited::Exited => ActionReport::failed(gone(&wait, &process.so_far())),
        Waited::Late => {
            let output = process.stop(Duration::ZERO).await.unwrap_or_else(|_| process.so_far());
            ActionReport::failed(late(&wait, &output))
        }
    }
}

/// Looks every [`POLL`] until `process` is ready, has exited, or `within` has passed.
async fn waiting(process: &dyn RunningProcess, ready: &dyn Readiness, within: Duration) -> Waited {
    let deadline = Instant::now() + within;
    loop {
        if !process.running() {
            return Waited::Exited;
        }
        if ready.holds(process).await {
            return Waited::Ready;
        }
        if Instant::now() >= deadline {
            return Waited::Late;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Stops the program `stopper` holds, `SIGTERM` first; a stop that fails passes with a V5107
/// warning, since the cleanup did all it could.
pub async fn stop(stopper: &Stopper, action: ActionId) -> ActionReport {
    match stopper.0.stop(GRACE).await {
        Ok(_) => ActionReport::passed(),
        Err(error) => {
            let warning = Failure::new(format!("the background command was not stopped: {error}"));
            ActionReport {
                warnings: vec![warning.with_code(Code::V5107.to_string()).at(action)],
                ..ActionReport::passed()
            }
        }
    }
}

/// The V5104 failure of a program not ready within `wait.within`.
fn late(wait: &Wait<'_>, output: &CommandOutput) -> Failure {
    let within = vc_model::Duration::new(wait.within);
    failure(wait, &format!("background `{}` not ready within {within}", wait.shown), output)
        .with_code(Code::V5104.to_string())
}

/// The V5110 failure of a program that ended before it was ready.
fn gone(wait: &Wait<'_>, output: &CommandOutput) -> Failure {
    let said = format!("background `{}` {} before it was ready", wait.shown, ended(output));
    failure(wait, &said, output).with_code(Code::V5110.to_string())
}

/// `said`, then the last lines `output` holds, masked.
fn failure(wait: &Wait<'_>, said: &str, output: &CommandOutput) -> Failure {
    let tail = tail(output);
    let message = if tail.is_empty() { said.to_owned() } else { format!("{said}:\n{tail}") };
    Failure::new(wait.redactor.text(&message))
}

/// The command as a failure shows it: a shell line as written, else the program and its
/// arguments, each masked by `redactor`.
#[must_use]
pub fn shown(spec: &CommandSpec, shell: bool, redactor: &Redactor) -> String {
    let words = if shell {
        spec.args.last().cloned().unwrap_or_default()
    } else {
        std::iter::once(&spec.program).chain(&spec.args).cloned().collect::<Vec<_>>().join(" ")
    };
    redactor.text(&words)
}

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;
