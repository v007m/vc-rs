//! Carries out what the tabs ask of the engine, each on a task of its own, and sends what
//! comes back as updates; the UI never waits on the engine.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{self, Receiver, Sender};
use vc_engine::{
    CallRequest, Changes, Engine, EngineError, LoadRequest, LoadWatch, RunFeed, RunRequest, RunWatch, interrupts,
};

use crate::driver_call::{apis, called};
use crate::driver_edit::{drafted_edit, opened, saved, sources};
use crate::driver_explore::{edited, explain, explore};
use crate::driver_history::{compare, history, stored};
use crate::driver_import::{draft, written};
use crate::driver_load::scenarios;
use crate::driver_run::{INTERRUPTS, Running, forward, ongoing, watched};
use crate::screen::{Ask, Flight, Update};

/// Feed items the run may get ahead of the UI by before it drops some (counted as missed).
const FEED: usize = 4_096;
/// Load seconds the run may get ahead of the UI by before it drops some.
const TICKS: usize = 64;
/// Why a run or load run was not started.
const BUSY: &str = "a run or load run is in progress: x on its tab stops it";
/// How long a run or load run asked for waits, off the UI, on the last one's task to return,
/// as it does just after its feed's end, before it is refused.
const SETTLE: Duration = Duration::from_millis(250);
/// Runs or load runs that waited on the last one and may be carried out again, ahead of the UI.
const RETRIES: usize = 8;
/// How long quitting waits on the run in progress after each interrupt.
const PATIENCE: Duration = Duration::from_secs(5);

/// The engine side of the UI.
pub struct Driver {
    engine: Arc<Engine>,
    base: Arc<Path>,
    updates: Sender<Update>,
    running: Option<Running>,
    retry: Sender<Ask>,
    retried: Receiver<Ask>,
    /// The window the Explore tab last asked for, which the read after a skip or an edit keeps.
    explored: Option<Duration>,
}

impl Driver {
    /// A driver for `engine`, sending what comes back into `updates`; a typed path starts
    /// from `base`.
    pub fn new(engine: Engine, base: PathBuf, updates: Sender<Update>) -> Self {
        let (retry, retried) = mpsc::channel(RETRIES);
        Self { engine: Arc::new(engine), base: base.into(), updates, running: None, retry, retried, explored: None }
    }

    /// Carries out `ask` without waiting on it. A run or load run asked for while the last one
    /// is still returning is handed back by [`Driver::retried`] once it has, to be carried out
    /// again, or refused should that take longer than [`SETTLE`].
    pub fn carry(&mut self, ask: Ask) {
        let Some(ask) = self.settled(ask) else { return };
        match ask {
            Ask::Run(request) => self.start(*request),
            Ask::Stop(kind) => self.stop(kind),
            Ask::Stored(run) => self.read(Update::StoredFailed, move |engine| vec![stored(engine, run)]),
            Ask::History(filter) => self.read(Update::HistoryFailed, move |engine| vec![history(engine, &filter)]),
            Ask::Compare { before, after } => self.read(
                move |reason| Update::CompareFailed { before, after, reason },
                move |engine| vec![compare(engine, before, after)],
            ),
            Ask::Explore => self.explore(None),
            Ask::ExploreChanged(window) => self.explore(Some(window)),
            Ask::Explain { id, profiles } => {
                let asked = id.clone();
                let failed = move |reason| Update::ExplainFailed { id: asked, reason };
                self.read(failed, move |engine| vec![explain(engine, id, profiles)]);
            }
            Ask::Skip(request) => self.quarantine((request.target.clone(), true), move |engine| engine.skip(&request)),
            Ask::Unskip(target) => self.quarantine((target.clone(), false), move |engine| engine.unskip(&target)),
            Ask::Scenarios => self.read(Update::ScenariosFailed, |engine| vec![scenarios(engine)]),
            Ask::Load(request) => self.load(request),
            Ask::Import(request) => {
                let base = Arc::clone(&self.base);
                self.read(Update::ImportFailed, move |engine| vec![draft(engine, &base, *request)]);
            }
            Ask::Write(changes) => self.read(Update::ImportFailed, move |engine| vec![written(engine, &changes)]),
            Ask::Open(path) => self.read(Update::EditFailed, move |engine| vec![opened(engine, path)]),
            Ask::Edit(request) => self.read(Update::EditFailed, move |engine| vec![drafted_edit(engine, &request)]),
            Ask::Source(paths) => self.source(paths),
            Ask::Apis => self.read(Update::ApisFailed, |engine| vec![apis(engine)]),
            Ask::Call(request) => self.call(*request),
            Ask::Copy(_) => {}
            Ask::Save(changes) => {
                let window = self.explored;
                self.read(Update::EditFailed, move |engine| saved(engine, &changes, window));
            }
        }
    }

    /// Reads the files at `paths` for the test view's excerpts; each one fails alike when the
    /// read does.
    /// Sends `request` on a task of its own; a call may go while a run does.
    fn call(&self, request: CallRequest) {
        let (engine, updates) = (Arc::clone(&self.engine), self.updates.clone());
        let work = tokio::spawn(async move {
            updates.send(called(&engine, &request).await).await.ok();
        });
        drop(watched(work, self.updates.clone(), |reason| Update::CallFailed { reason, help: None }));
    }

    fn source(&self, paths: Vec<String>) {
        let asked = paths.clone();
        let failed =
            move |reason: String| Update::Sources(asked.into_iter().map(|path| (path, Err(reason.clone()))).collect());
        self.read(failed, move |engine| vec![sources(engine, paths)]);
    }

