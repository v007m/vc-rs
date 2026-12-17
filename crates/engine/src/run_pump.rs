//! The run's events on their way to the reporters, and interrupts on their way to the run, while
//! the executor works.

use tokio::sync::mpsc::Receiver;
use vc_executor::{ExecutorError, RunHandle};
use vc_model::{Event, Feed, SummaryResult};

use crate::reporting::Reporters;
use crate::run::executor_error;
use crate::{EngineError, Interrupts};

/// The run's event feed, the reporters it fans out to, and the summaries it carried, for the
/// run's report (D1323).
pub struct Fanout {
    pub feed: Receiver<Feed>,
    pub reporters: Reporters,
    pub summaries: Vec<SummaryResult>,
}

impl Fanout {
    /// Hands the reporters the events still queued once the run has finished.
    pub async fn drain(&mut self) {
        while let Ok(next) = self.feed.try_recv() {
            self.on(next).await;
        }
    }

    /// Keeps a summary, then hands `next` to the reporters.
    async fn on(&mut self, next: Feed) {
        if let Feed::Event(sequenced) = &next
            && let Event::SummaryFinished { summary } = &sequenced.event
        {
            self.summaries.push(summary.as_ref().clone());
        }
        self.reporters.on(next).await;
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
            Some(next) = fanout.feed.recv() => fanout.on(next).await,
        }
    }
}
