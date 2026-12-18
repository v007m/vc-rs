//! `vc run`: plan, execute, fan the events out to the reporters, and send the alerts.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::broadcast;
use vc_executor::{
    ActionCx, ActionExecutors, ActionKindTag, CommandExecutor, Defined, EventBus, Executor, ExecutorError, HostLimits,
    MaskRules, ModelScoring, PipelineParts, PluginFormats, RuleHooks, RunInputs, RunOptions,
};
use vc_interfaces::{HookRunner, Random, RunId, RunStart, RunSummary, Secret, TestRow, Transport};
use vc_model::{ActionId, Part, RunStatus, SummaryResult, TagRollup, Template, TemplateValue, Totals};

use crate::agent_gate::run_call;
use crate::cache::{Sweep, budgeted};
use crate::load::RUN_KIND;
use crate::notify::Alerting;
use crate::plan::{Extra, Prepared};
use crate::plugin_hosts::Hosts;
use crate::policy::Scope;
use crate::reporting::{self, Chosen, Reported, Reporters, Setup};
use crate::run_feed::Watching;
use crate::run_pump::{Fanout, Told, pump};
use crate::secured::Secured;
use crate::tool_policy::refused_tools;
use crate::{CompiledProgram, Engine, EngineError, Interrupts, RunRequest, history, notify};

/// Room for this many events between the bus and the reporters before they miss some.
const FEED: usize = 65_536;
/// Test instances at once, when neither a flag nor the config says.
pub const CONCURRENCY: u32 = 16;
/// Requests at once to one host, when neither a layer nor the config says.
pub const PER_HOST: u32 = 8;
/// The exit code of an error inside Vibranium (D127).
const EXIT_INTERNAL: u8 = 70;

/// A run's random source, its history number and the actions whose `$file` bodies it reads.
type Seeds = (Arc<dyn Random>, u64, BTreeSet<ActionId>);

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RunReport {
    /// The exit code (D127): 0 passed, 1 failed or blocked, 2 nothing ran, 130 cancelled.
    pub exit: u8,
    /// The seed of the run's random values, for `--seed` to repeat them.
    pub seed: u64,
    /// Whether the run generated data from the seed (`${fake.…}`, `random`, `shuffle`), so
    /// that `--seed` repeats something.
    pub generated: bool,
    /// Problems that did not change the result, such as a report that could not be written.
    pub notices: Vec<String>,
    /// The run's number in the history, when it is recorded.
    pub run: Option<u64>,
    /// Where the HTML report was written, relative to the project root, when the run wrote one
    /// inside it (D320).
    pub html_report: Option<PathBuf>,
    /// Each summarised test's summary, masked, in the order they were reduced (D1323).
    pub summaries: Vec<SummaryResult>,
    /// The rollup of each namespace `--by-tag` names, in the order given (D1452, D1490).
    pub by_tag: Vec<TagRollup>,
}

/// What reads a call's answers besides its api type: model scores and format plugins.
type Readers = (ModelScoring, PluginFormats);

impl Engine {
    /// Runs what `request` selects. The reporters print to stdout and write the report files,
    /// and `request.watch` gets the live feed, `Done` once the reporters have finished;
    /// each value of `interrupts` is one Ctrl-C. Call it from within a Tokio runtime.
    ///
    /// # Errors
    ///
    /// The errors of [`Engine::plan`]; [`EngineError::Setting`] when the declared secrets
    /// cannot be loaded; [`EngineError::Reporter`] for a reporter that is unknown,
    /// given to the wrong flag or not built yet; [`EngineError::Selection`] when the plan
    /// reaches an action this build cannot run; with `--failed`, [`EngineError::History`] when
    /// no run is stored and [`EngineError::Selection`] when the last one had nothing to rerun.
    pub async fn run(&self, request: &RunRequest, mut interrupts: Interrupts) -> Result<RunReport, EngineError> {
        crate::by_tag::check(&request.by_tag)?;
        let planned = self.rerun(request).and_then(|(plan, rerun)| self.prepare(&plan, extra(request, rerun)));
        let prepared = self.before_gate(run_call(request).as_ref(), planned).await?;
        let admitted = self.run_gate(request, &prepared).await?;
        let report = self.execute(request, prepared, &mut interrupts).await?;
        self.settle(admitted, report.exit == 0).await?;
        Ok(report)
    }

