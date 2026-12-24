//! `vc load <scenario>`: a load scenario from a `*.load.yaml` file, run against its profile.

use std::sync::Arc;
use std::time::Duration;

use vc_diagnostics::Code;
use vc_executor::{
    CancelTree, EventBus, ExecutorError, IterationSetup, ModelScoring, ProgramIterations, Redactor, RunOptions,
};
use vc_interfaces::{Random, RunEnd, RunStart, RunSummary};
use vc_loadtest::{Ending, LoadError, LoadOutcome};
use vc_model::{ActionId, ActionKind, FileKind, LoadScenario, Names, Program, RunStatus, SourcePath, Totals};

use crate::load_findings;
use crate::load_live::{self, Live};
use crate::load_report::{self, LoadBreach, LoadEnding};
use crate::load_warnings;
use crate::notify::{self, Alerting};
use crate::plan::{Extra, Prepared};
use crate::plugin_hosts::Hosts;
use crate::run_pump::executor_error;
use crate::secured::Secured;
use crate::{
    Engine, EngineError, Interrupts, LoadReport, LoadRequest, LoadWatch, PlanRequest, SelectRequest, alerts, history,
};

/// The kind a test run is stored and alerted as.
pub const RUN_KIND: &str = "run";
/// The kind a load run is stored and alerted as.
pub const LOAD_KIND: &str = "load";

/// A load run between its plan and its report.
struct Session {
    prepared: Prepared,
    scenario: LoadScenario,
    seed: u64,
    random: Arc<dyn Random>,
    /// The run's root: Ctrl-C cancels it.
    root: CancelTree,
    started_ms: u64,
    /// When the run started by the wall clock, which its length is measured on (#187).
    wall_ms: u64,
    report: LoadReport,
    /// What the run's end sends its alerts with.
    alerting: Option<Alerting>,
    /// The run's redactor, once its inputs are known: what its close masks the kept samples with.
    redactor: Option<Arc<Redactor>>,
}

impl Engine {
    /// Runs the scenario's stages against the program's tests, then judges its thresholds on
    /// the whole run. `beforeRun` and each mixed file's `beforeAll` run once, first; each closed
    /// second is written to the history and sent to `watch.ticks`; each value of
    /// `watch.interrupts` is one Ctrl-C. Call it from within a Tokio runtime.
    ///
    /// # Errors
    ///
    /// The errors of [`Engine::plan`]; [`EngineError::Selection`] when no load file has the
    /// scenario's ID, a threshold cannot be judged or the plan reaches an action this build
    /// cannot run; [`EngineError::Setting`] when the declared secrets cannot be loaded.
    pub async fn load(&self, request: &LoadRequest, watch: LoadWatch) -> Result<LoadReport, EngineError> {
        Box::pin(self.load_run(request, watch)).await
    }

    /// [`Engine::load`]'s work, boxed there: a load run's future is large.
    async fn load_run(&self, request: &LoadRequest, mut watch: LoadWatch) -> Result<LoadReport, EngineError> {
        let mut session = self.load_session(request)?;
        let Some(secured) = self.secured(&mut session.prepared, &mut watch.interrupts).await? else {
            let (exit, ending) = (crate::secured::EXIT_CANCELLED, LoadEnding::Cancelled);
            return Ok(LoadReport { exit, ending, ..session.report });
        };
        session.alerting = self.alerting(&session.prepared, &secured, (LOAD_KIND, None));
        let ticks = watch.ticks.map(|ticks| (ticks, self.gauges()));
        let live = Live::new(Arc::clone(&session.prepared.program), self.load_recording(&mut session), ticks);
        let plugins = self.plugin_hosts(&session.prepared.program, &secured.secrets);
        let given = (secured, &plugins);
        plugins.around(Box::pin(self.load_with((session, live), given, &mut watch.interrupts))).await
    }

