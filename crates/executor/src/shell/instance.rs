use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::Instant;
use vc_model::{ActionId, ApiId, Event, Exchange, Failure, OwnerKey, TestResult, TestStatus};

use super::crew::{Crew, Deadline, Job};
use super::run::Inbound;
use crate::cancel::{CancelTree, Ran};
use crate::summary::{Collector, InstanceEnd};
use crate::{
    ActionReport, AiStats, Frame, InstanceCommand, InstanceInput, InstanceScript, InstanceWorkflow, IterationCall,
    IterationFailure, IterationReport, Launch, RunInput, Verdict, called,
};

/// One instance to run: what the file launched, the shared values it reads and its frame.
pub struct Ticket {
    pub launch: Launch,
    pub frame: Frame,
    pub cancel: CancelTree,
}

/// Runs one test instance to its verdict. Its actions run one after another in this task,
/// which owns the instance's [`InstanceWorkflow`] and its [`Frame`]. It keeps its turn of the
/// run's limit until the run has carried out its status, so the next instance starts only once
/// the run has cancelled, on `--bail`; the cancel is checked on start.
pub async fn instance(crew: Crew, ticket: Ticket) -> TestStatus {
    let _permit = Arc::clone(&crew.limit).acquire_owned().await.ok();
    let mut shell = InstanceShell::new(crew, ticket);
    match shell.drive().await {
        Some(verdict) => shell.finish(verdict).await,
        None => TestStatus::Failed,
    }
}

/// Runs one instance as a load iteration: as [`instance`] does, but with no limit on the
/// instances at once, and its verdict, requests and score samples come back as a report, not as
/// an event.
pub async fn iteration(crew: Crew, ticket: Ticket) -> IterationReport {
    let mut shell = InstanceShell::new(crew, ticket);
    shell.collector.get_or_insert_with(Collector::default);
    let verdict = shell.drive().await;
    let passed = verdict.as_ref().is_some_and(|verdict| verdict.status == TestStatus::Passed);
    let failure = verdict.and_then(|verdict| verdict.failure).map(|failure| shell.blame(failure));
    let scores = shell.collector.as_ref().map(|collector| collector.samples().labels).unwrap_or_default();
    IterationReport { passed, calls: shell.calls, failure, scores }
}

/// The calls an attempt's first failure sent, as a span of the instance's calls, and the last
/// of its exchanges, unmasked.
#[derive(Debug)]
struct Failing {
    span: Range<usize>,
    exchange: Option<Exchange>,
}

struct InstanceShell {
    crew: Crew,
    ticket: Ticket,
    /// What the instance's actions have left so far.
    frame: Frame,
    /// The instance's actions, to tell its `after` ones.
    script: Arc<InstanceScript>,
    /// When the current attempt must be done by, from the test's `timeout`.
    deadline: Option<Deadline>,
    /// Each request its actions and cleanups sent, in order.
    calls: Vec<IterationCall>,
    /// What the current attempt's first failure sent, once an action failed.
    failing: Option<Failing>,
    /// What the previous attempt's first failure sent, once the instance retries.
    earlier_failing: Option<Failing>,
    /// When the instance got its turn, which its result's duration runs from.
    started: Instant,
    /// The attempt's score and call samples, when its test is summarised (D1318).
    collector: Option<Collector>,
}

impl InstanceShell {
    fn new(crew: Crew, ticket: Ticket) -> Self {
        let script = crew.scripts.get(&ticket.launch.instance.test).cloned().unwrap_or_default();
        let frame = Frame { instance: Some(Arc::new(ticket.launch.instance.clone())), ..ticket.frame.clone() };
        let collector = script.sampled.then(Collector::default);
        let mut shell = Self {
            crew,
            ticket,
            frame,
            script,
            deadline: None,
            calls: Vec::new(),
            failing: None,
            earlier_failing: None,
            started: Instant::now(),
            collector,
        };
        shell.start_attempt();
        shell
    }

    /// Runs the instance's workflow to its verdict; `None` if it stops without one.
    async fn drive(&mut self) -> Option<Verdict> {
        let mut workflow = InstanceWorkflow::new(Arc::clone(&self.script));
        let mut inputs = VecDeque::from([self.first_input()]);
        while let Some(input) = inputs.pop_front() {
            let commands;
            (workflow, commands) = workflow.transition(input);
            for command in commands {
                if let Some(verdict) = self.carry_out(command, &mut inputs).await {
                    return Some(verdict);
                }
            }
        }
        None
    }

