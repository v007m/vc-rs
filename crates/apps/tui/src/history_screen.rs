//! The History tab: the stored runs, newest first, with the pass rate and duration trends,
//! the tests that keep failing or flaking, and the chosen run compared with the marked one or
//! the one before. It reads the history when first shown, and again on `r`, on a filter key or
//! when shown after a run.

use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::Rect;
use vc_engine::{RunComparison, RunFeed, RunFilter, RunRow, TestTrend};

use crate::history_filter::{self, Seen};
use crate::history_model::{self, Comparison};
use crate::history_view;
use crate::keymap::{self, Binding, Gesture, KeyGroup, MOVE};
use crate::screen::{Ask, Screen, Update, clamp_step, clicked, cursor_move, refound};
use crate::theme::first_line;

/// The History tab's keys.
pub const KEYMAP: [Binding<HistoryScreen>; 8] = [
    Binding { key: "↑↓", label: "move", codes: MOVE, act: |screen, key| screen.step(cursor_move(key.code)) },
    Binding { key: "enter", label: "compare", codes: &[KeyCode::Enter], act: |screen, _| screen.compare() },
    Binding { key: "o", label: "open", codes: &[KeyCode::Char('o')], act: |screen, _| screen.open() },
    Binding { key: "m", label: "mark", codes: &[KeyCode::Char('m')], act: |screen, _| screen.mark() },
    Binding { key: "t", label: "kind", codes: &[KeyCode::Char('t')], act: |screen, _| screen.cycle_kind() },
    Binding { key: "p", label: "profile", codes: &[KeyCode::Char('p')], act: |screen, _| screen.cycle_profile() },
    Binding { key: "b", label: "branch", codes: &[KeyCode::Char('b')], act: |screen, _| screen.cycle_branch() },
    Binding { key: "r", label: "reload", codes: &[KeyCode::Char('r')], act: |screen, _| screen.reload() },
];

/// Where reading the history has got to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ReadState {
    /// Not asked for yet.
    #[default]
    Unread,
    /// Asked for.
    Reading,
    /// Read.
    Read,
    /// The history could not be read: the first line of why.
    Failed(String),
}

/// The History tab.
#[derive(Debug, Default)]
pub struct HistoryScreen {
    reading: ReadState,
    finished: u64,
    asked: u64,
    seen: u64,
    runs: Vec<RunRow>,
    trends: Vec<TestTrend>,
    cursor: usize,
    picked: Option<u64>,
    marked: Option<u64>,
    filter: RunFilter,
    values: Seen,
    comparing: Option<(u64, u64)>,
    compared: Option<Comparison>,
    compare_error: Option<String>,
}

impl HistoryScreen {
    /// Where reading the history has got to.
    pub const fn reading(&self) -> &ReadState {
        &self.reading
    }

    /// Whether a run has finished since the history shown was asked for. Runs are counted as
    /// they finish: `asked` is the count when the last read was asked for, and `seen` the
    /// count the history shown was asked for at.
    pub const fn stale(&self) -> bool {
        self.finished > self.seen
    }

    /// The stored runs, newest first.
    pub fn runs(&self) -> &[RunRow] {
        &self.runs
    }

    /// Each test's results over the newest runs.
    pub fn trends(&self) -> &[TestTrend] {
        &self.trends
    }

    /// The chosen run's position.
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// The run `m` marked, to compare the chosen one with.
    pub const fn marked(&self) -> Option<u64> {
        self.marked
    }

    /// The runs a read counts.
    pub const fn filter(&self) -> &RunFilter {
        &self.filter
    }

    /// The two runs being read for a comparison.
    pub const fn comparing(&self) -> Option<(u64, u64)> {
        self.comparing
    }

    /// The last comparison read.
    pub const fn compared(&self) -> Option<&Comparison> {
        self.compared.as_ref()
    }

    /// Why the last comparison could not be read: the first line.
    pub fn compare_error(&self) -> Option<&str> {
        self.compare_error.as_deref()
    }

    /// Asks for the history again, unless it is being read.
    fn reload(&mut self) -> Option<Ask> {
        if self.reading == ReadState::Reading {
            return None;
        }
        self.reading = ReadState::Reading;
        self.asked = self.finished;
        Some(Ask::History(self.filter.clone()))
    }

    /// Reads the runs `filter` counts, from the newest.
    fn refilter(&mut self, filter: RunFilter) -> Option<Ask> {
        (self.filter, self.cursor, self.reading) = (filter, 0, ReadState::Read);
        self.reload()
    }

    fn cycle_kind(&mut self) -> Option<Ask> {
        let kind = history_filter::next(&self.values.kinds, self.filter.kind.as_ref());
        self.refilter(RunFilter { kind, ..self.filter.clone() })
    }

    fn cycle_profile(&mut self) -> Option<Ask> {
        let profile = history_filter::next(&self.values.profiles, self.filter.profile.as_ref());
        self.refilter(RunFilter { profile, ..self.filter.clone() })
    }

