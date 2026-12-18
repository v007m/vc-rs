//! The canonical result (D43): a CTRF document, with what CTRF has no field for (lifecycle,
//! failed teardown blocks, blocked-by, checks with their source lines) under its `extra`
//! objects. A failed teardown block changes no count (D304). An `unknown` score holds, so its
//! test keeps its status; the score says `unknown` under the test's checks, and the run's
//! `judges` totals count it (D1295). Each summarised test adds a case, `<id> › summary`, so a
//! dashboard shows the summary that failed the run (D1326). A looped call's conversation is under
//! its test's `extra.conversations`, a lifecycle block's under the run's (D1368). The run's
//! rollup by tag is the run's `extra.byTag` (D1452).

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;
use vc_interfaces::{Artifact, ReportError};
use vc_model::{SummaryStatus, TagRollup, TestStatus};

use crate::conversation_view::ConversationView;
use crate::judges::JudgeTally;
use crate::summary_view::{self, SummaryView};
use crate::teardown::TeardownView;
use crate::view::TestView;
use crate::view::{AbandonedView, CheckView, CleanupView, ExchangeView, FailureView, RunFacts, StepView};
use crate::{Destination, Format, RunSnapshot, encode, text};

/// The file the format writes.
const FILE: &str = "ctrf.json";

/// The CTRF specification version the document follows.
const SPEC_VERSION: &str = "0.2.0";

/// Writes `ctrf.json`.
#[derive(Clone, Copy, Debug)]
pub struct CtrfFormat;

impl Format for CtrfFormat {
    fn render(&self, snapshot: &RunSnapshot, destination: &dyn Destination) -> Result<Vec<Artifact>, ReportError> {
        let bytes = serde_json::to_vec_pretty(&document(snapshot))
            .map_err(|error| ReportError::Encode { reporter: "ctrf".to_owned(), reason: error.to_string() })?;
        let path = destination.save(FILE, &bytes)?;
        Ok(vec![Artifact::new("ctrf", path)])
    }
}

/// The document, written straight from the views: a run's checks grow with its requests, and
/// building a `Value` tree of them first cost more than the writing (D769).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Document<'a> {
    report_format: &'static str,
    spec_version: &'static str,
    results: Results<'a>,
}

#[derive(Serialize)]
struct Results<'a> {
    tool: Tool,
    summary: Summary,
    tests: Vec<Test<'a>>,
    environment: Environment<'a>,
    extra: RunExtra<'a>,
}

#[derive(Serialize)]
struct Tool {
    name: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Environment<'a> {
    app_name: &'a str,
}

/// CTRF's summary: blocked counts as failed and flaky as passed, as the exit code does.
#[derive(Serialize)]
struct Summary {
    tests: usize,
    passed: usize,
    failed: usize,
    pending: usize,
    skipped: usize,
    other: usize,
    start: u64,
    stop: u64,
}

/// The run's own record: what CTRF's summary cannot say, with the seed that repeats its data
/// (`--seed`, D131) and the `name` of each profile that gives one.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RunExtra<'a> {
    status: &'static str,
    totals: Value,
    seed: Option<u64>,
    profiles: &'a [String],
    profile_names: &'a BTreeMap<String, String>,
    lifecycle: &'a [StepView],
    cleanups: &'a [CleanupView],
    abandoned: &'a [AbandonedView],
    teardown_failures: &'a [TeardownView],
    setup_failures: &'a [TeardownView],
    /// The run's model score totals (D1294), when it had a model score.
    #[serde(skip_serializing_if = "Option::is_none")]
    judges: Option<JudgeTally>,
    /// The summaries by status (D1326), when the run had one.
    #[serde(skip_serializing_if = "Option::is_none")]
    summaries: Option<Value>,
    /// The looped calls of the lifecycle blocks (D1368), when any ran.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    conversations: Vec<&'a ConversationView>,
    /// The run's rollup by tag (D1452), when a test had a tag of a known or named namespace.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    by_tag: &'a [TagRollup],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Test<'a> {
    name: &'a str,
    status: &'static str,
    duration: u64,
    start: u64,
    stop: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
    raw_status: &'static str,
    tags: &'a [String],
    file_path: Option<&'a str>,
    line: Option<u32>,
    retries: u32,
    flaky: bool,
    extra: CaseExtra<'a>,
}

/// A case's `extra`: an instance's record, or a summary's (D1326).
#[derive(Serialize)]
#[serde(untagged)]
enum CaseExtra<'a> {
    Test(TestExtra<'a>),
    Summary { summary: &'a SummaryView },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TestExtra<'a> {
    id: &'a str,
    name: Option<&'a str>,
    file: &'a str,
    file_name: Option<&'a str>,
    instance: Option<u32>,
    attempts: u32,
    failure: Option<&'a FailureView>,
    blocked_by: Option<&'a str>,
    reason: Option<&'a str>,
    checks: Vec<&'a CheckView>,
    steps: &'a [StepView],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    streams: Vec<Stream<'a>>,
    /// Its looped calls' conversations (D1368), when any ran.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    conversations: Vec<&'a ConversationView>,
}

/// A stream call's kept messages under its action and URL (D429).
#[derive(Serialize)]
struct Stream<'a> {
    action: &'a str,
    url: &'a str,
    messages: &'a [Value],
    truncated: bool,
}

fn document(snapshot: &RunSnapshot) -> Document<'_> {
    let run = &snapshot.run;
    let results = Results {
        tool: Tool { name: "vibranium", version: env!("CARGO_PKG_VERSION") },
        summary: summary(run, &snapshot.summaries),
        tests: snapshot
            .tests
            .iter()
            .map(|view| test(view, (run.started_ms, &snapshot.conversations)))
            .chain(snapshot.summaries.iter().map(|view| summarised(view, run.started_ms)))
            .collect(),
        environment: Environment { app_name: snapshot.project() },
        extra: extra(snapshot),
    };
    Document { report_format: "CTRF", spec_version: SPEC_VERSION, results }
}

