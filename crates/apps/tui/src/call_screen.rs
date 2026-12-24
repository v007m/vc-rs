//! The Call tab (D1573, D1624): the project's apis, filtered with `/`; vars typed after `v` as
//! `name=value`, spaces between; `enter` calls the chosen api through `Engine::call`, which
//! stores it as an adhoc run (D478), and the result shows its checks and exchange, `c` copying
//! it as curl.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use vc_engine::{CallReport, CallRequest, Listed};

use crate::call_view;
use crate::check_line::{CheckLine, check_line};
use crate::exchange_model::KeptExchange;
use crate::filter::{Filter, State, Subject};
use crate::input::{Input, Typed};
use crate::keymap::{self, Binding, Gesture, KeyGroup, MOVE, PAGE};
use crate::screen::{Ask, Screen, Update, clamp_step, clicked, cursor_move, scrolled};
use crate::theme::{clean, first_line};

/// What a call got, as the tab shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called {
    /// The api called.
    pub api: String,
    /// The call's exit code: 0 when its checks held.
    pub exit: u8,
    /// Its checks, in the order they ran.
    pub checks: Vec<CheckLine>,
    /// Its exchange, when it got one.
    pub exchange: Option<KeptExchange>,
    /// What did not change the result.
    pub notices: Vec<String>,
}

/// Where the tab's call is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CallPhase {
    /// Nothing called yet.
    #[default]
    Idle,
    /// The api named is being called.
    Calling(String),
    /// The last call's result.
    Done(Box<Called>),
    /// Why the last call was refused, and what to do about it.
    Failed {
        /// The error's first line.
        reason: String,
        /// Its help.
        help: Option<String>,
    },
}

/// Which line `typed` edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The `/` filter over the apis.
    Filter,
    /// The vars, `name=value` with spaces between.
    Vars,
}

/// The Call tab's keys.
const KEYMAP: [Binding<CallScreen>; 8] = [
    Binding { key: "↑↓", label: "move", codes: MOVE, act: |screen, key| screen.step(cursor_move(key.code)) },
    Binding { key: "⏎", label: "call", codes: &[KeyCode::Enter], act: |screen, _| screen.send() },
    Binding { key: "v", label: "vars", codes: &[KeyCode::Char('v')], act: |screen, _| screen.type_into(Field::Vars) },
    Binding {
        key: "/",
        label: "filter",
        codes: &[KeyCode::Char('/')],
        act: |screen, _| screen.type_into(Field::Filter),
    },
    Binding { key: "c", label: "copy as curl", codes: &[KeyCode::Char('c')], act: |screen, _| screen.copy() },
    Binding { key: "pgup/pgdn", label: "scroll", codes: PAGE, act: |screen, key| screen.page(key.code) },
    Binding { key: "esc", label: "clear filter", codes: &[KeyCode::Esc], act: |screen, _| screen.clear_filter() },
    Binding { key: "r", label: "reload", codes: &[KeyCode::Char('r')], act: |_, _| Some(Ask::Apis) },
];

/// The Call tab.
#[derive(Debug, Default)]
pub struct CallScreen {
    profiles: Vec<String>,
    apis: Vec<Listed>,
    read: Option<Result<(), String>>,
    cursor: usize,
    picked: Option<String>,
    filter: Filter,
    vars: String,
    typed: Option<(Field, Input)>,
    phase: CallPhase,
    scroll: u16,
    copied: bool,
}

impl CallScreen {
    /// The tab before its apis are read, calling under `profiles`.
    pub fn new(profiles: Vec<String>) -> Self {
        Self { profiles, ..Self::default() }
    }

    /// The apis the filter lists.
    pub fn listed(&self) -> Vec<&Listed> {
        let shown =
            |api: &&Listed| self.filter.matches(&Subject { id: &api.id, tags: &api.tags, state: State::Waiting });
        self.apis.iter().filter(shown).collect()
    }

    /// The chosen api, when any is listed.
    pub fn chosen(&self) -> Option<&Listed> {
        self.listed().get(self.cursor).copied()
    }

    /// The position of the chosen api among those listed.
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Whether the apis were read: `None` until they are, the reason when they could not be.
    pub const fn read(&self) -> Option<&Result<(), String>> {
        self.read.as_ref()
    }

    /// The filter in force.
    pub const fn filter(&self) -> &Filter {
        &self.filter
    }

    /// The vars the next call sends, as typed.
    pub fn vars(&self) -> &str {
        &self.vars
    }

    /// The line being typed and what it edits.
    pub fn typed(&self) -> Option<(Field, &str)> {
        self.typed.as_ref().map(|(field, input)| (*field, input.text()))
    }

    /// Where the call is.
    pub const fn phase(&self) -> &CallPhase {
        &self.phase
    }

    /// How far the result is scrolled, in lines.
    pub const fn scroll(&self) -> u16 {
        self.scroll
    }

    /// Whether `c` copied the result's exchange.
    pub const fn copied(&self) -> bool {
        self.copied
    }

    fn step(&mut self, down: Option<bool>) -> Option<Ask> {
        self.cursor = clamp_step(self.cursor, self.listed().len(), down?);
        self.picked = self.chosen().map(|api| api.id.clone());
        None
    }

