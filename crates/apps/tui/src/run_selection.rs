//! Which of a run's finished tests the Run tab lists, in what order, and which one is chosen:
//! every test or with `f` only the failed and blocked ones, each file's in the order `s` chose
//! (D1584), and with `/` only those the filter line matches (D1585); and the tests marked with
//! `space`, which `r` reruns.

use std::collections::BTreeSet;

use crate::filter::{Filter, State, Subject};
use crate::run_model::{FileGroup, Finished, RunModel};
use crate::run_screen::failing;
use crate::run_tree::{Sort, Waiting};
use crate::screen::{clamp_step, refound};

/// The tests listed and the chosen one.
#[derive(Debug, Default)]
pub struct Selection {
    cursor: usize,
    /// The key of the test under the cursor, which keeps a chosen test chosen as others finish
    /// around it (D1629).
    held: Option<usize>,
    /// Whether a key chose a test since the run started; until then a finished run shows its
    /// Overview (D1571).
    chosen: bool,
    failures_only: bool,
    sort: Sort,
    filter: Filter,
    marks: BTreeSet<String>,
}

impl Selection {
    /// The position of the chosen test among those listed.
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Whether only failed and blocked tests are listed.
    pub const fn failures_only(&self) -> bool {
        self.failures_only
    }

    /// How each file's finished tests are ordered.
    pub const fn sort(&self) -> Sort {
        self.sort
    }

    /// The filter line in force.
    pub const fn filter(&self) -> &Filter {
        &self.filter
    }

    /// Whether `test` is listed: with `f` only a failed or blocked one, and only one the filter
    /// line matches.
    pub fn shows(&self, test: &Finished) -> bool {
        let subject = Subject { id: &test.test, tags: &test.tags, state: State::Done(test.status) };
        (!self.failures_only || failing(test.status)) && self.filter.matches(&subject)
    }

    /// Whether `waiting` is listed: not with `f`, and only when the filter line matches it.
    pub fn shows_waiting(&self, waiting: &Waiting) -> bool {
        let state = if waiting.running { State::Running } else { State::Waiting };
        !self.failures_only && self.filter.matches(&Subject { id: &waiting.test, tags: &waiting.tags, state })
    }

    /// Lists only the tests `filter` matches, from the first.
    pub fn set_filter(&mut self, filter: Filter) {
        (self.filter, self.cursor) = (filter, 0);
    }

    /// The tests marked, by full ID.
    pub const fn marks(&self) -> &BTreeSet<String> {
        &self.marks
    }

    /// Marks `test`, or unmarks it.
    pub fn toggle_mark(&mut self, test: &str) {
        if !self.marks.remove(test) {
            self.marks.insert(test.to_owned());
        }
    }

    /// The finished tests of `group` listed, in the order `s` chose.
    pub fn ordered<'a>(&self, group: &'a FileGroup) -> Vec<&'a Finished> {
        let mut tests: Vec<&Finished> = group.tests.iter().filter(|test| self.shows(test)).collect();
        self.sort.apply(&mut tests);
        tests
    }

    /// The tests of `model` listed, file by file.
    pub fn listed<'a>(&self, model: &'a RunModel) -> Vec<&'a Finished> {
        model.files.iter().flat_map(|group| self.ordered(group)).collect()
    }

    /// Moves the cursor a step among `count` tests listed.
    pub fn step(&mut self, count: usize, down: bool) {
        self.cursor = clamp_step(self.cursor, count, down);
        self.chosen = true;
    }

    /// Whether a key chose a test since the run started.
    pub const fn chosen(&self) -> bool {
        self.chosen
    }

    /// The test at `position` among those listed is chosen, as a click chooses it.
    pub const fn point(&mut self, position: usize) {
        (self.cursor, self.chosen) = (position, true);
    }

    /// The test under the cursor is chosen, as `enter` opens it.
    pub const fn choose(&mut self) {
        self.chosen = true;
    }

    /// Holds the test under the cursor, by its key, once the cursor has moved.
    pub const fn hold(&mut self, key: Option<usize>) {
        self.held = key;
    }

    /// Puts the cursor back on the test held, wherever the tests `listed` now put it, once a
    /// test is chosen; until then it stays on its row (D1629).
    pub fn refind(&mut self, listed: &[&Finished]) {
        if self.chosen {
            self.cursor = refound(listed, |test| Some(test.key) == self.held, self.cursor);
        }
        self.held = listed.get(self.cursor).map(|test| test.key);
    }

    /// Goes back to the first test listed, none chosen yet.
    pub const fn first(&mut self) {
        (self.cursor, self.held, self.chosen) = (0, None, false);
    }

    /// Lists only the failed and blocked tests, or every test again.
    pub const fn toggle_failures(&mut self) {
        self.failures_only = !self.failures_only;
        self.cursor = 0;
    }

    /// Orders each file's tests the next way `s` gives.
    pub const fn cycle_sort(&mut self) {
        self.sort = self.sort.next();
        self.cursor = 0;
    }
}
