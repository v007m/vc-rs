//! The resolved, serializable shape of a run: what the file formats render and what the history
//! keeps as the run's snapshot (D167).
//!
//! Every ID is already turned into the text a reader sees, so a snapshot renders without the
//! program it came from. Exchanges are the redacted ones, cut at `history.maxBodySize`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vc_interfaces::{ExchangeRow, ReportError, RunSummary};
use vc_model::{AskedNote, Location, RunStatus, TagRollup, TestStatus, Totals};

use crate::conversation_view::ConversationView;
use crate::score_view::ScoreView;
use crate::summary_view::SummaryView;
use crate::teardown::TeardownView;

/// The snapshot layout; a snapshot of another version is refused, not misread.
const VERSION: u32 = 1;

/// The name the reports give a run whose config has no `project`.
const DEFAULT_PROJECT: &str = "vibranium";

/// Which frame an action ran in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[expect(clippy::exhaustive_enums, reason = "the three frames an action runs in (D160)")]
pub enum OwnerView {
    Run,
    File { file: String },
    Instance { instance: u32 },
}

/// Why an action or a test failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(clippy::exhaustive_structs, reason = "snapshot data the engine reads; every user is in this repo (D160)")]
pub struct FailureView {
    pub message: String,
    pub code: Option<String>,
    pub action: Option<String>,
}

/// One evaluated `expect` check.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckView {
    pub key: String,
    pub passed: bool,
    pub expected: Value,
    pub actual: Option<Value>,
    pub diff: Option<String>,
    pub error: Option<String>,
    pub code: Option<String>,
    pub origin: String,
    pub location: Option<Location>,
    /// A `scores` check's score (D1208); a snapshot from before scores has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<ScoreView>,
}

/// One finished action with its checks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepView {
    pub action: String,
    pub owner: OwnerView,
    pub status: String,
    pub failure: Option<FailureView>,
    pub checks: Vec<CheckView>,
}

/// One cleanup that ran.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupView {
    pub action: String,
    pub owner: OwnerView,
    pub status: String,
    pub failure: Option<FailureView>,
}

/// A cleanup that never ran.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbandonedView {
    pub action: String,
    pub owner: OwnerView,
}

/// Per-phase timings in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimingView {
    pub dns: Option<f64>,
    pub connect: Option<f64>,
    pub tls: Option<f64>,
    pub first_byte: f64,
    pub download: f64,
    pub total: f64,
}

/// One redacted request and response; bodies are text, and they and a stream's messages are cut
/// at `history.maxBodySize`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeView {
    pub action: String,
    pub api: Option<String>,
    pub method: String,
    pub url: String,
    pub status: u16,
    pub timing: TimingView,
    pub request_headers: Vec<(String, String)>,
    pub response_headers: Vec<(String, String)>,
    pub request_body: Option<String>,
    pub response_body: Option<String>,
    /// What a stream call received, each message's fields as an object, kept and cut as the
    /// bodies are (D429).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<serde_json::Value>,
    pub truncated: bool,
    /// What the call's asking pipes got (D1468), on its first exchange only, masked; kept with
    /// the snapshot so the HTML report shows them (D1521).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<AskedNote>,
}

/// One finished test instance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestView {
    pub id: String,
    pub label: String,
    /// The test's `name`; a snapshot from before names were kept has none.
    #[serde(default)]
    pub name: Option<String>,
    pub file: String,
    /// The `name` of the test's file.
    #[serde(default)]
    pub file_name: Option<String>,
    pub status: TestStatus,
    pub instance: Option<u32>,
    pub example_row: Option<u32>,
    pub repeat_index: u32,
    pub attempts: u32,
    /// When it started, in milliseconds after the run started as its first event arrived, and
    /// that start plus the duration the executor measured (D305); no start: it never ran.
    pub start_ms: Option<u64>,
    pub stop_ms: u64,
    pub location: Option<Location>,
    pub tags: Vec<String>,
    pub failure: Option<FailureView>,
    pub blocked_by: Option<String>,
    /// A snapshot stored before the rename (D865) calls it `skipReason`.
    #[serde(alias = "skipReason")]
    pub reason: Option<String>,
    pub message: Option<String>,
    /// The failed checks or the failure as plain text, with source excerpts.
    pub detail: String,
    pub steps: Vec<StepView>,
    pub exchanges: Vec<ExchangeView>,
}

