//! The UI's state and what each key does to it. Nothing here touches the terminal or the
//! engine: a key that needs the engine gives back an [`Ask`], and what the engine sends back
//! comes in as an [`Update`].

use std::cell::Cell;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Frame;
use vc_engine::{Engine, RunFeed};

use crate::keymap::{self, Binding, Gesture, KeyGroup};
use crate::palette::Theme;
use crate::screen::{Ask, Flight, Screen, Update, scrolled};
use crate::{help_view, tabs, view};

/// The keys every tab has, as the help lists them; the first binding listing a key takes it.
pub const KEYMAP: [Binding<Tui>; 6] = [
    Binding { key: "1-6", label: "choose a tab", codes: DIGITS, act: |tui, key| tui.choose_number(key.code) },
    Binding { key: "tab", label: "next tab", codes: &[KeyCode::Tab], act: |tui, _| tui.choose(tui.tab + 1) },
    Binding {
        key: "shift-tab",
        label: "previous tab",
        codes: &[KeyCode::BackTab],
        act: |tui, _| tui.choose(tui.tab + tui.screens.len() - 1),
    },
    Binding {
        key: "?",
        label: "open or close this help",
        codes: &[KeyCode::Char('?')],
        act: |tui, _| {
            (tui.help, tui.help_scroll) = (!tui.help, 0);
            None
        },
    },
    Binding {
        key: "esc",
        label: "close this help, or go back",
        codes: &[KeyCode::Esc],
        act: |tui, key| {
            if !std::mem::take(&mut tui.help) {
                return tui.hand_on(key);
            }
            None
        },
    },
    Binding { key: "q, ctrl-c", label: "quit", codes: &[KeyCode::Char('q')], act: |tui, key| tui.quit(key) },
];

/// The digit keys, which choose a tab by its number.
const DIGITS: &[KeyCode] = &[
    KeyCode::Char('0'),
    KeyCode::Char('1'),
    KeyCode::Char('2'),
    KeyCode::Char('3'),
    KeyCode::Char('4'),
    KeyCode::Char('5'),
    KeyCode::Char('6'),
    KeyCode::Char('7'),
    KeyCode::Char('8'),
    KeyCode::Char('9'),
];

/// The global keys that work while the help is open; any other key is dropped then.
const OVER_HELP: [char; 2] = ['?', 'q'];

/// What `vc tui` was started with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TuiOptions {
    /// The project's name, in the header.
    pub project: String,
    /// The active profiles (`--profile`); the config's default when empty.
    pub profiles: Vec<String>,
    /// The importers the Import tab offers, by name.
    pub importers: Vec<String>,
    /// Where a path typed into a tab starts from: the working folder, or the project root
    /// with `--project`; the process's working folder when empty.
    pub base: PathBuf,
    /// The palette and colour depth the screens are painted in (D1593).
    pub theme: Theme,
    /// Whether the UI takes the mouse: clicks and the wheel (D1594); `--no-mouse` leaves it to
    /// the terminal, to select text.
    pub mouse: bool,
}

impl TuiOptions {
    /// Options for `project` under `profiles`, offering the engine's importers.
    #[must_use]
    pub fn new(project: impl Into<String>, profiles: Vec<String>) -> Self {
        Self {
            project: project.into(),
            profiles,
            importers: Engine::importers(),
            base: PathBuf::new(),
            theme: Theme::default(),
            mouse: true,
        }
    }
}

/// The terminal UI's state: the tabs' screens, the chosen one, whether the help is open, the
/// runs and load runs in flight, and whether to quit.
#[derive(Debug)]
#[non_exhaustive]
pub struct Tui {
    options: TuiOptions,
    screens: Vec<Box<dyn Screen>>,
    tab: usize,
    help: bool,
    /// How far the help is scrolled, and the rows it had room for when last drawn.
    help_scroll: u16,
    help_room: Cell<u16>,
    in_flight: Vec<Flight>,
    confirming: bool,
    quitting: bool,
}

impl Tui {
    /// The UI as it opens: on the first tab, the help closed.
    #[must_use]
    pub fn new(options: TuiOptions) -> Self {
        let screens = tabs::screens(&options);
        Self {
            options,
            screens,
            tab: 0,
            help: false,
            help_scroll: 0,
            help_room: Cell::new(0),
            in_flight: Vec::new(),
            confirming: false,
            quitting: false,
        }
    }

    /// Applies one key: the digits choose a tab, `tab` and `shift-tab` cycle them, `?` opens
    /// and closes the help, `esc` closes it, and `q` (without `ctrl` or `alt`) or `ctrl-c`
    /// quits; any other key goes to the chosen tab, which may ask the engine for something, as
    /// may a tab when it is chosen. While a run or load run is in flight, `q` asks to be pressed
    /// again, as quitting stops it. While the help is open, every other key is dropped. While
    /// the chosen tab takes text, every key but `ctrl-c` goes to it. A release or repeat event
    /// is ignored.
    pub fn press(&mut self, key: KeyEvent) -> Option<Ask> {
        if key.kind != KeyEventKind::Press {
            return None;
        }
        let confirming = self.confirming;
        let ask = self.apply(key);
        if confirming {
            self.confirming = false;
        }
        if let Some(flight) = asked(ask.as_ref()).filter(|flight| !self.in_flight.contains(flight)) {
            self.in_flight.push(flight);
        }
        ask
    }