    /// [`Engine::load_run`]'s work with the run's `plugins`, which it leaves running.
    async fn load_with(
        &self,
        (mut session, live): (Session, Live),
        (mut secured, plugins): (Secured, &Hosts),
        interrupts: &mut Interrupts,
    ) -> Result<LoadReport, EngineError> {
        let run_id = live.run_id().unwrap_or(0);
        let reached = crate::body_files::reached(&session.prepared.program, &session.prepared.plan);
        let inputs = self.inputs(&session.prepared, (Arc::clone(&session.random), run_id, reached)).await;
        let inputs = inputs.with_secrets(secured.take_secrets()).with_started_at(session.started_ms);
        let models = ModelScoring::standard().for_load();
        let cx = Arc::new(self.action_cx(&session.prepared, ((inputs, plugins, &secured), models)));
        session.redactor = Some(Arc::clone(&cx.redactor));
        let full_checks = session.scenario.full_checks;
        let bus = EventBus::spawn();
        let warnings = load_warnings::Watch::start(&bus);
        let setup = IterationSetup { bus: bus.clone(), cancel: session.root.clone(), full_checks };
        let prepared = ProgramIterations::prepare(cx, Arc::clone(&session.prepared.plan), setup);
        let (outcome, live) = match load_live::forwarding(prepared, interrupts, &session.root).await {
            Ok(iterations) => {
                let measured = load_live::measure(&session.scenario, (Arc::new(iterations), live), &session.random);
                let (outcome, live) = load_live::forwarding(measured, interrupts, &session.root).await;
                (outcome.map(Some), live)
            }
            Err(ExecutorError::SharedFailed { action, message }) => {
                let message = shared_failure(&session.prepared.program, action, &message);
                (Ok(blocked(&mut session, message)), live)
            }
            Err(error) => return Err(executor_error(&error)),
        };
        session.report.notices.extend(warnings.notices(&bus).await);
        self.load_close(session, outcome, live).await
    }

    /// Compiles the project, finds `request`'s scenario and plans its mix tests.
    fn load_session(&self, request: &LoadRequest) -> Result<Session, EngineError> {
        let (program, _) = self.program()?;
        let Some(scenario) = scenario(&program, &request.scenario) else {
            return Err(self.no_scenario(&program, &request.scenario));
        };
        let ids = scenario.mix.iter().filter_map(|entry| program.str(entry.test.sym()).map(str::to_owned)).collect();
        let select = SelectRequest { ids, ..SelectRequest::default() };
        let plan = PlanRequest { select, profiles: request.profiles.clone(), sets: request.sets.clone(), repeat: None };
        let mut prepared = self.prepare(&plan, Extra { seed: request.seed, ..Extra::default() })?;
        prepared.notices.extend(unjudged(&program, &scenario));
        let (seed, random) = (prepared.draw.seed, Arc::clone(&prepared.draw.random));
        let (name, id) = (scenario.name.clone(), request.scenario.clone());
        let report = LoadReport { scenario: id, name, seed, ..LoadReport::default() };
        let (root, started_ms) = (CancelTree::new(RunOptions::default().grace), self.clock.now_ms());
        let wall_ms = self.wall.now_ms();
        Ok(Session {
            prepared,
            scenario,
            seed,
            random,
            root,
            started_ms,
            wall_ms,
            report,
            alerting: None,
            redactor: None,
        })
    }

    /// Starts recording the load run; a history that cannot be opened leaves it unrecorded,
    /// with a notice saying so.
    fn load_recording(&self, session: &mut Session) -> Option<history::Recording> {
        let start = RunStart {
            kind: LOAD_KIND.to_owned(),
            started_ms: session.started_ms,
            profiles: session.prepared.names.clone(),
            selector: session.report.scenario.clone(),
            seed: Some(session.seed),
            vc_version: env!("CARGO_PKG_VERSION").to_owned(),
            ..RunStart::default()
        };
        self.recording(&start)
            .map_err(|error| session.report.notices.push(format!("history: {error}; this run is not recorded")))
            .ok()
    }

