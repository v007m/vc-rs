//! A watched run folded into what the Run tab shows: its phase and counts, the finished tests
//! grouped by file with their checks, and the latest requests.

use std::collections::VecDeque;

use vc_engine::{
    ActionId, Event, Exchange, Names, OwnerKey, RunFeed, RunReport, SummaryGrid, SummaryResult, SummaryStatus,
    TestResult, TestStatus, Totals, Transcript, summary_grid,
};

use crate::attempts::{Attempts, Left};
pub use crate::check_line::CheckLine;
use crate::check_line::check_line;
use crate::exchange_model::KeptExchange;
use crate::exchange_store::ExchangeStore;
use crate::request_order::{Place, RequestOrder};
use crate::run_screen::failing;
use crate::run_tree::{self, Order};
use crate::theme::{clean, first_line};

/// The requests kept for the Requests pane, newest last.
const REQUESTS: usize = 200;

/// Where the run is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Nothing has run yet.
    #[default]
    Idle,
    /// Asked for; the feed has not started.
    Starting,
    /// The feed has started.
    Running,
    /// The run ended and its reporters have finished.
    Done(RunReport),
    /// The run could not start or ended in an error.
    Failed(String),
    /// A run read from the history, by number, shown until the next run starts (D1587).
    Stored(u64),
}

pub use crate::step_line::StepLine;

/// One finished test instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// The test's full ID, which reruns it: `users.crud#createsUser`.
    pub test: String,
    /// The instance within its file: `createsUser [repeat 2]`.
    pub label: String,
    /// How it ended.
    pub status: TestStatus,
    /// Its place among the run's finished instances, which keys its kept exchanges.
    pub key: usize,
    /// Its place in its file's tree (D1584).
    pub order: Order,
    /// How many times it ran.
    pub attempts: u32,
    /// How long it ran, across its attempts.
    pub duration: std::time::Duration,
    /// Where it is written: `services/users/crud.test.yaml:4`.
    pub location: Option<String>,
    /// Its tags, the file's first, for the filter line (D1585).
    pub tags: Vec<String>,
    /// Why it failed, was blocked or was skipped.
    pub reason: Option<String>,
    /// Its last attempt's steps, in the order they started (D1566).
    pub steps: Vec<StepLine>,
    /// Its checks, in the order they ran.
    pub checks: Vec<CheckLine>,
    /// Its looped calls' conversations, in the order they ended (D1368).
    pub conversations: Vec<ConversationLine>,
}

/// A looped call's conversation, masked by the run (D1368).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationLine {
    /// The step: its `id`, else `call <api>`.
    pub action: String,
    pub transcript: Transcript,
}

pub use crate::run_tree::FileGroup;

/// A summarised test's summary, as its grid (D1325).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SummaryLine {
    /// The test's full ID: `support.answers#answersRefunds`.
    pub test: String,
    /// How it ended.
    pub status: SummaryStatus,
    /// Its statistics by cell, worded as the console prints them.
    pub grid: SummaryGrid,
    /// Why it failed or was not judged.
    pub message: Option<String>,
}

/// One request a run sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestLine {
    /// `GET /users?page=2`.
    pub request: String,
    /// The response's status code.
    pub status: u16,
    /// The whole exchange's time.
    pub millis: u128,
    /// The action that sent it: `call users#list`.
    pub by: String,
    /// What its asking pipes got, a line each (D1521); masked by the run.
    pub asked: Vec<String>,
    /// Its place in plan order, which the pane takes once the run is done (D1565).
    pub place: Place,
}

