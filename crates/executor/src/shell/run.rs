use std::collections::VecDeque;
use std::sync::Arc;

use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;
use vc_model::{ActionId, Event, OwnerKey, Plan, SummaryResult, SummaryStatus};

use super::crew::{Crew, Job};
use super::file;
use super::file::FileJob;
use super::tasks::Tasks;
use crate::cancel::CancelTree;
use crate::summary::{ReduceCx, SummaryJob};
use crate::{
    ActionCx, FailedActions, FileEnd, Frame, LiteralArgs, MatcherRegistry, RunCommand, RunInput, RunOrchestrator,
    RunSummary, SharedSlots,
};

/// `job` reduced (D1318): its gates judged by the standard matchers on literal values, as load
/// thresholds are.
fn summarised(cx: &ActionCx, job: &SummaryJob) -> SummaryResult {
    let (matchers, rows) = (MatcherRegistry::standard(), &cx.values.inputs().examples);
    crate::summary::reduce(ReduceCx { program: &cx.program, rows }, job, &crate::Judge::new(&matchers, &LiteralArgs))
}

/// What the run's inbox takes: an interrupt, or a test's status with the sender the run tells
/// once it has carried out what the status led to. The instance keeps its turn until then, so
/// the next instance waiting for one starts only after a `--bail` cancel.
pub struct Inbound {
    pub input: RunInput,
    pub carried_out: Option<oneshot::Sender<()>>,
}

impl From<RunInput> for Inbound {
    fn from(input: RunInput) -> Self {
        Self { input, carried_out: None }
    }
}

/// The run's own frame: its inbox (interrupts and test verdicts), its cancellation root and
/// whether the first failure stops it.
pub struct RunFrame {
    pub inbox: UnboundedReceiver<Inbound>,
    pub cancel: CancelTree,
    pub bail: bool,
}

/// Runs a plan: this task owns the [`RunOrchestrator`] and carries out its commands, with a
/// worker per shared action, cleanup and file.
pub async fn run(crew: Crew, plan: Arc<Plan>, frame: RunFrame) -> RunSummary {
    let slots = SharedSlots::new(plan.before_run.iter().map(|planned| planned.action));
    let frame_values = Frame { run: Arc::new(slots), ..Frame::default() };
    let mut machine = RunOrchestrator::new(Arc::clone(&plan), frame.bail);
    let (cancel, inbox) = (frame.cancel, frame.inbox);
    let mut shell = RunShell { crew, plan, frame: frame_values, cancel, tasks: Tasks::new(), inbox, carried_out: None };
    let mut inputs = VecDeque::from([RunInput::Start]);
    loop {
        while let Some(input) = inputs.pop_front() {
            let commands;
            (machine, commands) = machine.transition(input);
            if let Some(summary) = shell.carry_out_all(commands).await {
                return summary;
            }
        }
        inputs.push_back(shell.next_input().await);
    }
}

/// A file's turn in plan order: the end it hands over through, and the next file's wait.
type Turn = (Option<oneshot::Sender<()>>, Option<oneshot::Receiver<()>>);

/// A new [`Turn`].
fn turns() -> Turn {
    let (done, wait) = oneshot::channel();
    (Some(done), Some(wait))
}

struct RunShell {
    crew: Crew,
    plan: Arc<Plan>,
    frame: Frame,
    cancel: CancelTree,
    tasks: Tasks<RunInput>,
    inbox: UnboundedReceiver<Inbound>,
    /// Told once the run has carried out the input it took in last.
    carried_out: Option<oneshot::Sender<()>>,
}

impl RunShell {
    fn job(&self, action: ActionId) -> Job {
        Job { action, owner: OwnerKey::Run, frame: self.frame.clone(), deadline: None }
    }

    /// Carries out `commands` in order, up to the one that finishes the run.
    async fn carry_out_all(&mut self, commands: Vec<RunCommand>) -> Option<RunSummary> {
        for command in commands {
            if let Some(summary) = self.carry_out(command).await {
                return Some(summary);
            }
        }
        None
    }

    async fn carry_out(&mut self, command: RunCommand) -> Option<RunSummary> {
        match command {
            RunCommand::RunAction(action) => self.tasks.act(&self.crew, self.job(action), &self.cancel),
            RunCommand::RunCleanup(cleanup) => {
                self.tasks.clean(&self.crew, self.job(cleanup.action).cleaning(&cleanup), &self.cancel);
            }
            RunCommand::StartFiles(failed) => self.start_files(&failed),
            RunCommand::Emit(event) => self.crew.bus.publish(event).await,
            RunCommand::Reduce(job) => self.reduce(*job),
            RunCommand::Cancel => self.cancel.cancel(),
            RunCommand::SkipGrace => self.cancel.skip_grace(),
            RunCommand::Abort => {
                self.cancel.cancel();
                self.cancel.abort();
            }
            RunCommand::Report(_) => self.report(),
            RunCommand::Finish(summary) => return Some(summary),
        }
        None
    }

    /// Starts every file at once, or, in plan order, each once the one before it hands over its
    /// turn; a file that ends without handing over (aborted) lets the next one go.
    fn start_files(&mut self, failed: &FailedActions) {
        let mut turn: Option<oneshot::Receiver<()>> = None;
        for planned in &self.plan.files {
            let run = Arc::clone(&self.frame.run);
            let job = FileJob { file: planned.clone(), failed: failed.clone(), run, cancel: self.cancel.child() };
            let crew = self.crew.clone();
            let (hand_over, next) = if crew.in_plan_order { turns() } else { (None, None) };
            let wait = std::mem::replace(&mut turn, next);
            let work = async move {
                if let Some(wait) = wait {
                    wait.await.ok();
                }
                let end = file::file(crew, job).await;
                hand_over.map(|done| done.send(()));
                RunInput::FileDone(end)
            };
            self.tasks.spawn(work, RunInput::FileDone(FileEnd::default()));
        }
    }

    /// Reduces a summary and publishes it, masked (D1318). Its gates are judged by the standard
    /// matchers on literal values, as load thresholds are; a reduction that panics fails.
    fn reduce(&mut self, job: SummaryJob) {
        let (cx, bus) = (Arc::clone(&self.crew.cx), self.crew.bus.clone());
        let work = async move {
            let summary = Box::new(summarised(&cx, &job));
            let status = summary.status;
            bus.publish(Event::SummaryFinished { summary }).await;
            RunInput::Summarised(status)
        };
        self.tasks.spawn(work, RunInput::Summarised(SummaryStatus::Failed));
    }

    /// Lets every subscriber catch up before the run reports it finished.
    fn report(&mut self) {
        let bus = self.crew.bus.clone();
        self.tasks.spawn(
            async move {
                bus.flush().await;
                RunInput::Reported
            },
            RunInput::Reported,
        );
    }

    /// The next input: from the inbox (interrupts, verdicts) first, else the next worker to end.
    /// What the last input led to is carried out by now, so its sender is told.
    async fn next_input(&mut self) -> RunInput {
        if let Some(carried_out) = self.carried_out.take() {
            carried_out.send(()).ok();
        }
        loop {
            let input = tokio::select! {
                biased;
                inbound = self.inbox.recv() => inbound.map(|inbound| {
                    self.carried_out = inbound.carried_out;
                    inbound.input
                }),
                input = self.tasks.next(), if !self.tasks.is_empty() => input,
            };
            if let Some(input) = input {
                return input;
            }
        }
    }
}
