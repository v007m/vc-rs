//! Sends the `alerts` notices when a run ends. A channel that cannot be built or does not take
//! the notice is a V5117 notice; it never changes the run's result.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use vc_diagnostics::Code;
use vc_interfaces::{
    Environment, HistoryReader, Notice, NotifierFactory, RunFilter, RunRow, RunSummary, Secrets, Transport,
};
use vc_model::{Alert, AlertChannel, AlertTrigger, Namespace, Program, RunStatus, Totals};
use vc_template::{PipeRegistry, RenderError, Renderer};

use crate::Engine;
use crate::alerts::{self, Ending, Finished};
use crate::load::RUN_KIND;
use crate::plan::Prepared;
use crate::restricted::{Read, Restricted, env_value, secret_value};
use crate::secured::Secured;

/// How many stored runs are searched for the previous one.
const LOOKBACK: usize = 50;

/// What a run's end needs to send its alerts.
pub struct Alerting {
    program: Arc<Program>,
    /// The config's `alerts`, and a failure rule for the starting schedule's `notify` (D702).
    rules: Vec<Alert>,
    project: String,
    root: PathBuf,
    previous: Option<RunStatus>,
    senders: Senders,
}

/// Builds each channel's notifier from its settings, `${secret.…}` and `${env.…}` filled in.
pub struct Senders {
    factory: Arc<dyn NotifierFactory>,
    secrets: Secrets,
    environment: Arc<dyn Environment>,
}

impl Engine {
    /// What the end of a run of `prepared`, of `kind` (`run` or `load`) and started by
    /// `schedule` if one did, sends its alerts with, over `secured`'s transport; `None` when there
    /// is no rule to send. Call it before the run begins in the history: the previous run it reads
    /// is the last one stored.
    pub(crate) fn alerting(
        &self,
        prepared: &Prepared,
        secured: &Secured,
        (kind, schedule): (&str, Option<&str>),
    ) -> Option<Alerting> {
        let program = Arc::clone(&prepared.program);
        let rules = rules(&program, schedule);
        if rules.is_empty() {
            return None;
        }
        let senders = self.senders(prepared, (&secured.secrets, Arc::clone(&secured.transport)));
        let previous = previous(self.history_reader().as_ref(), kind, &prepared.names);
        let project = self.project_name(&program);
        Some(Alerting { program, rules, project, root: self.root().to_path_buf(), previous, senders })
    }

    /// What sends `prepared`'s alerts over `transport`, with `secrets` to fill their settings in.
    pub(crate) fn senders(&self, prepared: &Prepared, (secrets, transport): (&Secrets, Arc<dyn Transport>)) -> Senders {
        let factory = self.notifiers(transport);
        Senders { factory, secrets: secrets.clone(), environment: Arc::clone(&prepared.environment) }
    }

    /// The project a notice names: the config's `project`, else the root folder's name.
    pub(crate) fn project_name(&self, program: &Program) -> String {
        program.config.project.clone().unwrap_or_else(|| folder(self.root()))
    }
}

/// Whether a run of `program` may send an alert: the config has `alerts`, or a schedule has
/// `notify` channels for the runs it starts (D702).
pub fn alerted(program: &Program) -> bool {
    let config = &program.config;
    !config.alerts.is_empty() || config.schedules.iter().any(|schedule| !schedule.notify.is_empty())
}

/// The config's `alerts`, then a rule that tells the `notify` channels of the schedule `id`
/// when its run fails or is blocked (D702).
fn rules(program: &Program, schedule: Option<&str>) -> Vec<Alert> {
    let mut rules: Vec<Alert> = program.config.alerts.iter().filter(|alert| alert.enabled).cloned().collect();
    let started = schedule.and_then(|id| program.config.schedules.iter().find(|schedule| schedule.id == id));
    if let Some(schedule) = started.filter(|schedule| !schedule.notify.is_empty()) {
        let notify = schedule.notify.clone();
        rules.push(Alert {
            id: None,
            enabled: true,
            on: vec![AlertTrigger::Failure],
            profiles: Vec::new(),
            tags: Vec::new(),
            notify,
        });
    }
    rules
}