    /// Starts the attempt's clock: each attempt gets the test's whole `timeout`. Only a failed
    /// attempt is retried, so the calls its failure sent move to `earlier_failing`.
    fn start_attempt(&mut self) {
        self.earlier_failing = self.failing.take();
        if let Some(collector) = &mut self.collector {
            collector.clear();
        }
        let test = self.crew.cx.program.tests.get(&self.ticket.launch.instance.test);
        self.deadline = test.and_then(|test| test.timeout).map(|timeout| Deadline::attempt(timeout.get()));
    }

    fn first_input(&self) -> InstanceInput {
        match &self.ticket.launch.block {
            Some(failure) => InstanceInput::Block(failure.clone()),
            None if self.ticket.cancel.is_cancelled() => InstanceInput::Cancelled,
            None => InstanceInput::Start,
        }
    }

    const fn owner(&self) -> OwnerKey {
        OwnerKey::Instance(self.ticket.launch.instance.id)
    }

    fn job(&self, action: ActionId) -> Job {
        Job { action, owner: self.owner(), frame: self.frame.clone(), deadline: self.deadline(action) }
    }

    /// The attempt's deadline, or none for an `after` or `afterEach` action: they always run, so
    /// the attempt's passing deadline must not cut them, and each kind enforces its own `timeout`
    /// (D192, D324).
    fn deadline(&self, action: ActionId) -> Option<Deadline> {
        self.deadline.filter(|_| !self.script.after.contains(&action))
    }

    async fn carry_out(&mut self, command: InstanceCommand, inputs: &mut VecDeque<InstanceInput>) -> Option<Verdict> {
        match command {
            InstanceCommand::RunAction(action) => inputs.extend(self.act(action).await),
            InstanceCommand::RunCleanup(cleanup) => {
                inputs.push_back(self.clean(self.job(cleanup.action).cleaning(&cleanup)).await);
            }
            InstanceCommand::Wait(delay) => {
                self.frame.restart();
                let due = self.wait(delay).await;
                self.start_attempt();
                inputs.push_back(due);
            }
            InstanceCommand::Abandon(cleanups) => {
                self.crew.bus.publish(Event::CleanupsAbandoned { owner: self.owner(), cleanups }).await;
            }
            InstanceCommand::Finish(verdict) => return Some(verdict),
        }
        None
    }

    /// Runs an action and takes in what it left; once the frame is cancelled the workflow hears
    /// so before the result.
    async fn act(&mut self, action: ActionId) -> Vec<InstanceInput> {
        let (ran, kept) = self.crew.act(self.job(action), &self.ticket.cancel).await;
        let cancelled = self.ticket.cancel.is_cancelled().then_some(InstanceInput::Cancelled);
        let result = match ran {
            Ran::Done(report) => {
                self.note_failing(&report);
                let sent = self.calls.len();
                self.record(action, &report);
                self.sample(action, &report, sent);
                self.frame.absorb(&self.crew.cx.program, action, &report);
                InstanceInput::ActionDone(Box::new(report))
            }
            Ran::Cut => InstanceInput::ActionCut(kept),
            Ran::Aborted => return vec![InstanceInput::ActionAborted(kept)],
        };
        cancelled.into_iter().chain([result]).collect()
    }

    async fn clean(&mut self, job: Job) -> InstanceInput {
        let action = job.action;
        match self.crew.clean(job, &self.ticket.cancel).await {
            Ran::Aborted => InstanceInput::Abort,
            Ran::Done(report) => {
                self.record(action, &report);
                InstanceInput::CleanupDone
            }
            Ran::Cut => InstanceInput::CleanupDone,
        }
    }