    /// Executes the admitted plan with its secrets and reporters, and gathers its report. A
    /// run the executor fails still finishes its reporters and its watch before the error, and
    /// is reported and recorded as cancelled, not as a failed run with no tests. The plugins it
    /// started are ended either way, an error before the run starts among them.
    async fn execute(
        &self,
        request: &RunRequest,
        mut prepared: Prepared,
        interrupts: &mut Interrupts,
    ) -> Result<RunReport, EngineError> {
        let Some(secured) = self.secured(&mut prepared, interrupts).await? else {
            return Ok(crate::secured::cancelled(prepared));
        };
        let plugins = self.plugin_hosts(&prepared.program, &secured.secrets);
        plugins.around(Box::pin(self.execute_with(request, (prepared, secured, &plugins), interrupts))).await
    }

    /// [`Engine::execute`]'s work with the run's `plugins`, which it leaves running.
    async fn execute_with(
        &self,
        request: &RunRequest,
        (prepared, mut secured, plugins): (Prepared, Secured, &Hosts),
        interrupts: &mut Interrupts,
    ) -> Result<RunReport, EngineError> {
        let heard = plugins.heard();
        let (seed, random, started_ms) = (prepared.draw.seed, Arc::clone(&prepared.draw.random), self.clock.now_ms());
        let alerting = (!request.unrecorded)
            .then(|| self.alerting(&prepared, &secured, (RUN_KIND, request.schedule.as_deref())))
            .flatten();
        let (reporters, unrecorded) = self.reporters(request, &prepared, (seed, plugins.clone(), started_ms))?;
        let run_id = reporters.run_id().map_or(0, RunId::get);
        let reached = crate::body_files::reached(&prepared.program, &prepared.plan);
        let inputs = self.inputs(&prepared, (random, run_id, reached)).await;
        let inputs = inputs.with_secrets(secured.take_secrets()).with_started_at(started_ms);
        let (executor, sweep) = self.executor(&prepared, (inputs, plugins, &secured), request).await;
        let bus = EventBus::spawn();
        let watching = request.watch.as_ref().map(|watch| watch.follow(&bus, &prepared));
        let mut fanout = Fanout::new(bus.subscribe(FEED), reporters);
        let started = self.clock.now_ms();
        let ran = pump(executor.start(Arc::clone(&prepared.plan), bus.clone()), &mut fanout, interrupts).await;
        bus.flush().await;
        fanout.drain().await;
        let swept = sweep.finish(interrupts).await;
        let stopped = |_: &EngineError| (RunStatus::Cancelled, Totals::default());
        let (status, totals) = ran.as_ref().map_or_else(stopped, |ran| (ran.status, ran.totals));
        let elapsed = Duration::from_millis(self.clock.now_ms().saturating_sub(started));
        let (reporters, mut told) = fanout.told(&prepared.program, &request.by_tag);
        let run = RunSummary::new(status, totals).timed(started, elapsed).profiles(prepared.names.clone());
        let run = run.by_tag(std::mem::take(&mut told.reported));
        let mut notices = prepared.notices;
        notices.extend(unrecorded);
        notices.extend(swept);
        let generated = crate::examples::generates(&prepared.program, &prepared.plan);
        let run_id = Some(run_id).filter(|id| *id > 0);
        let closing = Closing { seed: (seed, generated), run: run_id, notices, alerting, watching, heard, told };
        close(reporters, closing, (ran, run)).await
    }