/// The run as the Run tab shows it.
#[derive(Debug, Default)]
pub struct RunModel {
    names: Option<Names>,
    order: RequestOrder,
    /// Where the run is.
    pub phase: Phase,
    /// The instances the plan holds.
    pub planned: usize,
    /// The finished instances by status.
    pub totals: Totals,
    /// The finished tests by file, the files in the order they first finished a test.
    pub files: Vec<FileGroup>,
    /// Each summarised test's summary, in the order they came (after the test's last instance).
    pub summaries: Vec<SummaryLine>,
    /// The latest requests, newest last while the run goes, then in plan order (D1565).
    pub requests: VecDeque<RequestLine>,
    /// Every request the run has sent, those [`Self::requests`] no longer keeps included.
    pub sent: u64,
    /// Events the feed dropped because the screen fell behind.
    pub missed: u64,
    /// Whether `x` asked for the run to stop.
    pub stopping: bool,
    /// Why the run asked for did not start, the last run's results still shown.
    pub refused: Option<String>,
    /// Where the last run had got to when this one was asked for.
    before: Option<Phase>,
    checks: Attempts,
    /// The finished instances' exchanges, as many as the caps keep (D1567).
    exchanges: ExchangeStore,
    /// How many instances have finished, which keys the next one's exchanges.
    ended: usize,
    /// Planned instances skipped at run time, as a cancelled run skips those it had not begun.
    skipped_planned: usize,
}

impl RunModel {
    /// A run was asked for: the last one's results stay until its feed starts, so a run that
    /// is refused or cannot start leaves them shown.
    pub fn ask(&mut self) {
        self.before = Some(std::mem::replace(&mut self.phase, Phase::Starting));
        (self.stopping, self.refused) = (false, None);
    }

    /// Whether a run is asked for or in progress.
    pub const fn busy(&self) -> bool {
        matches!(self.phase, Phase::Starting | Phase::Running)
    }

    /// How many of the planned instances have finished, those skipped at run time included; a
    /// test skipped when the run was planned is not planned.
    pub const fn finished(&self) -> usize {
        let totals = &self.totals;
        totals.passed + totals.failed + totals.blocked + totals.flaky + totals.allowed_failures + self.skipped_planned
    }

    /// Folds the next item of the feed in.
    pub fn feed(&mut self, item: &RunFeed) {
        match item {
            RunFeed::Started(names) => {
                let stopping = self.stopping;
                let (order, files) = (RequestOrder::new(names), run_tree::planned(names));
                let names = Some(names.clone());
                *self = Self { names, order, files, phase: Phase::Running, stopping, ..Self::default() };
            }
            RunFeed::Event(sequenced) => self.event(&sequenced.event),
            RunFeed::Missed { count } => self.missed = self.missed.saturating_add(*count),
            RunFeed::Done(report) => {
                self.phase = Phase::Done(report.clone());
                self.requests.make_contiguous().sort_by_key(|line| line.place);
            }
            _ => {}
        }
    }

    /// The run could not start, the last one's results kept, or it ended in an error.
    pub fn failed(&mut self, reason: &str) {
        let reason = first_line(reason);
        match self.before.take() {
            Some(before) if self.phase == Phase::Starting => (self.phase, self.refused) = (before, Some(reason)),
            _ => self.phase = Phase::Failed(reason),
        }
    }

    fn event(&mut self, event: &Event) {
        let Some(names) = self.names.as_ref() else { return };
        match event {
            Event::RunStarted { instances, .. } => self.planned = *instances,
            Event::ActionStarted { action, owner } => {
                if let OwnerKey::Instance(instance) = owner {
                    run_tree::started(&mut self.files, *instance);
                }
                self.checks.started(*owner, *action, clean(&names.action(*action)));
            }
            Event::ActionFinished { action, owner, outcome } => {
                self.checks.finished(*owner, *action, outcome.failure().is_some());
            }
            Event::CheckEvaluated { owner, check, .. } => self.checks.push(*owner, check_line(names, check)),
            Event::Exchanged { action, owner, exchange, asked } => {
                let asked = asked.iter().map(|note| clean(&note.line())).collect();
                let place = self.order.place(names, *owner);
                let line = RequestLine { asked, place, ..request_line(exchange, &names.action(*action)) };
                let kept = || KeptExchange::new(exchange, line.asked.clone());
                self.checks.exchanged((*owner, *action), &line, kept);
                self.sent = self.sent.saturating_add(1);
                self.requests.push_back(line);
                if self.requests.len() > REQUESTS {
                    self.requests.pop_front();
                }
            }
            Event::Conversed { action, owner, transcript } => self.converse(*action, *owner, transcript),
            Event::TestFinished { result } => self.finish(result),
            Event::SummaryFinished { summary } => self.summarise(summary),
            _ => {}
        }
    }

