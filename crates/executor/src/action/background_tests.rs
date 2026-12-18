use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use vc_interfaces::{CommandRunner, CommandSpec, Secret, Secrets};
use vc_model::{ActionId, ActionKind, ActionOutcome, Background, CommandStep, Failure, OwnerKey, Ready};
use vc_testkit::FakeCommands;

use super::process_fakes::{FakeProcess, Spawner};
use crate::fixture::{self, Fixture};
use crate::{
    ActionExecutors, ActionKindTag, ActionReport, ActionRequest, CommandExecutor, CommandShell, Frame, PendingCleanup,
};

/// A background `serve ${secret.KEY}` that is ready once `ready` holds, within `within`.
fn serving(fixture: &mut Fixture, ready: Ready, within: Duration) -> ActionId {
    let mut step = CommandStep::shell(fixture.template("serve ${secret.KEY}"));
    step.background = Some(Background { ready, within: vc_model::Duration::new(within) });
    fixture.action(ActionKind::Command(Box::new(step)))
}

/// The program, a runner that starts it, and the specs it was given.
type Started = (Arc<FakeProcess>, Arc<dyn CommandRunner>, Receiver<CommandSpec>);

fn spawner(process: FakeProcess) -> Started {
    let (specs, given) = mpsc::channel();
    let process = Arc::new(process);
    (Arc::clone(&process), Arc::new(Spawner { process, specs }), given)
}

/// Runs `action` with `runner` in `frame`, with the secret `KEY` set to `k3y-v4lue`, through `sh`
/// on every host so the quoted line reads the same on Windows.
async fn execute(fixture: Fixture, (action, frame): (ActionId, Frame), runner: Arc<dyn CommandRunner>) -> ActionReport {
    let executor = CommandExecutor::new(runner, PathBuf::from("/project"), Vec::new()).with_shell(CommandShell::POSIX);
    let mut secrets = Secrets::new();
    secrets.insert("KEY", Secret::new("k3y-v4lue"));
    let executors = ActionExecutors::new().with(ActionKindTag::Command, Arc::new(executor));
    let cx = fixture.cx_with(executors, fixture::inputs(&[]).with_secrets(secrets));
    let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame };
    cx.executors.execute(request).await
}

fn failure(report: &ActionReport) -> Option<(&str, &str)> {
    report.outcome.failure().map(|failure: &Failure| (failure.code.as_deref().unwrap_or(""), failure.message.as_str()))
}

fn log(fixture: &Fixture, text: &str) -> Ready {
    Ready::Log(fixture.template(text))
}

#[tokio::test(start_paused = true)]
async fn a_ready_program_passes_and_registers_its_stop_as_the_cleanup() {
    let mut fixture = Fixture::new();
    let ready = log(&fixture, "up on");
    let action = serving(&mut fixture, ready, Duration::from_secs(60));
    let (process, runner, specs) = spawner(FakeProcess { up_at: Some(3), ..FakeProcess::default() });
    let report = execute(fixture, (action, Frame::default()), runner).await;
    assert_eq!(report.outcome, ActionOutcome::Passed);
    let dyn_process: Arc<dyn vc_interfaces::RunningProcess> = process.clone();
    assert_eq!(report.cleanups, [PendingCleanup::stopping(action, dyn_process)]);
    assert_eq!(process.stops(), 0, "it keeps running after the step");
    assert_eq!(specs.try_recv().unwrap().args.last().unwrap(), "serve 'k3y-v4lue'");
}

#[tokio::test(start_paused = true)]
async fn its_cleanup_stops_it_and_a_failed_stop_is_a_v5107_warning() {
    for stuck in [false, true] {
        let mut fixture = Fixture::new();
        let ready = log(&fixture, "up on");
        let action = serving(&mut fixture, ready, Duration::from_secs(60));
        let (process, runner, _) = spawner(FakeProcess { stuck, ..FakeProcess::default() });
        let cleanup = PendingCleanup::stopping(action, process.clone());
        let report = execute(fixture, (action, Frame::default().undoing(&cleanup)), runner).await;
        assert_eq!((&report.outcome, process.stops()), (&ActionOutcome::Passed, 1));
        let warnings: Vec<_> = report.warnings.iter().map(|warning| warning.code.as_deref()).collect();
        assert_eq!(warnings, if stuck { vec![Some("V5107")] } else { vec![] });
    }
}

#[tokio::test(start_paused = true)]
async fn not_ready_within_the_limit_is_v5104_and_the_program_is_stopped() {
    let mut fixture = Fixture::new();
    let ready = log(&fixture, "up on");
    let action = serving(&mut fixture, ready, Duration::from_millis(300));
    let (process, runner, _) = spawner(FakeProcess::default());
    let report = execute(fixture, (action, Frame::default()), runner).await;
    assert_eq!(failure(&report), Some(("V5104", "background `serve '••••'` not ready within 300ms:\nwarming")));
    assert_eq!(report.cleanups, Vec::<PendingCleanup>::new());
    assert_eq!(process.stops(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_default_limit_is_a_minute() {
    let mut fixture = Fixture::new();
    let ready = Ready::Port(fixture.template("8080"));
    let action = serving(&mut fixture, ready, Duration::from_mins(1));
    let (_, runner, _) = spawner(FakeProcess::default());
    let started = tokio::time::Instant::now();
    let report = execute(fixture, (action, Frame::default()), runner).await;
    assert_eq!(failure(&report).map(|(code, _)| code), Some("V5104"));
    assert!(failure(&report).unwrap().1.contains("not ready within 1m"), "{report:?}");
    assert!((Duration::from_mins(1)..Duration::from_secs(61)).contains(&started.elapsed()));
}

#[tokio::test(start_paused = true)]
async fn a_program_that_exits_before_it_is_ready_is_v5110_with_its_last_words() {
    let mut fixture = Fixture::new();
    let ready = Ready::Port(fixture.template("8080"));
    let action = serving(&mut fixture, ready, Duration::from_secs(60));
    let (_, runner, _) = spawner(FakeProcess { exits_at: Some((3, 2)), up_at: Some(5), ..FakeProcess::default() });
    let report = execute(fixture, (action, Frame::default()), runner).await;
    let said = "background `serve '••••'` exited with 2 before it was ready:\nwarming";
    assert_eq!(failure(&report), Some(("V5110", said)));
    assert_eq!(report.cleanups, Vec::<PendingCleanup>::new());
}

#[tokio::test(start_paused = true)]
async fn a_url_with_no_transport_or_a_runner_that_cannot_start_it_runs_nothing() {
    let mut fixture = Fixture::new();
    let ready = Ready::Url(fixture.template("http://localhost:8080/health"));
    let action = serving(&mut fixture, ready, Duration::from_secs(60));
    let (process, runner, specs) = spawner(FakeProcess::default());
    let report = execute(fixture, (action, Frame::default()), runner).await;
    let said = "a `ready.url` needs an HTTP transport, and this run has none";
    assert_eq!(failure(&report), Some(("V5111", said)));
    assert!(specs.try_recv().is_err() && process.stops() == 0);
    let mut fixture = Fixture::new();
    let ready = log(&fixture, "up");
    let action = serving(&mut fixture, ready, Duration::from_secs(60));
    let report = execute(fixture, (action, Frame::default()), Arc::new(FakeCommands::printing("serve", ""))).await;
    assert_eq!(failure(&report).map(|(code, _)| code), Some("V5110"));
    assert!(failure(&report).unwrap().1.contains("background processes are not supported"), "{report:?}");
}
