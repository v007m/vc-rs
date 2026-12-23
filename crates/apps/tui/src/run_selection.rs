//! Which of a run's finished tests the Run tab lists, in what order, and which one is chosen:
//! every test or with `f` only the failed and blocked ones, each file's in the order `s` chose
//! (D1584).

use crate::run_model::{FileGroup, Finished, RunModel};
use crate::run_screen::failing;
use crate::run_tree::Sort;
use crate::screen::clamp_step;

/// The tests listed and the chosen one.
#[derive(Debug, Default)]
pub struct Selection {
    cursor: usize,
    failures_only: bool,
    sort: Sort,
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

    /// Whether `test` is listed: every test, or with `f` only the failed and blocked ones.
    pub const fn shows(&self, test: &Finished) -> bool {
        !self.failures_only || failing(test.status)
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
    }

    /// Chooses the first test listed.
    pub const fn first(&mut self) {
        self.cursor = 0;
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
