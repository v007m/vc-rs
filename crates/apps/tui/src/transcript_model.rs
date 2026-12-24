//! The Run tab's Transcript view state (D1570, D1622): the conversation shown, its chosen row and
//! the tool rows `enter` opened; and each row of a transcript with the tool call it shows.

use std::collections::BTreeSet;

use vc_engine::{Speaker, ToolRecord, Transcript, TranscriptRow};

use crate::screen::clamp_step;

/// Rows a page key moves.
const PAGE: usize = 10;

/// Where the Transcript view is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TranscriptCursor {
    /// The conversation shown, by its place in the test's.
    pub conversation: usize,
    /// The chosen row.
    pub row: usize,
    /// The tool rows opened, by row.
    pub open: BTreeSet<usize>,
}

impl TranscriptCursor {
    /// The first row of conversation `conversation`, none opened.
    pub fn new(conversation: usize) -> Self {
        Self { conversation, ..Self::default() }
    }

    /// Moves the chosen row a step, or a page, among `rows`.
    pub fn step(&mut self, rows: usize, (down, page): (bool, bool)) {
        let times = if page { PAGE } else { 1 };
        self.row = (0..times).fold(self.row, |row, _| clamp_step(row, rows, down));
    }

    /// Opens the chosen row when it is closed, else closes it.
    pub fn toggle(&mut self) {
        if !self.open.remove(&self.row) {
            self.open.insert(self.row);
        }
    }
}

/// Each row of `transcript` as [`Transcript::rows`] gives them, a tool row with its call: the
/// rows show the first turns' calls in order, so the calls are taken in order too.
pub fn rows_with_tools(transcript: &Transcript) -> Vec<(TranscriptRow, Option<&ToolRecord>)> {
    let mut tools = transcript.turns.iter().flat_map(|turn| &turn.tools);
    let rows = transcript.rows().rows.into_iter();
    rows.map(|row| {
        let tool = if row.speaker == Speaker::Tool { tools.next() } else { None };
        (row, tool)
    })
    .collect()
}

#[cfg(test)]
#[path = "transcript_model_tests.rs"]
mod tests;
