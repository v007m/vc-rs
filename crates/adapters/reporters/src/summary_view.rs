//! A test's summary as the reports keep it (D1326): named and placed as its test, with its cells
//! as the run reduced them, so the JSON line, the snapshot, CTRF, `JUnit` and the HTML report all
//! read one shape. A snapshot from before summaries has none.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vc_model::{CellSummary, Location, Names, SummaryResult, SummaryScope, SummaryStatus};

use crate::encode;
use crate::view::FailureView;

/// One test's summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_structs, reason = "snapshot data the engine reads; every user is in this repo (D160)")]
pub struct SummaryView {
    /// The test's full ID.
    pub test: String,
    /// How reports name it: `<id> › summary`.
    pub label: String,
    /// The test's `name`, when it has one.
    pub name: Option<String>,
    /// The test's file ID.
    pub file: String,
    /// Where the test is written.
    pub location: Option<Location>,
    /// The test's tags.
    pub tags: Vec<String>,
    /// How the summary ended.
    pub status: SummaryStatus,
    /// Each cell, in matrix order.
    pub cells: Vec<CellSummary>,
    /// The first failing gate's failure, or why the summary is partial.
    pub failure: Option<FailureView>,
    /// The instances the test has.
    pub planned: u32,
    /// The instances that ran and sent samples.
    pub ran: u32,
    /// How the plan narrowed the test, and how many instances it has (D1347); a snapshot from
    /// before it reads as whole.
    #[serde(default)]
    pub scope: SummaryScope,
}

impl SummaryView {
    /// `summary`, named by `names`.
    pub fn of(names: &Names, summary: &SummaryResult) -> Self {
        let test = names.test(summary.test).to_owned();
        Self {
            label: format!("{test} › summary"),
            name: names.test_name(summary.test).map(str::to_owned),
            file: names.file_of(summary.test),
            location: names.test_location(summary.test),
            tags: names.tags(summary.test),
            status: summary.status,
            cells: summary.cells.clone(),
            failure: summary.failure.as_ref().map(|failure| encode::failure(names, failure)),
            planned: summary.planned,
            ran: summary.ran,
            scope: summary.scope,
            test,
        }
    }

    /// The failure's message, or nothing.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.failure.as_ref().map(|failure| failure.message.as_str())
    }
}

/// How many summaries ended each way: `{"passed", "failed", "partial", "allowedFailure"}`.
pub fn counts<'a>(statuses: impl IntoIterator<Item = &'a SummaryStatus>) -> Value {
    let mut counts = [0_usize; 4];
    for status in statuses {
        let at = match status {
            SummaryStatus::Passed => 0,
            SummaryStatus::Failed => 1,
            SummaryStatus::Partial => 2,
            SummaryStatus::AllowedFailure => 3,
        };
        if let Some(count) = counts.get_mut(at) {
            *count += 1;
        }
    }
    let [passed, failed, partial, allowed] = counts;
    json!({"passed": passed, "failed": failed, "partial": partial, "allowedFailure": allowed})
}
