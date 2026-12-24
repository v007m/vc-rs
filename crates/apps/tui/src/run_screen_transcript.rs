//! The Run tab's Transcript view (D1570, D1622): `t` in the Test view opens the chosen step's
//! conversation, else the test's first, over it; `↑↓` choose a row and `enter` opens a tool row.

use super::{RunScreen, RunView};
use crate::run_model::ConversationLine;
use crate::screen::Ask;
use crate::transcript_model::{TranscriptCursor, rows_with_tools};

impl RunScreen {
    /// Where the Transcript view is.
    pub const fn transcript(&self) -> &TranscriptCursor {
        &self.transcript
    }

    /// The conversation the Transcript view shows.
    pub fn conversation(&self) -> Option<&ConversationLine> {
        self.selected()?.conversations.get(self.transcript.conversation)
    }

    /// Opens the chosen step's conversation, else the chosen test's first, when it has one.
    pub(crate) fn open_transcript(&mut self) -> Option<Ask> {
        let test = self.selected()?;
        let step = self.chosen_step().map(|step| step.name.clone());
        let named = test.conversations.iter().position(|line| Some(crate::theme::clean(&line.action)) == step);
        let at = named.or_else(|| (!test.conversations.is_empty()).then_some(0))?;
        self.transcript = TranscriptCursor::new(at);
        self.views.push(RunView::Transcript);
        None
    }

    /// Moves the chosen row a step down or up, or a page when `page`.
    pub(crate) fn transcript_move(&mut self, down: Option<bool>, page: bool) -> Option<Ask> {
        let rows = self.conversation().map_or(0, |line| rows_with_tools(&line.transcript).len());
        self.transcript.step(rows, (down?, page));
        None
    }

    /// Opens the chosen tool row, or closes it.
    pub(crate) fn toggle_row(&mut self) -> Option<Ask> {
        let line = self.conversation()?;
        let tool = rows_with_tools(&line.transcript).get(self.transcript.row).and_then(|(_, tool)| *tool).is_some();
        if tool {
            self.transcript.toggle();
        }
        None
    }
}