    /// Calls the chosen api with the vars typed, unless a call is under way.
    fn send(&mut self) -> Option<Ask> {
        if matches!(self.phase, CallPhase::Calling(_)) {
            return None;
        }
        let api = self.chosen()?.id.clone();
        let vars = self.vars.split_whitespace().map(str::to_owned).collect();
        let request = CallRequest { api: api.clone(), vars, profiles: self.profiles.clone(), ..CallRequest::default() };
        (self.phase, self.scroll, self.copied) = (CallPhase::Calling(api), 0, false);
        Some(Ask::Call(Box::new(request)))
    }

    /// Opens `field`'s line on what it holds.
    fn type_into(&mut self, field: Field) -> Option<Ask> {
        let text = match field {
            Field::Filter => self.filter.text().to_owned(),
            Field::Vars => self.vars.clone(),
        };
        self.typed = Some((field, Input::new(&text)));
        None
    }

    /// Applies a key to the line typed: the filter filters as it is typed; `enter` keeps the
    /// line, `esc` drops the vars typed or clears the filter.
    fn type_line(&mut self, key: KeyEvent) -> Option<Ask> {
        let (field, input) = self.typed.as_mut()?;
        let (field, typed) = (*field, input.press(key));
        let text = input.text().to_owned();
        match (field, typed) {
            (Field::Filter, Typed::Editing | Typed::Done) => (self.filter, self.cursor) = (Filter::parse(&text), 0),
            (Field::Filter, Typed::Dropped) => (self.filter, self.cursor) = (Filter::default(), 0),
            (Field::Vars, Typed::Done) => self.vars = text,
            (Field::Vars, _) => {}
        }
        if typed != Typed::Editing {
            self.typed = None;
        }
        None
    }

    /// A click on an api chooses it; on the one chosen before, it calls it, as `enter` does
    /// (D1626, D1628).
    fn click(&mut self, gesture: &Gesture) -> Option<Ask> {
        let Gesture::Click { at, area } = *gesture else { return None };
        let position = call_view::api_at(self, area, at).filter(|_| self.typed.is_none())?;
        let api = self.listed().get(position).map(|api| api.id.clone());
        clicked(&mut self.picked, &mut self.cursor, (position, api)).then(|| self.send()).flatten()
    }

    fn copy(&mut self) -> Option<Ask> {
        let CallPhase::Done(called) = &self.phase else { return None };
        let curl = called.exchange.as_ref()?.curl.clone();
        self.copied = true;
        Some(Ask::Copy(curl))
    }

    fn page(&mut self, code: KeyCode) -> Option<Ask> {
        self.scroll = scrolled(self.scroll, code, call_view::result_lines(self))?;
        None
    }

    fn clear_filter(&mut self) -> Option<Ask> {
        (self.filter, self.cursor) = (Filter::default(), 0);
        None
    }

    /// A call's result, its checks worded as the Run tab words them.
    fn called(&mut self, report: &CallReport) {
        let api = match &self.phase {
            CallPhase::Calling(api) => api.clone(),
            _ => String::new(),
        };
        let checks = report.checks.iter().map(|check| check_line(&report.names, check)).collect();
        let exchange = report.exchange.as_ref().map(|exchange| KeptExchange::new(exchange, Vec::new()));
        let notices = report.notices.iter().map(|notice| clean(notice)).collect();
        self.phase = CallPhase::Done(Box::new(Called { api, exit: report.exit, checks, exchange, notices }));
    }
}

impl Screen for CallScreen {
    fn title(&self) -> &'static str {
        "Call"
    }

    fn bindings(&self) -> Vec<KeyGroup> {
        match self.typed {
            Some((Field::Vars, _)) => vec![("Vars", vec![("⏎", "keep the vars"), ("esc", "drop the change")])],
            Some((Field::Filter, _)) => vec![("Filter", vec![("⏎", "keep the filter"), ("esc", "clear it")])],
            None => vec![("Call tab", keymap::helps(&KEYMAP))],
        }
    }

    fn shown(&mut self) -> Option<Ask> {
        self.read.is_none().then_some(Ask::Apis)
    }

    fn typing(&self) -> bool {
        self.typed.is_some()
    }

    fn input(&mut self, gesture: &Gesture) -> Option<Ask> {
        let Gesture::Key(key) = *gesture else { return self.click(gesture) };
        match self.typed {
            Some(_) => self.type_line(key),
            None => keymap::dispatch(&KEYMAP, self, key),
        }
    }

    fn take(&mut self, update: &Update) {
        match update {
            Update::Apis(apis) => {
                (self.apis, self.read) = (apis.clone(), Some(Ok(())));
                self.cursor = self.cursor.min(self.listed().len().saturating_sub(1));
            }
            Update::ApisFailed(reason) => self.read = Some(Err(first_line(reason))),
            Update::Called(report) => self.called(report),
            Update::CallFailed { reason, help } => {
                self.phase = CallPhase::Failed { reason: first_line(reason), help: help.as_deref().map(clean) };
            }
            _ => {}
        }
    }

    fn draw(&self, frame: &mut Frame<'_>, area: Rect) {
        call_view::draw(self, frame, area);
    }
}