fn extra(snapshot: &RunSnapshot) -> RunExtra<'_> {
    let run = &snapshot.run;
    RunExtra {
        status: encode::run_status(run.status),
        totals: encode::totals(run.totals),
        seed: run.seed,
        profiles: &run.profiles,
        profile_names: &snapshot.profile_names,
        lifecycle: &snapshot.lifecycle,
        cleanups: &snapshot.cleanups,
        abandoned: &snapshot.abandoned,
        teardown_failures: &snapshot.teardown_failures,
        setup_failures: &snapshot.setup_failures,
        judges: Some(JudgeTally::of_snapshot(snapshot)).filter(JudgeTally::ran),
        summaries: (!snapshot.summaries.is_empty())
            .then(|| summary_view::counts(snapshot.summaries.iter().map(|view| &view.status))),
        conversations: ConversationView::of_lifecycle(&snapshot.conversations),
        by_tag: snapshot.by_tag(),
    }
}

fn test<'a>(view: &'a TestView, (started_ms, conversations): (u64, &'a [ConversationView])) -> Test<'a> {
    let start = view.start_ms.map_or(0, |start| started_ms.saturating_add(start));
    let stop = view.start_ms.map_or(0, |_| started_ms.saturating_add(view.stop_ms));
    Test {
        name: &view.label,
        status: status(view.status),
        duration: view.duration_ms(),
        start,
        stop,
        message: view.message.as_deref(),
        raw_status: text::status(view.status),
        tags: &view.tags,
        file_path: view.location.as_ref().map(|at| at.path.as_str()),
        line: view.location.as_ref().map(|at| at.line),
        retries: view.attempts.saturating_sub(1),
        flaky: view.status == TestStatus::Flaky,
        extra: CaseExtra::Test(test_extra(view, ConversationView::of_instance(conversations, view.instance))),
    }
}

/// A summarised test's own case, `<id> › summary` (D1326), its stats under `extra.summary`.
fn summarised(view: &SummaryView, started_ms: u64) -> Test<'_> {
    let (status, raw_status) = summary_status(view.status);
    Test {
        name: &view.label,
        status,
        duration: 0,
        start: started_ms,
        stop: started_ms,
        message: view.message(),
        raw_status,
        tags: &view.tags,
        file_path: view.location.as_ref().map(|at| at.path.as_str()),
        line: view.location.as_ref().map(|at| at.line),
        retries: 0,
        flaky: false,
        extra: CaseExtra::Summary { summary: view },
    }
}

/// CTRF's status of a summary, and its own word: partial is `skipped`, an allowed failure `other`.
const fn summary_status(status: SummaryStatus) -> (&'static str, &'static str) {
    let ctrf = match status {
        SummaryStatus::Passed => "passed",
        SummaryStatus::Failed => "failed",
        SummaryStatus::Partial => "skipped",
        SummaryStatus::AllowedFailure => "other",
    };
    (ctrf, status.key())
}

fn test_extra<'a>(view: &'a TestView, conversations: Vec<&'a ConversationView>) -> TestExtra<'a> {
    let streamed = view.exchanges.iter().filter(|exchange| !exchange.messages.is_empty());
    TestExtra {
        id: &view.id,
        name: view.name.as_deref(),
        file: &view.file,
        file_name: view.file_name.as_deref(),
        instance: view.instance,
        attempts: view.attempts,
        failure: view.failure.as_ref(),
        blocked_by: view.blocked_by.as_deref(),
        reason: view.reason.as_deref(),
        checks: view.checks().collect(),
        steps: &view.steps,
        streams: streamed.map(stream).collect(),
        conversations,
    }
}

fn stream(exchange: &ExchangeView) -> Stream<'_> {
    Stream { action: &exchange.action, url: &exchange.url, messages: &exchange.messages, truncated: exchange.truncated }
}

/// The counts, each summary a case beside the instances; a failed summary is in `failures()`.
fn summary(run: &RunFacts, summaries: &[SummaryView]) -> Summary {
    let totals = run.totals;
    let count = |wanted: SummaryStatus| summaries.iter().filter(|view| view.status == wanted).count();
    Summary {
        tests: totals.total() + summaries.len(),
        passed: totals.passed + totals.flaky + count(SummaryStatus::Passed),
        failed: totals.failures(),
        pending: 0,
        skipped: totals.skipped + count(SummaryStatus::Partial),
        other: totals.allowed_failures + count(SummaryStatus::AllowedFailure),
        start: run.started_ms,
        stop: run.started_ms.saturating_add(run.duration_ms),
    }
}

/// CTRF's status; `rawStatus` keeps Vibranium's own. An allowed failure is `other` (D248).
const fn status(status: TestStatus) -> &'static str {
    match status {
        TestStatus::Passed | TestStatus::Flaky => "passed",
        TestStatus::Failed | TestStatus::Blocked => "failed",
        TestStatus::Skipped => "skipped",
        TestStatus::AllowedFailure => "other",
    }
}

#[cfg(test)]
#[path = "ctrf_tests.rs"]
mod tests;
