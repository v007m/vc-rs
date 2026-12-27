//! `vc ui`'s scheduler (D703): at the start of each minute it asks the engine which schedules
//! fire then and runs each one that is not still running from an earlier minute, as a person's
//! `Run` would run it, over the server's own profiles and `--set` values. It takes nothing from a
//! client: what it runs is the compiled config, which a client changes only through a guarded
//! write, and its run passes the same `reports.dir` check as `Run` (D685). Each run is recorded
//! with its schedule and can be stopped with `Cancel` under the handle `schedule-<id>`. The
//! scheduled runs still running are this task's own; it ends when the server's API has gone, or
//! when its [`Scheduler`] is stopped, which interrupts them and waits for their cleanups (D1811).

use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use vc_engine::{DueSchedule, Interrupter, PlanRequest, RunRequest};

use crate::ConnectError;
use crate::engine_api::EngineApi;
use crate::run_notice::{RunKind, RunOutcome};

const MINUTE_MS: u64 = 60_000;

/// How long a stop waits for the interrupted scheduled runs' cleanups before it gives up on them.
const SETTLE: Duration = Duration::from_secs(10);

/// What the scheduler keeps from one minute to the next.
#[derive(Default)]
pub struct Fired {
    /// The scheduled runs still running, by schedule ID.
    running: HashMap<String, Interrupter>,
    /// The tasks of the scheduled runs, until they are seen finished.
    tasks: Vec<JoinHandle<()>>,
    /// The minute each schedule last fired in, by schedule ID: a minute no later is never fired
    /// again, when the timer wakes early or the wall clock steps back (D750).
    last: HashMap<String, u64>,
}

/// The running scheduler of one server: stopping it stops its scheduled runs (D1811).
pub struct Scheduler {
    stop: oneshot::Sender<oneshot::Sender<()>>,
}

impl Scheduler {
    /// Fires no more, interrupts the scheduled runs still running, so their cleanups run, and
    /// waits for them, at most 10 s. Returns at once when the scheduler has already ended.
    pub async fn stop(self) {
        let (settled, done) = oneshot::channel();
        if self.stop.send(settled).is_ok() {
            drop(done.await);
        }
    }
}

/// Starts the scheduler on `runtime`.
pub fn spawn(api: Weak<EngineApi>, runtime: &Handle) -> Scheduler {
    let (stop, stopped) = oneshot::channel();
    drop(runtime.spawn(tick(api, stopped)));
    Scheduler { stop }
}

/// Fires each minute until the API has gone or the scheduler is stopped.
async fn tick(api: Weak<EngineApi>, mut stopped: oneshot::Receiver<oneshot::Sender<()>>) {
    let mut fired = Fired::default();
    loop {
        let now = now_ms();
        let minute = next_minute(now);
        tokio::select! {
            () = tokio::time::sleep(Duration::from_millis(minute.saturating_sub(now))) => {}
            stop = &mut stopped => {
                settle(fired, SETTLE).await;
                if let Ok(settled) = stop {
                    let _ = settled.send(());
                }
                return;
            }
        }
        let Some(api) = api.upgrade() else { return };
        drop(fire(&api, minute, &mut fired).await);
    }
}

/// Interrupts every run in `fired` and waits for their tasks, at most `grace`.
pub async fn settle(fired: Fired, grace: Duration) {
    for run in fired.running.values() {
        run.interrupt();
    }
    let ended = async {
        for task in fired.tasks {
            drop(task.await);
        }
    };
    drop(tokio::time::timeout(grace, ended).await);
}

/// Starts each schedule due in the minute that starts at `minute_ms`, not still running and not
/// fired in that minute or a later one; the IDs of those started. A project with errors starts
/// none that minute.
pub async fn fire(api: &Arc<EngineApi>, minute_ms: u64, fired: &mut Fired) -> Vec<String> {
    fired.running.retain(|_, run| !run.is_finished());
    fired.tasks.retain(|task| !task.is_finished());
    let Ok(due) = api.blocking(move |engine| engine.due_schedules(minute_ms)).await else { return Vec::new() };
    let mut started = Vec::new();
    for schedule in due {
        let again = fired.last.get(&schedule.id).is_some_and(|last| minute_ms <= *last);
        if again || fired.running.contains_key(&schedule.id) {
            continue;
        }
        let id = schedule.id.clone();
        let _earlier = fired.last.insert(id.clone(), minute_ms);
        if let Ok((run, task)) = start(api, schedule).await {
            drop(fired.running.insert(id.clone(), run));
            fired.tasks.push(task);
            started.push(id);
        }
    }
    started
}

/// Starts `due`'s run on a task of its own; what stops it.
async fn start(api: &Arc<EngineApi>, due: DueSchedule) -> Result<(Interrupter, JoinHandle<()>), ConnectError> {
    let (profiles, sets) = api.layers(due.profiles, Vec::new())?;
    let plan = PlanRequest { select: due.select, repeat: None, profiles, sets };
    let (interrupter, interrupts) = vc_engine::interrupts();
    // A refused handle is ignored, which is safe (D1013). Every refusal but one cannot happen:
    // - a bad handle: V2323 makes each `id` a camelCase word of at most 55 characters, so
    //   `schedule-<id>` is a valid handle, and a project with errors starts nothing (`fire`);
    // - this schedule's previous run: it holds the handle only while `fire` skips the schedule
    //   as running, both by `Interrupter::is_finished`;
    // - no keeper of the runs: only once the API's runtime has stopped, when no `Run` gets one.
    // What is left is a client `Run` that named itself `schedule-<id>`: `Cancel` under that
    // handle then stops the client's own run, and this one stops with the server. Nothing
    // watches a scheduled run to be told.
    let _cancelable = api.runs().open(&format!("schedule-{}", due.id), &interrupter).await;
    let notice = api.notices().started(RunKind::Scheduled, due.id.clone());
    let request = RunRequest { plan, schedule: Some(due.id), ..RunRequest::default() };
    let api = Arc::clone(api);
    let task = tokio::spawn(async move {
        let ran = api.blocking(move |engine| Handle::current().block_on(engine.run(&request, interrupts))).await;
        let (outcome, run) = ran.map_or((RunOutcome::Error, None), |ran| (RunOutcome::from_exit(ran.exit), ran.run));
        notice.ended(outcome, run);
    });
    Ok((interrupter, task))
}

/// The start of the minute after the one `now_ms` is in, in milliseconds since the Unix epoch.
const fn next_minute(now_ms: u64) -> u64 {
    (now_ms / MINUTE_MS + 1) * MINUTE_MS
}

/// Now, in milliseconds since the Unix epoch.
fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "scheduler_tests.rs"]
mod tests;
