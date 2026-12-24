//! The run or load run in progress, and the tasks the driver watches: each waited on so a panic
//! reaches the tab that asked, and a feed passed on as updates.

use std::time::Duration;
use tokio::sync::mpsc::{Receiver, Sender};
use tokio::sync::watch;
use tokio::task::{JoinError, JoinHandle};
use vc_engine::{Interrupter, RunFeed};

use crate::screen::{Flight, Update};

/// The interrupts that end a run outright, as `vc run` counts Ctrl-Cs.
pub const INTERRUPTS: usize = 3;
/// What a tab is told when the work it asked for panicked.
pub const PANICKED: &str = "internal error, please report it";

/// The run or load run in progress: which it is, how to interrupt it, its task, which `done`
/// hears the end of, and whether it was asked to stop.
pub struct Running {
    pub kind: Flight,
    pub interrupter: Interrupter,
    pub task: JoinHandle<()>,
    pub done: watch::Receiver<()>,
    pub stopped: bool,
}

impl Running {
    /// Whether its task is over, the wait on its work included.
    pub fn ended(&self) -> bool {
        self.done.has_changed().is_err()
    }

    /// Interrupts the run up to three times, as three Ctrl-Cs do: it is cancelled, then its
    /// grace period ends, then its cleanups are abandoned. It waits `patience` after each,
    /// and aborts the task if it has not ended by then.
    pub async fn wind_down(mut self, patience: Duration) {
        for _ in 0..INTERRUPTS {
            self.interrupter.interrupt();
            if tokio::time::timeout(patience, &mut self.task).await.is_ok() {
                return;
            }
        }
        self.task.abort();
    }
}

/// A task that is aborted when this is dropped, as when the task waiting on it is aborted.
struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Waits on `work` and sends `failed` with why should it panic, so the tab that asked for it
/// is never left waiting; aborting the wait aborts `work`. The receiver hears the wait end.
pub fn watched(
    work: JoinHandle<()>,
    updates: Sender<Update>,
    failed: impl FnOnce(String) -> Update + Send + 'static,
) -> (JoinHandle<()>, watch::Receiver<()>) {
    let (ended, done) = watch::channel(());
    let task = tokio::spawn(async move {
        let _ended = ended;
        let mut work = AbortOnDrop(work);
        if let Err(error) = (&mut work.0).await
            && let Some(reason) = panicked(error)
        {
            updates.send(failed(reason)).await.ok();
        }
    });
    (task, done)
}

/// What a task's panic said, when it panicked rather than being aborted.
fn panicked(error: JoinError) -> Option<String> {
    let payload = error.try_into_panic().ok()?;
    let said = payload.downcast_ref::<&str>().map(|said| (*said).to_owned());
    let said = said.or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_default();
    Some(format!("{PANICKED}: {said}"))
}

/// Passes a watched feed on, each item as `wrap` makes it an update (none drops it), until it
/// ends or the UI stops listening.
pub async fn forward<T>(mut feed: Receiver<T>, updates: &Sender<Update>, wrap: fn(T) -> Option<Update>) {
    while let Some(item) = feed.recv().await {
        if let Some(update) = wrap(item)
            && updates.send(update).await.is_err()
        {
            break;
        }
    }
}

/// A run's feed item as an update, but for its `Done`: a run is ended once, when
/// [`Engine::run`] returns, with its report or why it failed, so a run that fails after its
/// feed ends is never heard ending twice, the second taken for a run started in between.
pub fn ongoing(item: RunFeed) -> Option<Update> {
    (!matches!(item, RunFeed::Done(_))).then_some(Update::Run(item))
}