    /// [`Tui::press`] for a key pressed, through the global keymap, then the chosen tab's.
    fn apply(&mut self, key: KeyEvent) -> Option<Ask> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quitting = true;
            return None;
        }
        if self.current().is_some_and(Screen::typing) {
            return self.hand_on(key);
        }
        let over_help =
            matches!(key.code, KeyCode::Char(typed) if OVER_HELP.contains(&typed)) || key.code == KeyCode::Esc;
        if self.help && !over_help {
            return self.scroll_help(key.code);
        }
        match keymap::find(&KEYMAP, key.code) {
            Some(binding) => (binding.act)(self, key),
            None => self.hand_on(key),
        }
    }

    /// Hands `key` to the chosen tab; what it asks for.
    fn hand_on(&mut self, key: KeyEvent) -> Option<Ask> {
        self.screens.get_mut(self.tab).and_then(|screen| screen.input(&Gesture::Key(key)))
    }

    /// `q` without `ctrl` or `alt` quits, unless a run or load run is in flight and the key
    /// before was not this `q`: then it asks for `q` again. With either held, the tab has it.
    fn quit(&mut self, key: KeyEvent) -> Option<Ask> {
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return if self.help { None } else { self.hand_on(key) };
        }
        if self.in_flight.is_empty() || self.confirming {
            self.quitting = true;
        } else {
            self.confirming = true;
        }
        None
    }

    /// Hands what the engine sent back to the tabs. The end of a run or load run takes only
    /// that one out of flight; once none is left, `q` quits at once again.
    pub fn update(&mut self, update: &Update) {
        if let Some(flight) = ended(update) {
            self.in_flight.retain(|own| *own != flight);
            self.confirming &= !self.in_flight.is_empty();
        }
        for screen in &mut self.screens {
            screen.take(update);
        }
        if matches!(update, Update::Stored(_)) && !self.in_flight.contains(&Flight::Run) {
            self.choose(tabs::RUN);
        }
    }

    /// Whether a key asked to quit.
    #[must_use]
    pub const fn quitting(&self) -> bool {
        self.quitting
    }

    /// The chosen tab's title.
    #[must_use]
    pub fn tab(&self) -> &'static str {
        self.current().map_or("", |screen| screen.title())
    }

    /// Draws the whole screen into `frame`.
    pub fn draw(&self, frame: &mut Frame<'_>) {
        view::draw(self, frame);
    }

    /// What `vc tui` was started with.
    pub(crate) const fn options(&self) -> &TuiOptions {
        &self.options
    }

    /// Whether `q` was pressed during a run or load run and waits to be pressed again.
    pub(crate) const fn confirming(&self) -> bool {
        self.confirming
    }

    /// The run and the load run in progress, in the order they were asked for: one may be
    /// starting as the other is still returning.
    pub(crate) fn in_flight(&self) -> &[Flight] {
        &self.in_flight
    }

    /// How far the help is scrolled, in rows.
    pub(crate) const fn help_scroll(&self) -> u16 {
        self.help_scroll
    }

    /// The help was drawn with room for `rows` of its rows.
    pub(crate) fn help_drawn(&self, rows: u16) {
        self.help_room.set(rows);
    }

    /// The chosen tab's keys, in their groups.
    pub(crate) fn key_groups(&self) -> Vec<KeyGroup> {
        self.current().map(Screen::bindings).unwrap_or_default()
    }

    /// `↑` `↓` `pgup` `pgdn` scroll the help, kept within its rows; any other key is dropped.
    fn scroll_help(&mut self, code: KeyCode) -> Option<Ask> {
        let rows = help_view::help_lines(&self.key_groups(), self.options.mouse).len();
        let last = u16::try_from(rows.saturating_sub(usize::from(self.help_room.get()))).unwrap_or(u16::MAX);
        let scroll = match code {
            KeyCode::Down => self.help_scroll.saturating_add(1),
            KeyCode::Up => self.help_scroll.saturating_sub(1),
            _ => scrolled(self.help_scroll, code, rows)?,
        };
        self.help_scroll = scroll.min(last);
        None
    }

    /// Whether the help is open.
    pub(crate) const fn help(&self) -> bool {
        self.help
    }

    /// The position of the chosen tab.
    pub(crate) const fn position(&self) -> usize {
        self.tab
    }

    /// Every tab's screen, in order.
    pub(crate) fn screens(&self) -> &[Box<dyn Screen>] {
        &self.screens
    }

    /// The chosen tab's screen.
    pub(crate) fn current(&self) -> Option<&dyn Screen> {
        self.screens.get(self.tab).map(AsRef::as_ref)
    }

    /// Chooses the tab numbered by the digit `code` from 1, when there is one.
    fn choose_number(&mut self, code: KeyCode) -> Option<Ask> {
        let KeyCode::Char(digit) = code else { return None };
        let number = digit.to_digit(10).and_then(|number| usize::try_from(number).ok());
        let number = number.filter(|number| (1..=self.screens.len()).contains(number))?;
        self.choose(number - 1)
    }

    /// Chooses the tab at `position`, wrapping round, and closes the help; what the tab asks
    /// for to show.
    fn choose(&mut self, position: usize) -> Option<Ask> {
        self.tab = position % self.screens.len().max(1);
        self.help = false;
        self.screens.get_mut(self.tab).and_then(|screen| screen.shown())
    }
}

/// The work in flight `ask` starts, if the driver takes it.
const fn asked(ask: Option<&Ask>) -> Option<Flight> {
    match ask {
        Some(Ask::Run(_)) => Some(Flight::Run),
        Some(Ask::Load(_)) => Some(Flight::Load),
        _ => None,
    }
}

/// The work in flight `update` ends: a run's last feed item or failure, or a load run's.
const fn ended(update: &Update) -> Option<Flight> {
    match update {
        Update::Run(RunFeed::Done(_)) | Update::RunFailed(_) => Some(Flight::Run),
        Update::Loaded(_) | Update::LoadFailed(_) => Some(Flight::Load),
        _ => None,
    }
}

#[path = "app_mouse.rs"]
mod mouse;