    /// The reporters `request` chooses, the reporter plugins among `plugins`, recording into the
    /// history, and a notice for each plugin the run cannot use; a history that cannot be opened
    /// leaves the run unrecorded, with a notice saying so. A check run writes neither (D670). The history's start is `started_ms`,
    /// the clock read `${run.startedAt}` gives too.
    fn reporters(
        &self,
        request: &RunRequest,
        prepared: &Prepared,
        (seed, plugins, started_ms): (u64, Hosts, u64),
    ) -> Result<(Reporters, Vec<String>), EngineError> {
        let chosen = reporting::choose(request.console.as_deref(), &prepared.settings, &prepared.program)?;
        let chosen = chosen.under(self.root()).flat(request.files.out.is_some());
        let (chosen, withheld) =
            if request.unrecorded { (unwritten(chosen), None) } else { chosen.confined(self.root()) };
        let mut notices = plugins.notices(&chosen.plugins);
        notices.extend(withheld);
        let folders = chosen.per_run.then(|| chosen.dir.clone());
        let opened = (!request.unrecorded).then(|| self.recording(&run_start(request, prepared, (seed, started_ms))));
        let recording = opened.and_then(|opened| match opened {
            Ok(recording) => Some(recording.pruning(folders)),
            Err(error) => {
                notices.push(format!("history: {error}; this run is not recorded"));
                None
            }
        });
        let headline = format!("plan  {}", prepared.report().line());
        let (program, plan) = (Arc::clone(&prepared.program), Arc::clone(&prepared.plan));
        let (color, quiet, root) = (request.color, request.quiet(), self.root().to_path_buf());
        let setup = Setup { program, plan, headline, color, seed, quiet, plugins, root };
        Ok((Reporters::create(chosen, setup, recording)?, notices))
    }

    /// The executor for `prepared` with the inputs, plugins and what it is secured with `given`,
    /// keeping `cache:`d results and model scores' verdicts in the cross-run cache unless
    /// `request` says `--no-cache`, and what the cache leaves for the run's end.
    async fn executor(
        &self,
        prepared: &Prepared,
        given: (RunInputs, &Hosts, &Secured),
        request: &RunRequest,
    ) -> (Executor, Sweep) {
        let (settings, defaults) = (&prepared.settings, &prepared.program.config.defaults);
        let concurrency = settings.concurrency.or(defaults.concurrency).unwrap_or(CONCURRENCY);
        let (models, noted) = self.model_scoring(prepared, request.no_cache);
        let cx = self.action_cx(prepared, (given, models));
        let sweep = if request.no_cache { Sweep::off(cx, Vec::new()) } else { self.cached(cx, prepared).await };
        let sweep = sweep.noted(noted);
        let options = RunOptions { concurrency: widen(concurrency), bail: request.bail, ..RunOptions::default() };
        (Executor::new(sweep.cx(), options), sweep)
    }

    /// What the actions of `prepared` share with `inputs`: the action executors and the auth
    /// types over one transport, the auth plugins among `plugins` (the run's, built once from
    /// `inputs`' secrets), the transport and client certificates `secured` holds, and events
    /// masked by the config's redact rules (a `script:` rule through the hook runner, with
    /// `inputs'` secrets) and what `secured` hides, model scores through `models` and plugin scores
    /// through the scorer plugins among `plugins` (D1407), answers read by its format plugins
    /// (D1432), and the apis the active profiles refuse
    /// to `call:` tools (D1375). Every run, call and cache cleanup starts
    /// from it.
    pub(crate) fn action_cx(
        &self,
        prepared: &Prepared,
        ((inputs, plugins, secured), models): ((RunInputs, &Hosts, &Secured), ModelScoring),
    ) -> ActionCx {
        let hooks = crate::callbacks::routed(self.hook_runner(&prepared.program), prepared.callbacks.clone());
        let rules =
            MaskRules::standard().with_hooks(RuleHooks::new(hooks.clone(), inputs.secrets.clone()), &prepared.program);
        let auth = self.auth(Arc::clone(&secured.transport), plugins);
        let transport = Self::plugin_transport(Arc::clone(&secured.transport), plugins, &inputs.secrets);
        let readers = (models.with_plugins(self.plugin_scorers(plugins)), self.plugin_format_readers(plugins));
        let executors = self.executors(prepared, (secured, transport, readers), hooks);
        let cx = ActionCx::new(Arc::clone(&prepared.program), executors, inputs).with_mask_rules(&rules);
        let active = Scope { program: &prepared.program, ids: &prepared.profiles, names: &prepared.names };
        let cx = cx.with_auth(auth).with_client_certs(secured.certs.clone()).with_refused_tools(refused_tools(&active));
        cx.redactor.hide_values(secured.hidden.iter().map(Secret::expose));
        cx
    }