    fn cycle_branch(&mut self) -> Option<Ask> {
        let branch = history_filter::next(&self.values.branches, self.filter.branch.as_ref());
        self.refilter(RunFilter { branch, ..self.filter.clone() })
    }

    /// Asks for the chosen run, to show on the Run tab, unless it is a load run.
    fn open(&mut self) -> Option<Ask> {
        let run = self.runs.get(self.cursor).filter(|run| history_model::ran_tests(run))?;
        self.compare_error = None;
        Some(Ask::Stored(run.id.get()))
    }

    /// Marks the chosen run to compare others with, or unmarks it.
    fn mark(&mut self) -> Option<Ask> {
        let chosen = self.runs.get(self.cursor)?.id.get();
        self.marked = (self.marked != Some(chosen)).then_some(chosen);
        None
    }

    /// The runs `enter` compares, earlier first: the chosen one and the marked one, or the run
    /// of its kind before it.
    pub fn pair(&self) -> Option<(u64, u64)> {
        let chosen = self.runs.get(self.cursor)?.id.get();
        if let Some(marked) = self.marked.filter(|marked| *marked != chosen) {
            return Some((marked.min(chosen), marked.max(chosen)));
        }
        Some((history_model::earlier(&self.runs, self.cursor)?.id.get(), chosen))
    }

    /// Asks for the engine's comparison of the runs [`Self::pair`] names.
    fn compare(&mut self) -> Option<Ask> {
        let (before, after) = self.pair()?;
        self.comparing = Some((before, after));
        self.compare_error = None;
        Some(Ask::Compare { before, after })
    }

    fn step(&mut self, down: Option<bool>) -> Option<Ask> {
        self.cursor = clamp_step(self.cursor, self.runs.len(), down?);
        self.picked = self.runs.get(self.cursor).map(|run| run.id.get());
        None
    }

    /// A click on a run chooses it; on the one chosen before, it compares it, as `enter` does
    /// (D1626, D1628).
    fn click(&mut self, gesture: &Gesture) -> Option<Ask> {
        let Gesture::Click { at, area } = *gesture else { return None };
        let position = history_view::run_at(self, area, at)?;
        let run = self.runs.get(position).map(|run| run.id.get());
        clicked(&mut self.picked, &mut self.cursor, (position, run)).then(|| self.compare()).flatten()
    }

    /// Takes the runs read, the cursor kept on the run it was on.
    fn read(&mut self, runs: &[RunRow], trends: &[TestTrend]) {
        let chosen = self.runs.get(self.cursor).map(|run| run.id.get());
        self.runs = runs.to_vec();
        self.values.add(runs);
        self.trends = trends.to_vec();
        self.reading = ReadState::Read;
        self.seen = self.asked;
        self.cursor = refound(&self.runs, |run| Some(run.id.get()) == chosen, self.cursor);
    }

    /// Takes the comparison, if it is the one asked for.
    fn compared_runs(&mut self, compared: &RunComparison) {
        if self.comparing == Some((compared.before, compared.after)) {
            self.compared = Some(Comparison::of(compared.clone()));
            self.comparing = None;
        }
    }

    /// Keeps why the comparison asked for could not be read, on its pane, if it is the one
    /// asked for: the runs listed stay as they are.
    fn compare_failed(&mut self, pair: (u64, u64), reason: &str) {
        if self.comparing == Some(pair) {
            self.comparing = None;
            self.compare_error = Some(first_line(reason));
        }
    }
}

impl Screen for HistoryScreen {
    fn title(&self) -> &'static str {
        "History"
    }

    fn bindings(&self) -> Vec<KeyGroup> {
        vec![("History tab", keymap::helps(&KEYMAP))]
    }

    fn shown(&mut self) -> Option<Ask> {
        if self.reading == ReadState::Unread || self.stale() { self.reload() } else { None }
    }

    fn input(&mut self, gesture: &Gesture) -> Option<Ask> {
        let Gesture::Key(key) = *gesture else { return self.click(gesture) };
        keymap::dispatch(&KEYMAP, self, key)
    }

    fn take(&mut self, update: &Update) {
        match update {
            Update::Run(RunFeed::Done(_)) | Update::RunFailed(_) | Update::Loaded(_) => {
                self.finished = self.finished.saturating_add(1);
            }
            Update::History { runs, trends } => self.read(runs, trends),
            Update::Compared(compared) => self.compared_runs(compared),
            Update::HistoryFailed(reason) => self.reading = ReadState::Failed(first_line(reason)),
            Update::CompareFailed { before, after, reason } => self.compare_failed((*before, *after), reason),
            Update::StoredFailed(reason) => self.compare_error = Some(first_line(reason)),
            _ => {}
        }
    }

    fn draw(&self, frame: &mut Frame<'_>, area: Rect) {
        history_view::draw(self, frame, area);
    }
}