    /// Notes each request `action` sent, with the api it called; the last one carries the `ai`
    /// numbers of the response it reports. A looped call's notes say each exchange's own api and
    /// numbers instead, so every model turn counts as one `ai` call (D1363).
    fn record(&mut self, action: ActionId, report: &ActionReport) {
        if let Some(looped) = &report.looped {
            let noted = report.exchanges.iter().zip(&looped.notes);
            self.calls.extend(noted.map(|(exchange, note)| called_as(exchange, (note.api, note.ai))));
            return;
        }
        let api = self.api(action);
        let last = report.exchanges.len().checked_sub(1);
        let ai = report.response.as_deref().and_then(AiStats::of);
        let calls = report.exchanges.iter().enumerate();
        self.calls.extend(calls.map(|(at, exchange)| called_as(exchange, (api, ai.filter(|_| Some(at) == last)))));
    }

    /// Keeps a body action's scores, and the calls from `sent` on, for its test's summary.
    fn sample(&mut self, action: ActionId, report: &ActionReport, sent: usize) {
        let body = self.script.body.contains(&action);
        if let Some(collector) = self.collector.as_mut().filter(|_| body) {
            collector.hear(&report.checks, self.calls.get(sent..).unwrap_or_default());
        }
    }

    /// Keeps which calls a failed `report` sent and its last exchange, if it is the attempt's
    /// first to fail.
    fn note_failing(&mut self, report: &ActionReport) {
        if self.failing.is_none() && report.outcome.failure().is_some() {
            let before = self.calls.len();
            let span = report.failing_after(before);
            let sent = report.exchanges.get(span.start.saturating_sub(before)..span.end.saturating_sub(before));
            self.failing = Some(Failing { span, exchange: sent.and_then(<[Exchange]>::last).cloned() });
        }
    }

    /// The api `action` calls, if it calls one.
    fn api(&self, action: ActionId) -> Option<ApiId> {
        self.crew.cx.action(action).and_then(|found| called(&self.crew.cx.program, found)).map(|api| api.id)
    }

    /// `failure` with the api its action calls and the status of the last call it sent. As in
    /// the workflow, the verdict's failure is the last attempt's first, or the attempt before's
    /// when the last passed or was cut short, so its calls are `failing` or `earlier_failing`.
    /// A step of a `test:` reuse has its calls recorded under the reusing action. Its last
    /// exchange is moved on unmasked: the engine masks the few it keeps when the run closes (D326).
    fn blame(&mut self, failure: Failure) -> IterationFailure {
        let Failure { action, code, message } = failure;
        let failing = self.failing.take().or_else(|| self.earlier_failing.take());
        let (span, exchange) = failing.map_or((None, None), |failing| (Some(failing.span), failing.exchange));
        let status = span.and_then(|span| self.calls.get(span)?.last()).and_then(|call| call.status);
        let api = action.and_then(|action| self.api(action));
        IterationFailure { api, status, code, message, action, exchange: exchange.map(Box::new) }
    }

    /// Waits out the retry delay, unless the frame is cancelled or aborted first.
    async fn wait(&self, delay: Duration) -> InstanceInput {
        let cancel = &self.ticket.cancel;
        tokio::select! {
            biased;
            () = cancel.aborted() => InstanceInput::Abort,
            () = cancel.cancelled() => InstanceInput::Cancelled,
            () = tokio::time::sleep(delay) => InstanceInput::RetryDue,
        }
    }

    /// Publishes the result and waits until the run has carried out the status, or is gone.
    async fn finish(&self, verdict: Verdict) -> TestStatus {
        let Verdict { status, attempts, failure, reason } = verdict;
        let instance = &self.ticket.launch.instance;
        let (test, duration) = (instance.test, self.started.elapsed());
        let result = TestResult { test, instance: Some(instance.id), status, attempts, failure, reason, duration };
        self.crew.bus.publish(Event::TestFinished { result }).await;
        let samples = self.collector.as_ref().map(Collector::samples).unwrap_or_default();
        let end = Box::new(InstanceEnd::new(instance, status, samples));
        let (carried_out, done) = oneshot::channel();
        self.crew.run.send(Inbound { input: RunInput::Tested(end), carried_out: Some(carried_out) }).ok();
        done.await.ok();
        status
    }
}

/// The call `exchange` made to `api`, with its `ai` numbers.
const fn called_as(exchange: &Exchange, (api, ai): (Option<ApiId>, Option<AiStats>)) -> IterationCall {
    IterationCall { api, status: Some(exchange.response.status.as_u16()), elapsed: exchange.timing.total, ai }
}
