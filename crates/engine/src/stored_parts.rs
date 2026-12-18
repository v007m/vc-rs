//! What a stored run's report snapshot adds to its rows, for `GetRun` (D1340, D1382): each
//! summarised test's summary, each looped call's conversation named by the frame it ran in,
//! a test instance by its label as the history labels it, and the run's rollup by tag (D1452). A run with no snapshot, a load run and
//! a snapshot this `vc` cannot read add nothing: its rows still show.

use vc_adapter_reporters::{ConversationView, FailureView, OwnerView, RunSnapshot, SummaryView};
use vc_interfaces::RunRow;
use vc_model::{CellSummary, SummaryScope, SummaryStatus, TagRollup, Transcript, one_line};

use crate::Engine;
use crate::load::LOAD_KIND;

/// A test's summary in a stored run.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "stored run data the apps read and their tests build; every user is in this repo (D160)"
)]
pub struct StoredSummary {
    /// The test's full ID.
    pub test: String,
    /// How it ended.
    pub status: SummaryStatus,
    /// Each cell, in matrix order.
    pub cells: Vec<CellSummary>,
    /// The first failing gate's failure, or why it is partial.
    pub failure: Option<StoredFailure>,
    /// The instances the test has, and those that ran and sent samples.
    pub planned: u32,
    pub ran: u32,
    /// How the plan narrowed the test (D1347).
    pub scope: SummaryScope,
}

/// Why a stored summary failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "stored run data the apps read and their tests build; every user is in this repo (D160)"
)]
pub struct StoredFailure {
    pub message: String,
    pub code: Option<String>,
    /// The action it names, as reports name it.
    pub action: Option<String>,
}

/// A looped call's conversation in a stored run.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "stored run data the apps read and their tests build; every user is in this repo (D160)"
)]
pub struct StoredConversation {
    /// The action, as reports name it.
    pub action: String,
    /// The frame it ran in: its test instance's label, a file's ID or `run`.
    pub owner: String,
    /// The conversation, masked, its texts kept where the run kept the bodies.
    pub transcript: Transcript,
}

/// The parts of a stored run its snapshot gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnapshotParts {
    pub summaries: Vec<StoredSummary>,
    pub conversations: Vec<StoredConversation>,
    pub by_tag: Vec<TagRollup>,
}

impl Engine {
    /// The summaries and conversations `row`'s snapshot keeps; none when it has none.
    pub(crate) fn snapshot_parts(&self, row: &RunRow) -> SnapshotParts {
        if row.start.kind == LOAD_KIND {
            return SnapshotParts::default();
        }
        self.snapshot(row).map(|snapshot| SnapshotParts::of(&snapshot)).unwrap_or_default()
    }
}

impl SnapshotParts {
    fn of(snapshot: &RunSnapshot) -> Self {
        let summaries = snapshot.summaries().iter().map(summary).collect();
        let conversations = snapshot.conversations().iter().map(|view| conversation(snapshot, view)).collect();
        Self { summaries, conversations, by_tag: snapshot.by_tag().to_vec() }
    }
}

fn summary(view: &SummaryView) -> StoredSummary {
    StoredSummary {
        test: view.test.clone(),
        status: view.status,
        cells: view.cells.clone(),
        failure: view.failure.as_ref().map(failure),
        planned: view.planned,
        ran: view.ran,
        scope: view.scope,
    }
}

fn failure(view: &FailureView) -> StoredFailure {
    StoredFailure { message: view.message.clone(), code: view.code.clone(), action: view.action.clone() }
}

fn conversation(snapshot: &RunSnapshot, view: &ConversationView) -> StoredConversation {
    let owner = match &view.owner {
        OwnerView::Instance { instance } => snapshot
            .instance_label(*instance)
            .map_or_else(|| format!("instance {instance}"), |label| one_line(label).into_owned()),
        OwnerView::File { file } => file.clone(),
        OwnerView::Run => "run".to_owned(),
    };
    StoredConversation { action: view.action.clone(), owner, transcript: view.transcript.clone() }
}

#[cfg(test)]
#[path = "stored_parts_tests.rs"]
mod tests;