    /// The action executors for `prepared`: HTTP and the executor plugins' types through
    /// `transport` (`secured`'s, with the plugins in front) and the per-host limits, model
    /// scores through `models` (D1232), answers read by the format plugins in `formats` (D1432),
    /// streams
    /// through the builder's stream transport, else `secured`'s (D428), hooks through `hooks`,
    /// `command:` through the command runner.
    fn executors(
        &self,
        prepared: &Prepared,
        (secured, transport, (models, formats)): (&Secured, Arc<dyn Transport>, Readers),
        hooks: Option<Arc<dyn HookRunner>>,
    ) -> Arc<ActionExecutors> {
        let (settings, defaults) = (&prepared.settings, &prepared.program.config.defaults);
        let per_host = settings.per_host.or(defaults.per_host).unwrap_or(PER_HOST);
        let limits = HostLimits::spawn(widen(per_host));
        let parts = PipelineParts::new(Arc::clone(&transport), limits).with_clock(Arc::clone(&self.clock));
        let mut parts = parts.with_models(models).with_formats(formats);
        if let Some(streams) = self.streams.as_ref().or(secured.streams.as_ref()) {
            parts = parts.with_streams(Arc::clone(streams));
        }
        if let Some(hooks) = hooks {
            parts = parts.with_hook_runner(hooks);
        }
        let root = self.root().to_path_buf();
        let commands =
            CommandExecutor::new(Arc::clone(&self.commands), root, prepared.dot_env.clone()).with_transport(transport);
        Arc::new(ActionExecutors::standard(parts).with(ActionKindTag::Command, Arc::new(commands)))
    }
}

impl Engine {
    /// What the run's templates read besides the definitions: the random values, the
    /// environment, the active profiles, the `--set vars.*` values and the history's run number;
    /// and the bytes of the `$file` bodies the `reached` actions send (D272). The caller adds the
    /// run's start.
    pub(crate) async fn inputs(&self, prepared: &Prepared, (random, run_id, reached): Seeds) -> RunInputs {
        let bodies = self.body_files(&prepared.program, reached).await;
        config_inputs(prepared, random)
            .with_run_id(run_id)
            .with_bodies(bodies)
            .with_examples(prepared.draw.rows.clone())
    }

    /// The action context of a run with no plan: `vc call`'s, `vc test auth`'s, or the cleanups
    /// `vc cache clear` runs. It holds what the caller secured first, the draw's unseeded random
    /// source and the `$file` bodies `actions` reach (D272), and starts now. Its plugins come with
    /// it: the caller ends them once it is done ([`Hosts::around`]).
    pub(crate) async fn adhoc_cx(
        &self,
        prepared: &Prepared,
        (actions, run_id): (&[ActionId], u64),
        mut secured: Secured,
    ) -> (Arc<ActionCx>, Hosts) {
        let plugins = self.plugin_hosts(&prepared.program, &secured.secrets);
        let reached = vc_planner::bodies_from(&prepared.program, actions);
        let inputs = self.inputs(prepared, (Arc::clone(&prepared.draw.random), run_id, reached)).await;
        let inputs = inputs.with_secrets(secured.take_secrets()).with_started_at(self.clock.now_ms());
        let cx = self.action_cx(prepared, ((inputs, &plugins, &secured), budgeted(&prepared.program)));
        (Arc::new(cx), plugins)
    }
}

