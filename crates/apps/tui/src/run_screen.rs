//! The Run tab: starts a watched run and shows it live, the tests by file on the left, the
//! chosen test's checks and the latest requests on the right.

use std::cell::Cell;
use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use vc_engine::{PlanRequest, RunFeed, RunRequest, SelectRequest, TestStatus};

use crate::filter::Filter;
use crate::input::{Input, Typed};
use crate::keymap::{self, Binding, Gesture, KeyGroup, KeyHelp};
use crate::nav::Stack;
use crate::run_keys::{EXCHANGE, KEYMAP, TEST, TRANSCRIPT, TREE};
use crate::run_model::{Finished, RunModel};
use crate::run_selection::Selection;
use crate::run_view;
use crate::screen::{Ask, Flight, Screen, Update};
use crate::transcript_model::TranscriptCursor;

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
    /// A conversation of the chosen test (D1570).
    Transcript,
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
    transcript: TranscriptCursor,
    views: Stack<RunView>,
    step: usize,
    column: usize,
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
            transcript: TranscriptCursor::default(),
            views,
            step: 0,
            column: 0,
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

    /// The title and keys of the view shown.
    fn view_keys(&self) -> (&'static str, &'static [Binding<Self>]) {
        match self.view() {
            RunView::Tree => ("Tree view", &TREE),
            RunView::Test => ("Test view", &TEST),
            RunView::Exchange => ("Exchange view", &EXCHANGE),
            RunView::Transcript => ("Transcript view", &TRANSCRIPT),
        }
    }

    /// Shows `view` over the one shown, from its top.
    fn push(&mut self, view: RunView) {
        self.views.push(view);
        self.scroll = 0;
        if view == RunView::Test {
            (self.step, self.column) = (0, 0);
        }
    }

    /// Opens the chosen test's view from the tree, or its chosen step's exchange from the
    /// test's view, when there is one.
    pub(crate) fn open(&mut self) -> Option<Ask> {
        match self.view() {
            RunView::Tree if self.selected().is_some() => {
                self.selection.choose();
                self.push(RunView::Test);
            }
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

    /// The run as folded so far.
    pub const fn model(&self) -> &RunModel {
        &self.model
    }

    /// Which tests are listed and which is chosen.
    pub const fn selection(&self) -> &Selection {
        &self.selection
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
        (self.scroll, self.column) = (0, 0);
        self.wanted()
    }

    /// A click in the Tree view: on a test row it chooses the test; on the chosen one, it opens
    /// it, as `enter` does (D1626).
    fn click(&mut self, gesture: &Gesture) -> Option<Ask> {
        let Gesture::Click { at, area } = *gesture else { return None };
        let position = run_view::test_at(self, area, at).filter(|_| self.view() == RunView::Tree)?;
        if self.selection.chosen() && position == self.selection.cursor() {
            return self.input(&Gesture::Key(KeyEvent::from(KeyCode::Enter)));
        }
        self.selection.point(position);
        (self.scroll, self.column) = (0, 0);
        self.wanted()
    }

    pub(crate) const fn cycle_sort(&mut self) -> Option<Ask> {
        self.selection.cycle_sort();
        None
    }

    pub(crate) const fn toggle_failures(&mut self) -> Option<Ask> {
        self.selection.toggle_failures();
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

    fn bindings(&self) -> Vec<KeyGroup> {
        if self.typed.is_some() {
            return vec![("Filter", vec![("⏎", "keep the filter"), ("esc", "clear it")])];
        }
        let (title, keys) = self.view_keys();
        let (view, tab) = (keymap::helps(keys), keymap::helps(&KEYMAP));
        if !(self.model.stopping && self.model.busy()) {
            return vec![(title, view), ("Run tab", tab)];
        }
        let other = |helps: Vec<KeyHelp>| helps.into_iter().filter(|(key, _)| *key != STOPPING.0);
        vec![(title, std::iter::once(STOPPING).chain(other(view)).collect()), ("Run tab", other(tab).collect())]
    }

    fn typing(&self) -> bool {
        self.typed.is_some()
    }

    /// Hands `gesture` on, then holds the test it left the cursor on (D1629).
    fn input(&mut self, gesture: &Gesture) -> Option<Ask> {
        let ask = self.gesture(gesture);
        self.selection.hold(self.selected().map(|test| test.key));
        ask
    }

    fn take(&mut self, update: &Update) {
        match update {
            Update::Run(item) => {
                if matches!(item, RunFeed::Started(_)) {
                    self.fresh();
                }
                self.model.feed(item);
                self.selection.refind(&self.selection.listed(&self.model));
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
    /// A key to the filter line, else to the view's keymap, then the tab's; a click to the tree.
    fn gesture(&mut self, gesture: &Gesture) -> Option<Ask> {
        let Gesture::Key(key) = *gesture else { return self.click(gesture) };
        if self.typed.is_some() {
            return self.type_filter(key);
        }
        let binding = keymap::find(self.view_keys().1, key.code).or_else(|| keymap::find(&KEYMAP, key.code))?;
        (binding.act)(self, key)
    }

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

#[path = "run_screen_detail.rs"]
mod detail;
#[path = "run_screen_transcript.rs"]
mod transcript;