    /// Closes the history's run as `outcome` ended and reports it.
    async fn load_close(
        &self,
        mut session: Session,
        outcome: Result<Option<LoadOutcome>, LoadError>,
        mut live: Live,
    ) -> Result<LoadReport, EngineError> {
        let mut report = std::mem::take(&mut session.report);
        report.notices.splice(0..0, session.prepared.notices.drain(..));
        report.run_id = live.run_id();
        let status = match &outcome {
            Ok(Some(outcome)) => load_report::fill(&mut report, &session.prepared.program, outcome),
            Ok(None) | Err(_) => report.status(),
        };
        let (kinds, samples): (Vec<_>, Vec<_>) = live.error_kinds(&session.prepared.program).into_iter().unzip();
        report.error_kinds = kinds;
        report.notices.extend(live.problem.take());
        let (totals, finished_ms) = (iterations(&report), session.started_ms.saturating_add(self.run_ms(&session)));
        let end = RunEnd { status, totals, finished_ms, snapshot: Vec::new() };
        if let Some(recording) = live.recording.take() {
            let samples = load_findings::masked(session.redactor.as_deref(), samples).await;
            let names = Names::new(Arc::clone(&session.prepared.program), &session.prepared.plan);
            let recorded = recording.record(load_findings::rows(&report, &names, samples));
            let closed = recording.close(end, session.prepared.program.config.history.keep).await;
            report.notices.extend(recorded.and(closed).err().map(|error| format!("history: {error}")));
        }
        if outcome.is_ok() {
            let sent = self.load_alerts(&mut session, &report, status).await;
            report.notices.extend(sent);
        }
        outcome.map(|_| report).map_err(|error| load_error(&error))
    }

    /// How long `session`'s run has gone on, by the wall clock.
    fn run_ms(&self, session: &Session) -> u64 {
        self.wall.now_ms().saturating_sub(session.wall_ms)
    }

    /// Sends the alerts of the load run `report` describes, which ended as `status`: `threshold`
    /// with the thresholds breached; `recovered` once a run that recorded iterations breaches none.
    async fn load_alerts(&self, session: &mut Session, report: &LoadReport, status: RunStatus) -> Vec<String> {
        let elapsed = Duration::from_millis(self.run_ms(session));
        let run = RunSummary::new(status, iterations(report)).timed(session.started_ms, elapsed);
        let run = run.profiles(session.prepared.names.clone());
        let breaches = report.breaches.iter().map(breach).collect();
        let ending = alerts::Ending { breaches, ran: report.iterations > 0, ..alerts::Ending::default() };
        notify::send(session.alerting.take(), run, ending).await
    }
}

/// Marks `session`'s report blocked by a shared action's failure, or cancelled when Ctrl-C cut
/// it; no user started.
fn blocked(session: &mut Session, message: String) -> Option<LoadOutcome> {
    let report = &mut session.report;
    if session.root.is_cancelled() {
        (report.ending, report.exit) = (LoadEnding::Cancelled, 130);
    } else {
        (report.ending, report.exit, report.blocked) = (LoadEnding::Blocked, 1, Some(message));
    }
    None
}

/// `V5106: the shared action `seed` failed: …`, the action named by its `id`, else by the api
/// it calls, as a functional run's blocked tests name it.
fn shared_failure(program: &Program, action: ActionId, message: &str) -> String {
    let found = usize::try_from(action.index()).ok().and_then(|at| program.actions.get(at));
    let name = found.and_then(|found| match (found.id, &found.kind) {
        (Some(id), _) => program.str(id).map(str::to_owned),
        (None, ActionKind::Call(api)) => program.str(api.sym()).map(|api| format!("call {api}")),
        _ => None,
    });
    let name = name.unwrap_or_else(|| format!("action {}", action.index()));
    format!("{}: the shared action `{name}` failed: {message}", Code::V5106)
}