impl TestView {
    /// How long the test ran, zero when it never started.
    pub fn duration_ms(&self) -> u64 {
        self.start_ms.map_or(0, |start| self.stop_ms.saturating_sub(start))
    }

    /// The label followed by the test's `name`, as the console shows it:
    /// `users.crud#listsUsers — Lists every user`.
    pub fn titled(&self) -> String {
        self.name.as_ref().map_or_else(|| self.label.clone(), |name| format!("{} — {name}", self.label))
    }

    /// Every check of every step, in run order.
    pub fn checks(&self) -> impl Iterator<Item = &CheckView> {
        self.steps.iter().flat_map(|step| &step.checks)
    }
}

/// The run as a whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_structs, reason = "run facts the engine fills in; every user is in this repo (D160)")]
pub struct RunFacts {
    /// The history's run number; zero when the history is off.
    pub id: u64,
    pub status: RunStatus,
    pub totals: Totals,
    /// When the run started, in Unix milliseconds.
    pub started_ms: u64,
    pub duration_ms: u64,
    pub profiles: Vec<String>,
    pub seed: Option<u64>,
}

impl RunFacts {
    /// The facts of history run `id` that ended as `summary` says; no seed.
    #[must_use]
    pub fn of(id: u64, summary: &RunSummary) -> Self {
        Self {
            id,
            status: summary.status,
            totals: summary.totals,
            started_ms: summary.started_ms,
            duration_ms: crate::text::millis(summary.duration),
            profiles: summary.profiles.clone(),
            seed: None,
        }
    }
}

/// Everything a report format needs: the run, its files in run order, its tests, and the
/// lifecycle blocks and cleanups around them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunSnapshot {
    version: u32,
    pub(crate) run: RunFacts,
    /// The config's `project`; a snapshot from before it was kept has none.
    #[serde(default)]
    pub(crate) project: Option<String>,
    /// The `name` of each active profile that gives one, by its ID.
    #[serde(default)]
    pub(crate) profile_names: BTreeMap<String, String>,
    pub(crate) files: Vec<String>,
    pub(crate) tests: Vec<TestView>,
    pub(crate) lifecycle: Vec<StepView>,
    pub(crate) cleanups: Vec<CleanupView>,
    pub(crate) abandoned: Vec<AbandonedView>,
    /// The teardown blocks that failed; a snapshot from before they were kept has none.
    #[serde(default)]
    pub(crate) teardown_failures: Vec<TeardownView>,
    /// The setup blocks (`beforeAll`, `beforeRun`) that failed (D971); older snapshots have none.
    #[serde(default)]
    pub(crate) setup_failures: Vec<TeardownView>,
    /// Each summarised test's summary, in the order they were reduced (D1326); older snapshots
    /// have none.
    #[serde(default)]
    pub(crate) summaries: Vec<SummaryView>,
    /// Each looped call's conversation, in the order their actions ended, tests' with their
    /// test (D1368); older snapshots have none.
    #[serde(default)]
    pub(crate) conversations: Vec<ConversationView>,
    /// The run's rollup by tag, as the run summary carries it (D1452, D1498); older snapshots
    /// have none.
    #[serde(default)]
    pub(crate) by_tag: Vec<TagRollup>,
}

/// The parts of a snapshot the recorder gathers, before the run facts are known.
#[derive(Debug, Default)]
pub struct Gathered {
    pub project: Option<String>,
    pub profile_names: BTreeMap<String, String>,
    pub files: Vec<String>,
    pub tests: Vec<TestView>,
    pub lifecycle: Vec<StepView>,
    pub cleanups: Vec<CleanupView>,
    pub abandoned: Vec<AbandonedView>,
    pub teardown_failures: Vec<TeardownView>,
    pub setup_failures: Vec<TeardownView>,
    pub summaries: Vec<SummaryView>,
    pub conversations: Vec<ConversationView>,
    pub by_tag: Vec<TagRollup>,
}

