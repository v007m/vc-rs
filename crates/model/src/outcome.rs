use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{ActionId, FileId, InstanceId, TestId};

/// The frame an action runs in, which decides how long its saves and cleanups live.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum OwnerKey {
    /// `beforeRun` and `afterRun`.
    Run,
    /// A file's `beforeAll` and `afterAll`.
    File(FileId),
    /// One test instance.
    Instance(InstanceId),
}

/// Why an action, a test or a run did not pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Failure {
    /// The action that failed, when one did.
    pub action: Option<ActionId>,
    /// The diagnostic code (`V5105`), when the failure has one.
    pub code: Option<String>,
    /// What went wrong, for reports.
    pub message: String,
}

impl Failure {
    /// A failure with `message`, no code and no action.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self { action: None, code: None, message: message.into() }
    }

    /// The same failure with the diagnostic `code`.
    #[must_use]
    pub fn with_code(self, code: impl Into<String>) -> Self {
        Self { code: Some(code.into()), ..self }
    }

    /// The same failure, raised by `action`.
    #[must_use]
    pub fn at(self, action: ActionId) -> Self {
        Self { action: Some(action), ..self }
    }
}

/// How one action ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum ActionOutcome {
    /// Its request went through and its checks held.
    Passed,
    /// It failed.
    Failed(Failure),
}

impl ActionOutcome {
    /// The failure, when the action failed.
    #[must_use]
    pub const fn failure(&self) -> Option<&Failure> {
        match self {
            Self::Passed => None,
            Self::Failed(failure) => Some(failure),
        }
    }
}

/// How one test instance ended (D126).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum TestStatus {
    /// Every action passed.
    Passed,
    /// An action failed and no retry passed.
    Failed,
    /// A setup it needs failed (`beforeAll`, `beforeEach`, `before`); never retried.
    Blocked,
    /// Failed, then passed when `retry` re-ran the whole instance.
    Flaky,
    /// Not run: `skip`, or the run was cancelled first.
    Skipped,
    /// Failed under `allowFailure`: reported, and does not fail the run (D248).
    AllowedFailure,
}

/// A status as reports and the history name it: `passed`, `allowedFailure`.
impl fmt::Display for TestStatus {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Blocked => "blocked",
            Self::Flaky => "flaky",
            Self::Skipped => "skipped",
            Self::AllowedFailure => "allowedFailure",
        })
    }
}

impl TestStatus {
    /// The status as a person reads it: `allowed to fail` where [`fmt::Display`] writes the name
    /// stored and sent, `allowedFailure`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Blocked => "blocked",
            Self::Flaky => "flaky",
            Self::Skipped => "skipped",
            Self::AllowedFailure => "allowed to fail",
        }
    }
}

/// How a whole run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum RunStatus {
    /// No test failed or was blocked.
    Passed,
    /// A test failed or was blocked.
    Failed,
    /// Cancelled by a signal (cleanups ran unless aborted), or stopped by an engine error
    /// before it had a result.
    Cancelled,
}

impl fmt::Display for RunStatus {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        })
    }
}

/// The result of one test instance, or of a skipped test.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct TestResult {
    /// The test.
    pub test: TestId,
    /// The instance; `None` for a test skipped at plan time.
    pub instance: Option<InstanceId>,
    /// How it ended.
    pub status: TestStatus,
    /// Attempts started; 0 when it never ran.
    pub attempts: u32,
    /// The failure that decided a failed or blocked status, or the failed attempt before a
    /// flaky pass.
    pub failure: Option<Failure>,
    /// Why it was skipped, or for an allowed failure, the `allowFailure` reason (D248, D865). A
    /// result stored before the field was renamed reads as `skip_reason`.
    #[serde(alias = "skip_reason")]
    pub reason: Option<String>,
    /// How long the instance ran, by the executor's clock, from when it got its turn to its
    /// verdict, across its retries; zero for a test that never ran.
    #[serde(default)]
    pub duration: std::time::Duration,
}

/// One cleanup that ran: a failed cleanup is reported (V5107) and changes no result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct CleanupRecord {
    /// The cleanup action.
    pub action: ActionId,
    /// The frame that registered it.
    pub owner: OwnerKey,
    /// How it ended.
    pub outcome: ActionOutcome,
}

/// Instance counts by status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Totals {
    /// Passed.
    pub passed: usize,
    /// Failed.
    pub failed: usize,
    /// Blocked.
    pub blocked: usize,
    /// Flaky: they count as passed for the exit code.
    pub flaky: usize,
    /// Skipped.
    pub skipped: usize,
    /// Failed under `allowFailure`: they do not fail the run (D248).
    #[serde(default, rename = "allowedFailures")]
    pub allowed_failures: usize,
    /// Summaries that failed (D1319): they count no instance, but fail the run.
    #[serde(default, rename = "summariesFailed")]
    pub summaries_failed: usize,
}

impl Totals {
    /// Counts one more instance with `status`.
    pub const fn add(&mut self, status: TestStatus) {
        match status {
            TestStatus::Passed => self.passed += 1,
            TestStatus::Failed => self.failed += 1,
            TestStatus::Blocked => self.blocked += 1,
            TestStatus::Flaky => self.flaky += 1,
            TestStatus::Skipped => self.skipped += 1,
            TestStatus::AllowedFailure => self.allowed_failures += 1,
        }
    }

    /// Adds every count of `other`.
    pub const fn merge(&mut self, other: Self) {
        self.passed += other.passed;
        self.failed += other.failed;
        self.blocked += other.blocked;
        self.flaky += other.flaky;
        self.skipped += other.skipped;
        self.allowed_failures += other.allowed_failures;
        self.summaries_failed += other.summaries_failed;
    }

    /// The counts as every surface words them: `9 passed · 1 failed · 1 blocked · 1 skipped · 1
    /// flaky · 1 allowed to fail · 1 summary failed`, leaving out zeros after `passed`.
    #[must_use]
    pub fn summary(&self) -> String {
        let others = [
            (TestStatus::Failed, self.failed),
            (TestStatus::Blocked, self.blocked),
            (TestStatus::Skipped, self.skipped),
            (TestStatus::Flaky, self.flaky),
            (TestStatus::AllowedFailure, self.allowed_failures),
        ];
        let shown = others
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .map(|(status, count)| format!("{count} {}", status.word()));
        let summaries = (self.summaries_failed > 0).then(|| summaries_failed(self.summaries_failed));
        let words = std::iter::once(format!("{} passed", self.passed)).chain(shown).chain(summaries);
        words.collect::<Vec<_>>().join(" · ")
    }

    /// Every instance and skipped test counted.
    #[must_use]
    pub const fn total(&self) -> usize {
        self.passed + self.failed + self.blocked + self.flaky + self.skipped + self.allowed_failures
    }

    /// Failed plus blocked, plus failed summaries: what makes a run fail.
    #[must_use]
    pub const fn failures(&self) -> usize {
        self.failed + self.blocked + self.summaries_failed
    }
}

/// `1 summary failed`, `2 summaries failed`.
fn summaries_failed(count: usize) -> String {
    if count == 1 { "1 summary failed".to_owned() } else { format!("{count} summaries failed") }
}

#[cfg(test)]
#[path = "outcome_tests.rs"]
mod tests;
