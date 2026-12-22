//! A watched run folded into what the Run tab shows: its phase and counts, the finished tests
//! grouped by file with their checks, and the latest requests.

use std::collections::{HashMap, VecDeque};

use serde_json::Value;

use vc_engine::{
    ActionId, CheckResult, Event, Exchange, Names, OwnerKey, RunFeed, RunReport, Score, SummaryGrid, SummaryResult,
    SummaryStatus, TestResult, TestStatus, Totals, Transcript, summary_grid,
};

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
}

/// One check of a finished test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckLine {
    /// Whether it held.
    pub passed: bool,
    /// Its `expect` key: `status`, `body.match.items[*].price`.
    pub label: String,
    /// The line it is written on, when the program has its file.
    pub line: Option<u32>,
    /// Why it failed: the expected and actual values, or the error it hit.
    pub detail: Option<String>,
    /// A `scores` check's value: `0.82`, `0.82 measured` for an entry that does not gate,
    /// `unknown` or `error` (D1208, D1247), with ` cached` after a verdict read from the verdict
    /// cache (D1289).
    pub score: Option<String>,
    /// Whether its score is `unknown`, which is marked `?` in the warning colour.
    pub unknown: bool,
    /// A model or plugin score's reason, which holds the judge's critique, when the check held (a
    /// failed check's `detail` has it): masked by the run, and cut to [`CRITIQUE_CHARS`] (D1249);
    /// then a plugin score's plugin, categories and own verdict (D1412).
    pub critique: Option<String>,
}

/// The most characters of a judge's critique the detail shows (D1249).
pub const CRITIQUE_CHARS: usize = 1000;

/// One finished test instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// The test's full ID, which reruns it: `users.crud#createsUser`.
    pub test: String,
    /// The instance within its file: `createsUser [repeat 2]`.
    pub label: String,
    /// How it ended.
    pub status: TestStatus,
    /// How many times it ran.
    pub attempts: u32,
    /// Where it is written: `services/users/crud.test.yaml:4`.
    pub location: Option<String>,
    /// Why it failed, was blocked or was skipped.
    pub reason: Option<String>,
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

/// What a test instance's last attempt left: its checks and its conversations.
type Left = (Vec<CheckLine>, Vec<ConversationLine>);

/// The finished tests of one file, in the order they finished.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileGroup {
    /// The file ID: `users.crud`.
    pub file: String,
    /// Its finished instances.
    pub tests: Vec<Finished>,
}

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
}

/// The run as the Run tab shows it.
#[derive(Debug, Default)]
pub struct RunModel {
    names: Option<Names>,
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
    /// The latest requests, newest last.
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
    /// Planned instances skipped at run time, as a cancelled run skips those it had not begun.
    skipped_planned: usize,
}

/// The checks of each test instance's attempt in progress. A retry runs the instance again
/// from its first action, so that action starting again begins a new attempt. Checks of
/// `beforeRun` and `beforeAll` are not kept: no test shows them.
#[derive(Debug, Default)]
struct Attempts {
    first: HashMap<OwnerKey, u32>,
    checks: HashMap<OwnerKey, Vec<CheckLine>>,
    conversations: HashMap<OwnerKey, Vec<ConversationLine>>,
}

impl Attempts {
    /// The action at `index` started in `owner`'s frame.
    fn started(&mut self, owner: OwnerKey, index: u32) {
        if matches!(owner, OwnerKey::Instance(_)) && *self.first.entry(owner).or_insert(index) == index {
            self.checks.remove(&owner);
            self.conversations.remove(&owner);
        }
    }

    /// A check of an action in `owner`'s frame.
    fn push(&mut self, owner: OwnerKey, line: CheckLine) {
        if matches!(owner, OwnerKey::Instance(_)) {
            self.checks.entry(owner).or_default().push(line);
        }
    }

    /// A looped call's conversation in `owner`'s frame.
    fn converse(&mut self, owner: OwnerKey, line: ConversationLine) {
        if matches!(owner, OwnerKey::Instance(_)) {
            self.conversations.entry(owner).or_default().push(line);
        }
    }