    /// Reads the project's apis and tests for the Explore tab, in the files changed in the last
    /// `window` when one is given, and keeps `window` for the reads after a skip or an edit.
    fn explore(&mut self, window: Option<Duration>) {
        self.explored = window;
        self.read(Update::ExploreFailed, move |engine| vec![explore(engine, window)]);
    }

    /// Writes what `write` drafts, the skip or unskip of `target`, then reads the project again.
    fn quarantine(
        &self,
        (target, skipped): (String, bool),
        write: impl FnOnce(&Engine) -> Result<Changes, EngineError> + Send + 'static,
    ) {
        let window = self.explored;
        self.read(Update::SkipFailed, move |engine| edited(engine, write(engine), (target, skipped, window)));
    }

    /// Reads or writes the project or the history on a blocking thread, as file reads and
    /// SQLite do, and sends back the updates `read` makes of it, or `failed` should it panic.
    fn read(
        &self,
        failed: impl FnOnce(String) -> Update + Send + 'static,
        read: impl FnOnce(&Engine) -> Vec<Update> + Send + 'static,
    ) {
        let (engine, updates) = (Arc::clone(&self.engine), self.updates.clone());
        let work = tokio::task::spawn_blocking(move || {
            for update in read(&engine) {
                if updates.blocking_send(update).is_err() {
                    break;
                }
            }
        });
        drop(watched(work, self.updates.clone(), failed));
    }

    /// A run or load run that waited on the last one to return, to be carried out again.
    pub async fn retried(&mut self) -> Option<Ask> {
        self.retried.recv().await
    }

    /// Ends the run in progress, if any, as Ctrl-C ends `vc run`: the first interrupt gives
    /// work in flight its grace period and runs the cleanups; each [`PATIENCE`] it is still
    /// going, the next interrupt hurries it, and after the third it is abandoned. Drop the
    /// updates' receiver first, so nothing waits for the UI meanwhile.
    pub async fn finish(self) {
        if let Some(running) = self.running {
            running.wind_down(PATIENCE).await;
        }
    }

    /// Whether a run or a load run is in progress.
    pub fn busy(&self) -> bool {
        self.running.as_ref().is_some_and(|running| !running.task.is_finished())
    }

    /// `ask`, when it can be carried out now: it is not a run or load run, or none is in
    /// progress. Otherwise a task waits up to [`SETTLE`] for the one in progress to return, then
    /// hands `ask` back through [`Driver::retried`], or sends back why it is refused: a tab that
    /// asked for one is never left waiting on it, nor is the UI.
    fn settled(&self, ask: Ask) -> Option<Ask> {
        let refused: fn(String) -> Update = match &ask {
            Ask::Run(_) => Update::RunFailed,
            Ask::Load(_) => Update::LoadFailed,
            _ => return Some(ask),
        };
        let Some(running) = self.running.as_ref().filter(|running| !running.ended()) else { return Some(ask) };
        let (mut done, retry, updates) = (running.done.clone(), self.retry.clone(), self.updates.clone());
        tokio::spawn(async move {
            if tokio::time::timeout(SETTLE, done.changed()).await.is_ok() {
                retry.send(ask).await.ok();
            } else {
                updates.send(refused(BUSY.to_owned())).await.ok();
            }
        });
        None
    }

    /// Interrupts the run or load run in progress when it is a `kind`: once, as one Ctrl-C
    /// does; asked again, as many more times as end it outright, its cleanups abandoned.
    fn stop(&mut self, kind: Flight) {
        let Some(running) = self.running.as_mut().filter(|running| running.kind == kind) else { return };
        let times = if running.stopped { INTERRUPTS - 1 } else { 1 };
        running.stopped = true;
        for _ in 0..times {
            running.interrupter.interrupt();
        }
    }

    /// Starts a watched run; none is in progress.
    fn start(&mut self, mut request: RunRequest) {
        let (watch, feed) = mpsc::channel(FEED);
        request.watch = Some(RunWatch::new(watch));
        let (interrupter, interrupts) = interrupts();
        let (engine, updates) = (Arc::clone(&self.engine), self.updates.clone());
        let work = tokio::spawn(async move {
            let run = async move { engine.run(&request, interrupts).await };
            let (ran, ()) = tokio::join!(run, forward(feed, &updates, ongoing));
            let end = ran
                .map_or_else(|error| Update::RunFailed(error.to_string()), |report| Update::Run(RunFeed::Done(report)));
            updates.send(end).await.ok();
        });
        let (task, done) = watched(work, self.updates.clone(), Update::RunFailed);
        self.running = Some(Running { kind: Flight::Run, interrupter, task, done, stopped: false });
    }

    /// Starts a load run with its seconds watched; none is in progress.
    fn load(&mut self, request: LoadRequest) {
        let (ticks, heard) = mpsc::channel(TICKS);
        let (interrupter, interrupts) = interrupts();
        let (engine, updates) = (Arc::clone(&self.engine), self.updates.clone());
        let work = tokio::spawn(async move {
            let load = async move { engine.load(&request, LoadWatch { interrupts, ticks: Some(ticks) }).await };
            let (loaded, ()) = tokio::join!(load, forward(heard, &updates, |tick| Some(Update::Load(tick))));
            let update = loaded
                .map_or_else(|error| Update::LoadFailed(error.to_string()), |report| Update::Loaded(Box::new(report)));
            updates.send(update).await.ok();
        });
        let (task, done) = watched(work, self.updates.clone(), Update::LoadFailed);
        self.running = Some(Running { kind: Flight::Load, interrupter, task, done, stopped: false });
    }
}

#[cfg(test)]
#[path = "driver_tests.rs"]
mod tests;
