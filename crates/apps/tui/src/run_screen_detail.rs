//! The Run tab's Test and Exchange views (D1566, D1567): the chosen test's steps, its failed
//! checks' sources and diffs, its tool rows, and the chosen step's exchange, scrolled and copied.

use std::collections::HashMap;

use crossterm::event::KeyCode;

use super::{RunScreen, RunView};
use crate::exchange_model::KeptExchange;
use crate::run_model::StepLine;
use crate::run_view;
use crate::screen::{Ask, clamp_step, scrolled};

impl RunScreen {
    /// The Test pane was drawn `width` columns wide within its borders, where its lines wrap,
    /// so `pgdn` can reach its last row.
    pub fn detail_drawn(&self, width: u16) {
        self.detail_width.set(width);
    }

    /// The width the Test pane was last drawn at, within its borders.
    pub const fn detail_width(&self) -> u16 {
        self.detail_width.get()
    }

    /// Whether `d` folded the failed checks' diffs.
    pub const fn diffs_folded(&self) -> bool {
        self.diffs_folded
    }

    /// The files read for this run's excerpts; `None` while one is read or when it could not be.
    pub const fn sources(&self) -> &HashMap<String, Option<String>> {
        &self.sources
    }

    /// Asks once a run for the files the chosen test's failed checks are written in, when its
    /// view is shown.
    pub(super) fn wanted(&mut self) -> Option<Ask> {
        if self.view() != RunView::Test {
            return None;
        }
        let checks = self.selected().map(|test| test.checks.as_slice()).unwrap_or_default();
        let mut paths: Vec<String> = checks
            .iter()
            .filter(|check| !check.passed)
            .filter_map(|check| check.at.as_ref())
            .map(|at| at.path.clone())
            .collect();
        paths.sort();
        paths.dedup();
        paths.retain(|path| !self.sources.contains_key(path));
        self.sources.extend(paths.iter().map(|path| (path.clone(), None)));
        (!paths.is_empty()).then_some(Ask::Source(paths))
    }

    /// The position of the chosen step in the Test view.
    pub const fn step_cursor(&self) -> usize {
        self.step
    }

    /// The chosen test's chosen step, when it has steps.
    pub fn chosen_step(&self) -> Option<&StepLine> {
        self.selected()?.steps.get(self.step)
    }

    /// The chosen step's last exchange, while it is kept.
    pub fn chosen_exchange(&self) -> Option<&KeptExchange> {
        self.model.exchange(self.selected()?.key, self.chosen_step()?.exchange?)
    }

    /// The chosen test's key and step, which name the exchange shown.
    fn chosen_place(&self) -> Option<(usize, usize)> {
        Some((self.selected()?.key, self.step))
    }

    /// Whether `c` copied the exchange shown.
    pub fn copied(&self) -> bool {
        self.copied.is_some() && self.copied == self.chosen_place()
    }

    /// Copies the exchange shown as curl.
    pub(crate) fn copy(&mut self) -> Option<Ask> {
        let curl = self.chosen_exchange()?.curl.clone();
        self.copied = self.chosen_place();
        Some(Ask::Copy(curl))
    }

    /// Moves the Test view's step cursor.
    pub(crate) fn step_move(&mut self, down: Option<bool>) -> Option<Ask> {
        let steps = self.selected().map_or(0, |test| test.steps.len());
        self.step = clamp_step(self.step, steps, down?);
        None
    }

    /// Scrolls the Test view a page on or back, as far as its last line.
    pub(crate) fn page(&mut self, code: KeyCode) -> Option<Ask> {
        let lines = run_view::detail_lines(self);
        self.scroll = scrolled(self.scroll, code, lines)?;
        None
    }

    /// Whether Enter opened each tool row of a conversation whole (D1384).
    pub const fn tools_open(&self) -> bool {
        self.tools_open
    }

    pub(crate) const fn toggle_diffs(&mut self) -> Option<Ask> {
        self.diffs_folded = !self.diffs_folded;
        None
    }

    pub(crate) const fn toggle_tools(&mut self) -> Option<Ask> {
        self.tools_open = !self.tools_open;
        None
    }

    /// The first cell column the chosen test's summary grid shows (D1589).
    pub const fn grid_column(&self) -> usize {
        self.column
    }

    /// Scrolls the chosen test's summary grid a cell column right or left, within its columns.
    pub(crate) fn shift_cells(&mut self, right: bool) -> Option<Ask> {
        let summary = self.selected().and_then(|test| self.model().summary(&test.test))?;
        let last = summary.grid.columns.len().saturating_sub(1);
        self.column = if right { (self.column + 1).min(last) } else { self.column.saturating_sub(1) };
        None
    }
}
