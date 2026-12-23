//! The Run tab: starts a watched run and shows it live, the tests by file on the left, the
//! chosen test's checks and the latest requests on the right.

use std::cell::Cell;
use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use vc_engine::{PlanRequest, RunFeed, RunRequest, SelectRequest, TestStatus};

use crate::exchange_model::KeptExchange;
use crate::filter::Filter;
use crate::input::{Input, Typed};
use crate::keymap::{self, Binding, Gesture, KeyHelp};
use crate::nav::Stack;
use crate::run_keys::{EXCHANGE, KEYMAP, TEST, TREE};
use crate::run_model::{Finished, RunModel, StepLine};
use crate::run_selection::Selection;
use crate::run_view;
use crate::screen::{Ask, Flight, Screen, Update, clamp_step, scrolled};

/// What the Run tab shows (D1561): the tree of tests, the chosen test over it, and the chosen
/// step's exchange over that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunView {
    /// The tests by file.
    Tree,
    /// The chosen test: its steps, checks, conversations and summary.
    Test,
    /// The chosen step's last exchange (D1567).
    Exchange,
}
/// The footer's `x` once it asked the run to stop, put first so a narrow footer keeps it.
const STOPPING: KeyHelp = ("x", "again: skip cleanups");

/// The Run tab.
#[derive(Debug)]
pub struct RunScreen {
    profiles: Vec<String>,
    model: RunModel,
    selection: Selection,
    typed: Option<Input>,
    tools_open: bool,
    views: Stack<RunView>,
    step: usize,
    copied: Option<(usize, usize)>,
    scroll: u16,
    detail_width: Cell<u16>,
    diffs_folded: bool,
    sources: HashMap<String, Option<String>>,
}

impl RunScreen {
    /// The tab before any run, running under `profiles`.
    pub fn new(profiles: Vec<String>) -> Self {
        let views = Stack::new(RunView::Tree);
        Self {
            profiles,
            model: RunModel::default(),
            selection: Selection::default(),
            typed: None,
            tools_open: false,
            views,
            step: 0,
            copied: None,
            scroll: 0,
            detail_width: Cell::new(0),
            diffs_folded: false,
            sources: HashMap::new(),
        }
    }

    /// The view shown.
    pub fn view(&self) -> RunView {
        *self.views.top()
    }