    /// The exchange at `index` of the instance finished as `key`, while it is kept.
    pub fn exchange(&self, key: usize, index: usize) -> Option<&KeptExchange> {
        self.exchanges.get(key, index)
    }

    /// The finished run's number in the history, once it has one.
    pub const fn run_number(&self) -> Option<u64> {
        match &self.phase {
            Phase::Done(report) => report.run,
            Phase::Stored(run) => Some(*run),
            _ => None,
        }
    }

    /// The summary of `test`, when it has one.
    pub fn summary(&self, test: &str) -> Option<&SummaryLine> {
        self.summaries.iter().find(|summary| summary.test == test)
    }

    fn summarise(&mut self, summary: &SummaryResult) {
        let Some(names) = self.names.as_ref() else { return };
        let test = names.test(summary.test).to_owned();
        if summary.status == SummaryStatus::Failed {
            self.totals.summaries_failed += 1;
        }
        let grid = summary_grid(&summary.cells, summary.status, (summary.ran, summary.planned, summary.scope));
        let message = summary.failure.as_ref().map(|failure| clean(&failure.message));
        self.summaries.push(SummaryLine { test, status: summary.status, grid, message });
    }

    fn converse(&mut self, action: ActionId, owner: OwnerKey, transcript: &Transcript) {
        let Some(names) = self.names.as_ref() else { return };
        let line = ConversationLine { action: names.action(action), transcript: transcript.clone() };
        self.checks.converse(owner, line);
    }

    fn finish(&mut self, result: &TestResult) {
        let Some(names) = self.names.as_ref() else { return };
        let mut left = result.instance.map(|id| self.checks.take(OwnerKey::Instance(id))).unwrap_or_default();
        let file = names.file_of(result.test);
        let key = self.ended;
        self.ended += 1;
        self.exchanges.keep(key, std::mem::take(&mut left.exchanges), failing(result.status));
        let position = result.instance.and_then(|id| self.order.position(id)).unwrap_or(usize::MAX);
        let order = (run_tree::line(names.test_location(result.test)), position);
        let finished = Finished { key, order, ..finished(names, result, left) };
        self.totals.add(result.status);
        if result.status == TestStatus::Skipped && result.instance.is_some() {
            self.skipped_planned += 1;
        }
        run_tree::finished(&mut self.files, (file, finished), result.instance);
    }
}

fn finished(names: &Names, result: &TestResult, left: Left) -> Finished {
    let test = names.test(result.test).to_owned();
    let label = run_tree::inner(&names.instance(result));
    let location = names.test_location(result.test).map(|at| format!("{}:{}", at.path, at.line));
    let failure = result.failure.as_ref().map(|failure| failure.message.clone());
    let reason = failure.or_else(|| result.reason.clone()).map(|reason| clean(&reason));
    let Left { steps, checks, conversations, .. } = left;
    let (status, attempts, duration) = (result.status, result.attempts, result.duration);
    Finished {
        test,
        label,
        status,
        key: 0,
        order: (0, 0),
        attempts,
        duration,
        location,
        tags: names.tags(result.test),
        reason,
        steps,
        checks,
        conversations,
    }
}

fn request_line(exchange: &Exchange, by: &str) -> RequestLine {
    let request = &exchange.request;
    let target = request.plugin_target().map_or_else(
        || {
            let uri = &request.uri;
            let target = uri.path_and_query().map_or_else(|| uri.path().to_owned(), ToString::to_string);
            format!("{} {target}", request.method)
        },
        |(plugin, type_name)| format!("{plugin}/{type_name}"),
    );
    RequestLine {
        request: clean(&target),
        status: exchange.response.status.as_u16(),
        millis: exchange.timing.total.as_millis(),
        by: clean(by),
        asked: Vec::new(),
        place: Place::default(),
    }
}
#[path = "stored_model.rs"]
mod stored;