    /// The checks and conversations of the instance's last attempt, which is over.
    fn take(&mut self, owner: OwnerKey) -> Left {
        self.first.remove(&owner);
        (self.checks.remove(&owner).unwrap_or_default(), self.conversations.remove(&owner).unwrap_or_default())
    }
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
                *self = Self { names: Some(names.clone()), phase: Phase::Running, stopping, ..Self::default() };
            }
            RunFeed::Event(sequenced) => self.event(&sequenced.event),
            RunFeed::Missed { count } => self.missed = self.missed.saturating_add(*count),
            RunFeed::Done(report) => self.phase = Phase::Done(report.clone()),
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
            Event::ActionStarted { action, owner } => self.checks.started(*owner, action.index()),
            Event::CheckEvaluated { owner, check, .. } => self.checks.push(*owner, check_line(names, check)),
            Event::Exchanged { action, exchange, asked, .. } => {
                let asked = asked.iter().map(|note| clean(&note.line())).collect();
                let line = RequestLine { asked, ..request_line(exchange, &names.action(*action)) };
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
        let left = result.instance.map(|id| self.checks.take(OwnerKey::Instance(id))).unwrap_or_default();
        let file = names.file_of(result.test);
        let finished = finished(names, result, left);
        self.totals.add(result.status);
        if result.status == TestStatus::Skipped && result.instance.is_some() {
            self.skipped_planned += 1;
        }
        if let Some(group) = self.files.iter_mut().find(|group| group.file == file) {
            group.tests.push(finished);
        } else {
            self.files.push(FileGroup { file, tests: vec![finished] });
        }
    }
}

fn finished(names: &Names, result: &TestResult, (checks, conversations): Left) -> Finished {
    let test = names.test(result.test).to_owned();
    let instance = names.instance(result);
    let label = instance.split_once('#').map_or(instance.as_str(), |(_, label)| label).to_owned();
    let location = names.test_location(result.test).map(|at| format!("{}:{}", at.path, at.line));
    let failure = result.failure.as_ref().map(|failure| failure.message.clone());
    let reason = failure.or_else(|| result.reason.clone()).map(|reason| clean(&reason));
    Finished { test, label, status: result.status, attempts: result.attempts, location, reason, checks, conversations }
}

fn check_line(names: &Names, check: &CheckResult) -> CheckLine {
    let line = names.location(check.span).map(|at| at.line);
    let detail = (!check.passed).then(|| clean(&vc_engine::check_detail(check)));
    let score = check.score.as_ref();
    CheckLine {
        passed: check.passed,
        label: clean(&vc_engine::check_label(check)),
        line,
        detail,
        score: score.map(score_text),
        unknown: score.is_some_and(Score::is_unknown),
        critique: score.and_then(|score| critique(check.passed, score)),
    }
}

/// A held model or plugin score's reason (a failed check's `detail` has it), then a plugin
/// score's plugin, categories and own verdict (D1412).
fn critique(passed: bool, score: &Score) -> Option<String> {
    let said = (passed && (score.by_model() || score.by_plugin())).then(|| cut(&clean(&score.reason)));
    let parts: Vec<String> = said.into_iter().chain(plugin_detail(&score.raw)).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// `plugin toxicity@0.1.0 · insult, toxicity · said fail`, from a plugin score's `raw.plugin`.
fn plugin_detail(raw: &Value) -> Option<String> {
    let block = raw.get("plugin")?;
    let text = |key: &str| block.get(key).and_then(Value::as_str);
    let version = text("version").map(|version| format!("@{version}")).unwrap_or_default();
    let mut parts = vec![format!("plugin {}{version}", text("id")?)];
    let categories = block.get("categories").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let words: Vec<&str> = categories.iter().filter_map(Value::as_str).collect();
    parts.extend((!words.is_empty()).then(|| words.join(", ")));
    parts.extend(text("verdict").map(|verdict| format!("said {verdict}")));
    Some(clean(&parts.join(" · ")))
}

/// `0.82`, `0.82 measured`, `unknown`, `error`, then ` cached` for a verdict from the cache.
fn score_text(score: &Score) -> String {
    let value = Score::shown(score.value.as_ref(), score.verdict);
    let value = if score.gates { value } else { format!("{value} measured") };
    if Score::cached(&score.raw) { format!("{value} cached") } else { value }
}

/// `text` cut to [`CRITIQUE_CHARS`] characters, with `…` when cut.
fn cut(text: &str) -> String {
    match text.char_indices().nth(CRITIQUE_CHARS) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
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
    }
}

#[cfg(test)]
#[path = "run_model_tests.rs"]
mod tests;
