use std::fs;
use std::time::Duration;

use vc_contracts::engine::v1 as wire;

use super::{Fired, fire, next_minute, settle, spawn};
use crate::engine_fixture::{CONFIG, project};
use crate::history_rpcs::list_runs;

const HOUR: u64 = 3_600_000;

const SCHEDULES: &str = "schedules:\n  - id: nightly\n    cron: 0 2 * * *\n    selectors: [users.crud]\n  - id: onGithub\n    cron: 0 2 * * *\n    runner: githubActions\n  - id: paused\n    cron: 0 2 * * *\n    enabled: false\n  - id: hourly\n    cron: 30 * * * *\n";

fn scheduled() -> (tempfile::TempDir, std::sync::Arc<crate::EngineApi>) {
    let (dir, api) = project();
    fs::write(dir.path().join("vibranium.config.yaml"), format!("{CONFIG}{SCHEDULES}")).unwrap();
    (dir, api)
}

fn of(schedule: &str) -> wire::ListRunsRequest {
    wire::ListRunsRequest { schedule: Some(schedule.to_owned()), ..wire::ListRunsRequest::default() }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_due_schedule_runs_once_and_is_recorded_with_its_schedule() {
    let (_dir, api) = scheduled();
    let started = fire(&api, 2 * HOUR, &mut Fired::default()).await;
    assert_eq!(started, ["nightly"], "neither one left to GitHub Actions, a disabled one nor one due at :30");
    let mut runs = Vec::new();
    for _ in 0..200 {
        runs = list_runs(api.clone(), of("nightly")).await.unwrap().runs;
        if !runs.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let [run] = runs.as_slice() else { panic!("{runs:?}") };
    assert_eq!((run.kind.as_str(), run.schedule.as_deref()), ("run", Some("nightly")));
    assert_eq!(list_runs(api, of("hourly")).await.unwrap().runs, []);
}

#[tokio::test]
async fn a_schedule_still_running_is_not_started_again() {
    let (_dir, api) = scheduled();
    let (held, _run) = vc_engine::interrupts();
    let mut fired = Fired { running: [("nightly".to_owned(), held)].into(), ..Fired::default() };
    assert_eq!(fire(&api, 2 * HOUR, &mut fired).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_project_with_errors_starts_nothing() {
    let (dir, api) = scheduled();
    fs::write(dir.path().join("vibranium.config.yaml"), format!("{CONFIG}{SCHEDULES}  - id: broken\n    cron: soon\n"))
        .unwrap();
    assert_eq!(fire(&api, 2 * HOUR, &mut Fired::default()).await, Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_minute_is_never_fired_twice_on_an_early_wake_or_a_clock_stepped_back() {
    let (_dir, api) = scheduled();
    let mut fired = Fired::default();
    let day = 24 * HOUR;
    let nightly = 30 * day + 2 * HOUR;
    let mut clock = [nightly, nightly, nightly - day, nightly + day].into_iter();
    let mut tick = async |fired: &mut Fired| {
        fired.running.clear();
        fire(&api, clock.next().unwrap(), fired).await
    };
    assert_eq!(tick(&mut fired).await, ["nightly"]);
    assert_eq!(tick(&mut fired).await, Vec::<String>::new(), "woken early, the same minute again");
    assert_eq!(tick(&mut fired).await, Vec::<String>::new(), "the wall clock stepped back a day");
    assert_eq!(tick(&mut fired).await, ["nightly"], "the next day's minute");
}

#[tokio::test]
async fn a_stop_interrupts_the_scheduled_runs_and_waits_for_their_cleanups() {
    let (interrupter, interrupts) = vc_engine::interrupts();
    let (cleaned, done) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(interrupts);
        let _ = cleaned.send(());
    });
    let held = interrupter.clone();
    let fired = Fired { running: [("nightly".to_owned(), interrupter)].into(), tasks: vec![task], ..Fired::default() };
    settle(fired, Duration::from_secs(10)).await;
    let mut done = done;
    assert_eq!(done.try_recv(), Ok(()), "the run's cleanup finished before the stop returned");
    assert!(held.is_finished());
}

#[tokio::test]
async fn a_run_that_will_not_end_is_left_after_the_grace() {
    let task = tokio::spawn(std::future::pending::<()>());
    let fired = Fired { tasks: vec![task], ..Fired::default() };
    let settled = tokio::time::timeout(Duration::from_secs(5), settle(fired, Duration::from_millis(50))).await;
    assert!(settled.is_ok(), "the stop gave up on the run after its grace");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scheduler_keeps_ticking_until_stopped_and_then_ends() {
    let (_dir, api) = scheduled();
    let before = std::sync::Arc::weak_count(&api);
    let scheduler = spawn(std::sync::Arc::downgrade(&api), &tokio::runtime::Handle::current());
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(std::sync::Arc::weak_count(&api), before + 1, "the scheduler is still waiting for its minute");
    let stopped = tokio::time::timeout(Duration::from_secs(5), scheduler.stop()).await;
    assert!(stopped.is_ok());
    let mut count = std::sync::Arc::weak_count(&api);
    for _ in 0..100 {
        if count == before {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        count = std::sync::Arc::weak_count(&api);
    }
    assert_eq!(count, before, "the stopped scheduler has ended and let the API go");
}

#[test]
fn each_tick_waits_for_the_start_of_the_next_minute() {
    assert_eq!(next_minute(0), 60_000);
    assert_eq!(next_minute(59_999), 60_000);
    assert_eq!(next_minute(60_000), 120_000);
    assert_eq!(next_minute(150_001), 180_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scheduled_run_that_has_finished_no_longer_holds_its_schedule() {
    let (_dir, api) = scheduled();
    let (finished, interrupts) = vc_engine::interrupts();
    drop(interrupts);
    let (held, _run) = vc_engine::interrupts();
    let running = [("nightly".to_owned(), finished), ("hourly".to_owned(), held)].into();
    let mut fired = Fired { running, ..Fired::default() };
    assert_eq!(fire(&api, 2 * HOUR, &mut fired).await, ["nightly"]);
    assert!(fired.running.contains_key("hourly"), "a run still going is kept");
}