/// The name of the folder `root` is.
fn folder(root: &Path) -> String {
    root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// How the last finished run of `kind` under the same profiles ended. A `vc
/// run` in which no test ran (exit 2) is passed over: it says nothing about the tests.
fn previous(history: &dyn HistoryReader, kind: &str, profiles: &[String]) -> Option<RunStatus> {
    let runs = history.runs(LOOKBACK, &RunFilter::default()).ok()?;
    let earlier = |row: &&RunRow| row.start.kind == kind && row.start.profiles == profiles;
    runs.iter().filter(earlier).filter(|row| kind != RUN_KIND || ran(&row.totals)).find_map(|row| row.status)
}

/// Whether a test ran, rather than none or only skipped ones.
const fn ran(totals: &Totals) -> bool {
    totals.passed + totals.failed + totals.blocked + totals.flaky + totals.allowed_failures > 0
}

/// Sends the notices of the rules that fire for `run`, which ended as `ending` says: a
/// V5117 line for each channel that failed.
pub async fn send(alerting: Option<Alerting>, run: RunSummary, ending: Ending) -> Vec<String> {
    let Some(alerting) = alerting else { return Vec::new() };
    let report =
        ending.report.map(|path| path.strip_prefix(&alerting.root).map_or_else(|_| path.clone(), Path::to_path_buf));
    let finished = Finished {
        project: alerting.project.clone(),
        summary: run,
        tests: ending.tests,
        breaches: ending.breaches,
        ran: ending.ran,
        teardown: ending.teardown,
        setup: ending.setup,
        report: report.map(|path| path.to_string_lossy().replace('\\', "/")),
    };
    let mut problems = Vec::new();
    for fired in alerts::decide(&alerting.rules, &finished, alerting.previous) {
        for channel in &fired.rule.notify {
            if let Err(reason) = alerting.senders.send(&alerting.program, channel, &fired.notice).await {
                problems.push(format!("{}: {reason}", Code::V5117));
            }
        }
    }
    problems
}

impl Senders {
    /// Sends `notice` to `channel`: why it was not sent, otherwise.
    pub async fn send(&self, program: &Program, channel: &AlertChannel, notice: &Notice) -> Result<(), String> {
        let settings = self.settings(program, channel)?;
        let notifier = self.factory.create(&channel.kind, &settings).map_err(|error| error.to_string())?;
        notifier.notify(notice).await.map_err(|error| error.to_string())
    }

    /// `channel`'s settings with their templates filled in.
    fn settings(&self, program: &Program, channel: &AlertChannel) -> Result<Value, String> {
        let pipes = PipeRegistry::builtin();
        let lookup = Lookup { senders: self, program };
        let rendered = Renderer::new(&pipes, &lookup.restricted()).value(&channel.settings);
        rendered.map_err(|error| format!("the `{}` alert channel's settings: {error}", channel.kind))
    }
}

/// Answers the lookups of a channel's settings: `secret` and `env` only.
struct Lookup<'l> {
    senders: &'l Senders,
    program: &'l Program,
}

impl<'l> Lookup<'l> {
    fn env(&self, name: &str) -> Result<Value, RenderError> {
        env_value(self.program, self.senders.environment.as_ref(), name)
    }

    /// The resolver reading `env` and `secret` through this lookup.
    fn restricted(&'l self) -> Restricted<'l> {
        let env: Read<'l> = Box::new(|name| self.env(name));
        let secret: Read<'l> = Box::new(|name| secret_value(&self.senders.secrets, name));
        Restricted { reads: vec![(Namespace::Env, env), (Namespace::Secret, secret)], only: ONLY }
    }
}

const ONLY: &str = "alert settings read only `${secret.…}` and `${env.…}`";

#[cfg(test)]
#[path = "notify_tests.rs"]
mod tests;
