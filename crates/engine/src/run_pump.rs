//! The run's events on their way to the reporters, and interrupts on their way to the run, while
//! the executor works.

use tokio::sync::mpsc::Receiver;
use vc_adapter_reporters::Tallies;
use vc_executor::{ExecutorError, RunHandle};
use vc_model::{Event, Feed, Program, SummaryResult, TagRollup, TaggedRun, TestResult};

use crate::reporting::Reporters;
use crate::{EngineError, Interrupts};

/// The run's event feed, the reporters it fans out to, and the summaries it carried, for the
/// run's report (D1323).
pub struct Fanout {
    feed: Receiver<Feed>,
    reporters: Reporters,
    summaries: Vec<SummaryResult>,
    results: Vec<TestResult>,
    tallies: Tallies,
}

/// What the run told besides its totals: its summaries, the rollups `--by-tag` asks for, and
/// those the reports carry: each known namespace present, then the named ones (D1452, D1498);
/// and its totals lines (D1588).
pub struct Told {
    pub summaries: Vec<SummaryResult>,
    pub by_tag: Vec<TagRollup>,
    pub reported: Vec<TagRollup>,
    pub tallies: Vec<String>,
}

impl Fanout {
    /// The fan-out of `feed` to `reporters`, having kept nothing yet.
    pub fn new(feed: Receiver<Feed>, reporters: Reporters) -> Self {
        Self { feed, reporters, summaries: Vec::new(), results: Vec::new(), tallies: Tallies::default() }
    }

    /// The reporters, and what the run told: its summaries, and the rollup of each of `named`
    /// over `program`'s tags, alone and after the known namespaces present (D1452).
    pub fn told(self, program: &Program, named: &[String]) -> (Reporters, Told) {
        let tagged = TaggedRun::of(program, (&self.results, &self.summaries));
        let (by_tag, reported) = (tagged.rollups(named), tagged.rollups(&tagged.namespaces(named)));
        let tallies = self.tallies.lines();
        (self.reporters, Told { summaries: self.summaries, by_tag, reported, tallies })
    }

    /// Hands the reporters the events still queued once the run has finished.
    pub async fn drain(&mut self) {
        while let Ok(next) = self.feed.try_recv() {
            self.on(next).await;
        }
    }

    /// Keeps a summary or a test's result and counts the totals, then hands `next` to the
    /// reporters.
    async fn on(&mut self, next: Feed) {
        if let Feed::Event(sequenced) = &next {
            self.tallies.take(&sequenced.event);
            match &sequenced.event {
                Event::SummaryFinished { summary } => self.summaries.push(summary.as_ref().clone()),
                Event::TestFinished { result } => self.results.push(result.clone()),
                _ => {}
            }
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

/// An action this build cannot run is the user's to avoid; anything else is a bug.
pub fn executor_error(error: &ExecutorError) -> EngineError {
    match error {
        ExecutorError::NoExecutor { .. } => EngineError::Selection {
            reason: error.to_string(),
            help: Some("leave the `script:` action out of the selected tests and lifecycle blocks".to_owned()),
        },
        _ => EngineError::Internal { reason: error.to_string() },
    }
}
