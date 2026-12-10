//! The run's events on their way to the reporters, and interrupts on their way to the run, while
//! the executor works.

use tokio::sync::mpsc::Receiver;
use vc_executor::{ExecutorError, RunHandle};
use vc_model::Feed;

use crate::reporting::Reporters;
use crate::run::executor_error;
use crate::{EngineError, Interrupts};

/// The run's event feed and the reporters it fans out to.
pub struct Fanout {
    pub feed: Receiver<Feed>,
    pub reporters: Reporters,
}

impl Fanout {
    /// Hands the reporters the events still queued once the run has finished.
    pub async fn drain(&mut self) {
        while let Ok(next) = self.feed.try_recv() {
            self.reporters.on(next).await;
        }
    }
}

/// Waits for the run `handle` started to finish, handing events to the reporters and interrupts
/// to the run as they come.
pub async fn pump(
    handle: Result<RunHandle, ExecutorError>,
    fanout: &mut Fanout,
    interrupts: &mut Interrupts,
) -> Result<vc_executor::RunSummary, EngineError> {
    let handle = handle.map_err(|error| executor_error(&error))?;
    let interrupter = handle.interrupter();
    let finish = handle.finish();
    tokio::pin!(finish);
    loop {
        tokio::select! {
            biased;
            summary = &mut finish => return summary.map_err(|e| executor_error(&e)),
            Some(()) = interrupts.next() => interrupter.interrupt(),
            Some(next) = fanout.feed.recv() => fanout.reporters.on(next).await,
        }
    }
}