/// What every template of `prepared` reads besides the definitions and the run's own values:
/// `random`, the environment, the active profiles and the `--set vars.*` values. `http.tls`
/// renders with these alone, and a run's inputs start from them.
pub fn config_inputs(prepared: &Prepared, random: Arc<dyn Random>) -> RunInputs {
    RunInputs::new(random, Arc::clone(&prepared.environment))
        .with_profiles(prepared.profiles.clone())
        .with_vars(vars(&prepared.settings.vars))
        .with_overrides(vars(&prepared.settings.overrides))
        .with_repeat(prepared.settings.repeat)
}

/// How the history starts recording `request`'s run of `prepared` with `seed`, at `started_ms`.
fn run_start(request: &RunRequest, prepared: &Prepared, (seed, started_ms): (u64, u64)) -> RunStart {
    let selector = history::selector(&request.plan.select);
    let selector = if request.failed { format!("--failed {selector}").trim_end().to_owned() } else { selector };
    RunStart {
        kind: RUN_KIND.to_owned(),
        started_ms,
        profiles: prepared.names.clone(),
        selector,
        seed: Some(seed),
        vc_version: env!("CARGO_PKG_VERSION").to_owned(),
        schedule: request.schedule.clone(),
        ..RunStart::default()
    }
}

/// `chosen` writing no report file and calling no reporter plugin: a check run's (D670).
fn unwritten(chosen: Chosen) -> Chosen {
    Chosen { files: Vec::new(), plugins: Vec::new(), per_run: false, ..chosen }
}

/// What the run adds to its plan request: `rerun`, its setting flags, `--seed` and `--strict`.
fn extra(request: &RunRequest, rerun: Vec<TestRow>) -> Extra {
    let program = request.program.as_ref().map(CompiledProgram::valid);
    let callbacks = request.program.as_ref().and_then(CompiledProgram::callbacks);
    Extra { program, callbacks, flags: request.flags(), rerun, seed: request.seed, strict: request.strict }
}

/// What a run's end needs besides its reporters: the seed and whether the run generated data
/// from it, the history run, the notices so
/// far, the alerts, the watch, and what the plugins said as they started.
struct Closing {
    seed: (u64, bool),
    run: Option<u64>,
    notices: Vec<String>,
    alerting: Option<Alerting>,
    watching: Option<Watching>,
    heard: broadcast::Receiver<String>,
    told: Told,
}

/// Finishes `reporters` with `run`, then, when the executor `ran` the plan, sends the alerts and
/// gives the report; otherwise gives the executor's error. The watch gets `Done` either way.
async fn close(
    reporters: Reporters,
    closing: Closing,
    (ran, run): (Result<vc_executor::RunSummary, EngineError>, RunSummary),
) -> Result<RunReport, EngineError> {
    let Closing { seed: (seed, generated), run: id, mut notices, alerting, watching, mut heard, told } = closing;
    let Told { summaries, by_tag, .. } = told;
    let Reported { problems, ending, html: html_report } = reporters.finish(run.clone()).await;
    notices.extend(problems);
    notices.extend(std::iter::from_fn(|| heard.try_recv().ok()));
    let ran = match ran {
        Ok(ran) => ran,
        Err(error) => {
            notices.push(error.to_string());
            let exit = if error.is_internal() { EXIT_INTERNAL } else { vc_executor::EXIT_NOTHING_RAN };
            if let Some(watching) = watching {
                watching.finish(RunReport { exit, seed, generated, notices, run: id, html_report, summaries, by_tag });
            }
            return Err(error);
        }
    };
    notices.extend(notify::send(alerting, run, ending).await);
    let exit = vc_executor::exit_code(ran);
    let report = RunReport { exit, seed, generated, notices, run: id, html_report, summaries, by_tag };
    if let Some(watching) = watching {
        watching.finish(report.clone());
    }
    Ok(report)
}

/// `--set vars.name=value` as literal config vars.
pub fn vars(set: &[(String, String)]) -> Defined {
    let literal = |text: &str| TemplateValue::String(Template { parts: vec![Part::Literal(text.to_owned())] });
    set.iter().map(|(name, value)| (name.clone(), literal(value))).collect::<HashMap<_, _>>()
}

fn widen(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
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