    /// How far the Test view is scrolled, in lines.
    pub const fn scroll(&self) -> u16 {
        self.scroll
    }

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
    fn wanted(&mut self) -> Option<Ask> {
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

    /// The keys of the view shown.
    fn view_keys(&self) -> &'static [Binding<Self>] {
        match self.view() {
            RunView::Tree => &TREE,
            RunView::Test => &TEST,
            RunView::Exchange => &EXCHANGE,
        }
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

    /// Shows `view` over the one shown, from its top.
    fn push(&mut self, view: RunView) {
        self.views.push(view);
        self.scroll = 0;
        if view == RunView::Test {
            self.step = 0;
        }
    }

    /// Opens the chosen test's view from the tree, or its chosen step's exchange from the
    /// test's view, when there is one.
    pub(crate) fn open(&mut self) -> Option<Ask> {
        match self.view() {
            RunView::Tree if self.selected().is_some() => self.push(RunView::Test),
            RunView::Test if self.chosen_step().is_some_and(|step| step.exchange.is_some()) => {
                self.push(RunView::Exchange);
            }
            _ => {}
        }
        self.wanted()
    }

    /// Goes back to the view under the one shown, from its top.
    pub(crate) fn back(&mut self) -> Option<Ask> {
        self.views.pop();
        self.scroll = 0;
        None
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

    /// The run as folded so far.
    pub const fn model(&self) -> &RunModel {
        &self.model
    }

    /// Which tests are listed and which is chosen.
    pub const fn selection(&self) -> &Selection {
        &self.selection
    }

    /// Whether Enter opened each tool row of a conversation whole (D1384).
    pub const fn tools_open(&self) -> bool {
        self.tools_open
    }

    /// The filter line as typed, while `/` has it.
    pub fn filter_typed(&self) -> Option<&str> {
        self.typed.as_ref().map(Input::text)
    }

    /// Opens the filter line on the filter in force.
    pub(crate) fn start_filter(&mut self) -> Option<Ask> {
        self.typed = Some(Input::new(self.selection.filter().text()));
        None
    }

    /// Lists every test again.
    pub(crate) fn clear_filter(&mut self) -> Option<Ask> {
        self.selection.set_filter(Filter::default());
        None
    }

    /// Applies a key to the filter line, which filters as it is typed: `enter` keeps it, `esc`
    /// clears it.
    fn type_filter(&mut self, key: KeyEvent) -> Option<Ask> {
        let typed = self.typed.as_mut()?;
        match typed.press(key) {
            Typed::Editing => self.selection.set_filter(Filter::parse(typed.text())),
            Typed::Done => self.typed = None,
            Typed::Dropped => (self.typed, _) = (None, self.clear_filter()),
        }
        None
    }

    /// Marks the chosen test for `r`, or unmarks it.
    pub(crate) fn toggle_mark(&mut self) -> Option<Ask> {
        let test = self.selected()?.test.clone();
        self.selection.toggle_mark(&test);
        None
    }

    /// The tests listed, file by file.
    pub fn listed(&self) -> Vec<&Finished> {
        self.selection.listed(&self.model)
    }

    /// The chosen test, when any is listed.
    pub fn selected(&self) -> Option<&Finished> {
        self.listed().get(self.selection.cursor()).copied()
    }

    /// Starts a run of `select`, or of the last run's failures, unless one is in progress.
    fn start(&mut self, select: SelectRequest, failed: bool) -> Option<Ask> {
        if self.model.busy() {
            return None;
        }
        let plan = PlanRequest { select, profiles: self.profiles.clone(), ..PlanRequest::default() };
        self.model.ask();
        Some(Ask::Run(Box::new(RunRequest { plan, failed, ..RunRequest::default() })))
    }

    pub(crate) fn start_all(&mut self) -> Option<Ask> {
        self.start(SelectRequest::default(), false)
    }

    pub(crate) fn rerun_failed(&mut self) -> Option<Ask> {
        self.start(SelectRequest::default(), true)
    }

    /// Reruns the marked tests, or the chosen one when none is marked.
    pub(crate) fn rerun_selected(&mut self) -> Option<Ask> {
        let marked: Vec<String> = self.selection.marks().iter().cloned().collect();
        let ids = if marked.is_empty() { vec![self.selected()?.test.clone()] } else { marked };
        self.start(SelectRequest { ids, ..SelectRequest::default() }, false)
    }

    pub(crate) fn step(&mut self, down: Option<bool>) -> Option<Ask> {
        self.selection.step(self.listed().len(), down?);
        self.scroll = 0;
        self.wanted()
    }

    pub(crate) const fn toggle_diffs(&mut self) -> Option<Ask> {
        self.diffs_folded = !self.diffs_folded;
        None
    }

    pub(crate) const fn cycle_sort(&mut self) -> Option<Ask> {
        self.selection.cycle_sort();
        None
    }

    pub(crate) const fn toggle_failures(&mut self) -> Option<Ask> {
        self.selection.toggle_failures();
        None
    }

    pub(crate) const fn toggle_tools(&mut self) -> Option<Ask> {
        self.tools_open = !self.tools_open;
        None
    }

    /// Stops the run in progress: the first `x` lets its cleanups run, the next skips them, as
    /// the footer then says.
    pub(crate) const fn stop(&mut self) -> Option<Ask> {
        if !self.model.busy() {
            return None;
        }
        self.model.stopping = true;
        Some(Ask::Stop(Flight::Run))
    }
}

impl Screen for RunScreen {
    fn title(&self) -> &'static str {
        "Run"
    }

    fn bindings(&self) -> Vec<KeyHelp> {
        if self.typed.is_some() {
            return vec![("⏎", "keep the filter"), ("esc", "clear it")];
        }
        let helps = [keymap::helps(self.view_keys()), keymap::helps(&KEYMAP)].concat();
        if !(self.model.stopping && self.model.busy()) {
            return helps;
        }
        std::iter::once(STOPPING).chain(helps.into_iter().filter(|(key, _)| *key != STOPPING.0)).collect()
    }

    fn typing(&self) -> bool {
        self.typed.is_some()
    }

    fn input(&mut self, gesture: &Gesture) -> Option<Ask> {
        let Gesture::Key(key) = *gesture;
        if self.typed.is_some() {
            return self.type_filter(key);
        }
        let binding = keymap::find(self.view_keys(), key.code).or_else(|| keymap::find(&KEYMAP, key.code))?;
        (binding.act)(self, key)
    }

    fn take(&mut self, update: &Update) {
        match update {
            Update::Run(item) => {
                if matches!(item, RunFeed::Started(_)) {
                    self.fresh();
                }
                self.model.feed(item);
            }
            Update::Stored(run) if !self.model.busy() => {
                self.fresh();
                self.model = RunModel::stored(run);
            }
            Update::RunFailed(reason) => self.model.failed(reason),
            Update::Sources(read) => {
                self.sources.extend(read.iter().map(|(path, text)| (path.clone(), text.as_ref().ok().cloned())));
            }
            _ => {}
        }
    }

    fn draw(&self, frame: &mut Frame<'_>, area: Rect) {
        run_view::draw(self, frame, area);
    }
}

impl RunScreen {
    /// Forgets the views, cursor and sources of the run shown, for another.
    fn fresh(&mut self) {
        self.selection.first();
        self.scroll = 0;
        self.views.clear();
        self.sources.clear();
    }
}

/// Whether a test failed or was blocked: what `f` lists and `R` reruns.
pub const fn failing(status: TestStatus) -> bool {
    matches!(status, TestStatus::Failed | TestStatus::Blocked)
}