/// A load run's totals for the history: its iterations, as passed and failed.
fn iterations(report: &LoadReport) -> Totals {
    let count = |iterations: u64| usize::try_from(iterations).unwrap_or(usize::MAX);
    let passed = count(report.iterations.saturating_sub(report.errors));
    Totals { passed, failed: count(report.errors), ..Totals::default() }
}

/// How an alert names `breached`: its metric, and the test whose threshold it is.
fn breach(breached: &LoadBreach) -> String {
    breached.test.as_ref().map_or_else(|| breached.metric.clone(), |test| format!("{} of {test}", breached.metric))
}

/// The scenario whose load file has the ID `id`.
/// A notice for each mix test with a `summary`: a load run never reduces one (D1321).
fn unjudged(program: &Program, scenario: &LoadScenario) -> Vec<String> {
    let summarised =
        scenario.mix.iter().filter(|entry| program.tests.get(&entry.test).is_some_and(|test| test.summary.is_some()));
    let named = summarised.filter_map(|entry| program.str(entry.test.sym()));
    named.map(|test| format!("{test}'s summary is not judged in a load run")).collect()
}

fn scenario(program: &Program, id: &str) -> Option<LoadScenario> {
    program.loads.values().find(|scenario| program.str(scenario.id.sym()) == Some(id)).cloned()
}

impl Engine {
    /// That no scenario has the ID `id`; the help names the `.yml` file it is in, when one is
    /// passed by (D956), else the scenarios there are.
    fn no_scenario(&self, program: &Program, id: &str) -> EngineError {
        let help = vc_model::yml_renamed(id).or_else(|| self.unread_load(id)).map_or_else(
            || known_scenarios(program),
            |right| format!("{}; rename it to `{right}`", vc_model::YML_NOT_READ),
        );
        EngineError::Selection { reason: format!("no load scenario has the ID `{id}`"), help: Some(help) }
    }

    /// The right name of the `.load.yml` file that would have the ID `id`, when there is one.
    fn unread_load(&self, id: &str) -> Option<String> {
        let found = self.discover().ok()?;
        let renamed = found.assets.iter().filter_map(|path| vc_model::yml_renamed(path.as_str()));
        renamed.filter_map(|right| SourcePath::new(&right).ok()).find_map(|right| {
            let load = FileKind::from_path(&right) == Some(FileKind::Load);
            (load && right.file_id().as_deref() == Some(id)).then(|| right.as_str().to_owned())
        })
    }
}

fn known_scenarios(program: &Program) -> String {
    let known: Vec<&str> = program.loads.values().filter_map(|scenario| program.str(scenario.id.sym())).collect();
    if known.is_empty() {
        "add a load file, such as `load/checkout/peak.load.yaml` (scenario `checkout.peak`)".to_owned()
    } else {
        format!("the scenarios are: {}", known.join(", "))
    }
}

/// A scenario that cannot be judged or picked from is the user's to fix; anything else is a bug.
fn load_error(error: &LoadError) -> EngineError {
    match error {
        LoadError::EmptyMix | LoadError::Threshold { .. } => {
            EngineError::Selection { reason: error.to_string(), help: None }
        }
        _ => EngineError::Internal { reason: error.to_string() },
    }
}

/// The exit code (D127) and history status of a load run that ended as `ending` with
/// `breached` thresholds over the whole run: 130 cancelled, 3 breached, else 0.
pub const fn exit(ending: Ending, breached: bool) -> (u8, RunStatus) {
    match (ending, breached) {
        (Ending::Cancelled, _) => (130, RunStatus::Cancelled),
        (_, true) => (3, RunStatus::Failed),
        _ => (0, RunStatus::Passed),
    }
}

#[cfg(test)]
#[path = "load_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "load_secrets_tests.rs"]
mod secrets_tests;
