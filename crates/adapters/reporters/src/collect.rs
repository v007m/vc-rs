use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use vc_model::{
    ActionId, ActionOutcome, AskedNote, CheckResult, CleanupRecord, Event, FileId, InstanceId, OwnerKey, TestResult,
    Transcript,
};

use crate::Stopwatch;

/// One action that ran, with the checks it evaluated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepRecord {
    /// The action.
    pub action: ActionId,
    /// The frame it ran in.
    pub owner: OwnerKey,
    /// How it ended.
    pub outcome: ActionOutcome,
    /// Its checks, in the order evaluated.
    pub checks: Vec<CheckResult>,
    /// A looped call's conversation (D1368), masked.
    pub transcript: Option<Box<Transcript>>,
}

/// One finished test instance, or a skipped test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestRecord {
    /// The result.
    pub result: TestResult,
    /// The actions the instance ran (retries and loops included), in order.
    pub steps: Vec<StepRecord>,
    /// When its first action started, from the start of the run, as the reporter received it;
    /// it places the test on the run's timeline and never times it (D305).
    pub start: Option<Duration>,
}

impl TestRecord {
    /// How long the instance ran, as the executor measured it (D305); zero when it never started.
    pub fn duration(&self) -> Duration {
        self.start.map_or(Duration::ZERO, |_| self.result.duration)
    }

    /// The checks that did not hold, in order.
    pub fn failed_checks(&self) -> impl Iterator<Item = &CheckResult> {
        self.steps.iter().flat_map(|step| &step.checks).filter(|check| !check.passed)
    }
}

/// Everything a file report needs, gathered from the event stream.
#[derive(Debug)]
pub struct Collector {
    stopwatch: Arc<dyn Stopwatch>,
    /// Checks evaluated by actions that have not finished yet.
    pending: HashMap<(OwnerKey, ActionId), Vec<CheckResult>>,
    /// Conversations of actions that have not finished yet.
    conversed: HashMap<(OwnerKey, ActionId), Box<Transcript>>,
    /// Steps and start time of instances that have not finished yet.
    open: HashMap<InstanceId, (Duration, Vec<StepRecord>)>,
    /// The files that started, in order.
    pub files: Vec<FileId>,
    /// Finished instances and skipped tests, in the order they finished.
    pub tests: Vec<TestRecord>,
    /// `beforeRun`, `afterRun`, `beforeAll` and `afterAll` actions, in the order they finished.
    pub lifecycle: Vec<StepRecord>,
    /// Cleanups that ran.
    pub cleanups: Vec<CleanupRecord>,
    /// Cleanups a third Ctrl-C abandoned, with the frame that registered them.
    pub abandoned: Vec<(OwnerKey, ActionId)>,
    /// What the calls' asking pipes got (D1468), in the order their exchanges came.
    pub asked: Vec<AskedNote>,
}

impl Collector {
    /// An empty collector placing instances on the run's timeline with `stopwatch`.
    pub fn new(stopwatch: Arc<dyn Stopwatch>) -> Self {
        Self {
            stopwatch,
            pending: HashMap::new(),
            conversed: HashMap::new(),
            open: HashMap::new(),
            files: Vec::new(),
            tests: Vec::new(),
            lifecycle: Vec::new(),
            cleanups: Vec::new(),
            abandoned: Vec::new(),
            asked: Vec::new(),
        }
    }

    /// Takes the next event.
    pub fn take(&mut self, event: &Event) {
        match event {
            Event::FileStarted { file } => self.files.push(*file),
            Event::ActionStarted { owner: OwnerKey::Instance(instance), .. } => self.start(*instance),
            Event::CheckEvaluated { action, owner, check } => {
                self.pending.entry((*owner, *action)).or_default().push(check.as_ref().clone());
            }
            Event::Conversed { action, owner, transcript } => {
                self.conversed.insert((*owner, *action), transcript.clone());
            }
            Event::ActionFinished { action, owner, outcome } => self.finish_action(*action, *owner, outcome),
            Event::CleanupFinished { cleanup } => self.cleanups.push(cleanup.clone()),
            Event::CleanupsAbandoned { owner, cleanups } => {
                self.abandoned.extend(cleanups.iter().map(|action| (*owner, *action)));
            }
            Event::TestFinished { result } => self.finish_test(result),
            Event::Exchanged { asked, .. } => self.asked.extend(asked.iter().cloned()),
            _ => {}
        }
    }

    fn start(&mut self, instance: InstanceId) {
        let now = self.stopwatch.elapsed();
        self.open.entry(instance).or_insert_with(|| (now, Vec::new()));
    }

    fn finish_action(&mut self, action: ActionId, owner: OwnerKey, outcome: &ActionOutcome) {
        let checks = self.pending.remove(&(owner, action)).unwrap_or_default();
        let transcript = self.conversed.remove(&(owner, action));
        let step = StepRecord { action, owner, outcome: outcome.clone(), checks, transcript };
        match owner {
            OwnerKey::Instance(instance) => self.open.entry(instance).or_default().1.push(step),
            OwnerKey::Run | OwnerKey::File(_) => self.lifecycle.push(step),
        }
    }

    fn finish_test(&mut self, result: &TestResult) {
        let open = result.instance.and_then(|instance| self.open.remove(&instance));
        let (start, steps) = open.map_or((None, Vec::new()), |(start, steps)| (Some(start), steps));
        self.tests.push(TestRecord { result: result.clone(), steps, start });
    }
}

#[cfg(test)]
#[path = "collect_tests.rs"]
mod tests;