impl RunSnapshot {
    pub(crate) fn new(run: RunFacts, gathered: Gathered) -> Self {
        let Gathered {
            project,
            profile_names,
            files,
            tests,
            lifecycle,
            cleanups,
            abandoned,
            teardown_failures,
            setup_failures,
            summaries,
            conversations,
            by_tag,
        } = gathered;
        let version = VERSION;
        Self {
            version,
            run,
            project,
            profile_names,
            files,
            tests,
            lifecycle,
            cleanups,
            abandoned,
            teardown_failures,
            setup_failures,
            summaries,
            conversations,
            by_tag,
        }
    }

    /// The setup blocks that failed, as the console names them: `beforeAll in users.crud`,
    /// `beforeRun` (D971).
    #[must_use]
    pub fn setup_failed(&self) -> Vec<String> {
        self.setup_failures.iter().map(TeardownView::label).collect()
    }

    /// The teardown blocks that failed, as the console names them: `afterAll in users.crud`,
    /// `afterRun` (D279, D304).
    #[must_use]
    pub fn teardown_failed(&self) -> Vec<String> {
        self.teardown_failures.iter().map(TeardownView::label).collect()
    }

    /// The project's display name: the config's `project`, else `vibranium`.
    pub(crate) fn project(&self) -> &str {
        self.project.as_deref().unwrap_or(DEFAULT_PROJECT)
    }

    /// The run this snapshot is of.
    #[must_use]
    pub const fn run(&self) -> &RunFacts {
        &self.run
    }

    /// Each summarised test's summary, in the order they were reduced (D1326).
    #[must_use]
    pub fn summaries(&self) -> &[SummaryView] {
        &self.summaries
    }

    /// Each looped call's conversation, in the order their actions ended (D1368).
    #[must_use]
    pub fn conversations(&self) -> &[ConversationView] {
        &self.conversations
    }

    /// The run's rollup by tag (D1452).
    #[must_use]
    pub fn by_tag(&self) -> &[TagRollup] {
        &self.by_tag
    }

    /// The label of the test instance numbered `instance` in the plan, as the run printed it.
    #[must_use]
    pub fn instance_label(&self, instance: u32) -> Option<&str> {
        self.tests.iter().find(|test| test.instance == Some(instance)).map(|test| test.label.as_str())
    }

    /// Every test's exchanges as history rows, their bodies kept and cut as the run kept them.
    #[must_use]
    pub fn exchanges(&self) -> Vec<ExchangeRow> {
        self.tests.iter().flat_map(|test| &test.exchanges).map(crate::rows::exchange).collect()
    }

    /// The snapshot as JSON, the form the history keeps.
    ///
    /// # Errors
    ///
    /// [`ReportError::Encode`] when it cannot be encoded.
    pub fn to_json(&self) -> Result<Vec<u8>, ReportError> {
        serde_json::to_vec(self).map_err(|error| snapshot_error(&error.to_string()))
    }

    /// A snapshot read back from [`RunSnapshot::to_json`].
    ///
    /// # Errors
    ///
    /// [`ReportError::Encode`] when the bytes are not a snapshot this `vc` can read.
    pub fn from_json(bytes: &[u8]) -> Result<Self, ReportError> {
        let snapshot: Self = serde_json::from_slice(bytes).map_err(|error| snapshot_error(&error.to_string()))?;
        if snapshot.version != VERSION {
            let reason = format!("layout {} is not {VERSION}; re-run the tests to report them", snapshot.version);
            return Err(snapshot_error(&reason));
        }
        Ok(snapshot)
    }
}

fn snapshot_error(reason: &str) -> ReportError {
    ReportError::Encode { reporter: "snapshot".to_owned(), reason: reason.to_owned() }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
