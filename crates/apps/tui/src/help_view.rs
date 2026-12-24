//! The help (D1627), opened with `?`: the keys in groups, the view's and the tab's first, then
//! the global ones and the mouse's, centred over the tab and scrolled with `↑` `↓` `pgup`
//! `pgdn` when they do not fit.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use crate::app::{self, Tui};
use crate::keymap::{self, KeyGroup, KeyHelp};
use crate::theme;

/// The width of the key column in the help.
const KEY_WIDTH: usize = 11;

/// The help's width, borders included.
const WIDTH: u16 = 48;

/// What the mouse does, when the UI has it (D1626).
const MOUSE: [KeyHelp; 3] =
    [("click", "choose a tab or a row"), ("click again", "open the row, as ⏎ does"), ("wheel", "move, as ↑↓ do")];

/// The help's lines: each group under its title, a blank between groups.
pub fn help_lines(own: &[KeyGroup], mouse: bool) -> Vec<Line<'static>> {
    let global = ("Global", keymap::helps(&app::KEYMAP));
    let pointer = mouse.then(|| ("Mouse", MOUSE.to_vec()));
    let groups = own.iter().chain([&global]).chain(pointer.as_ref());
    let mut lines = Vec::new();
    for (title, keys) in groups {
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        lines.push(Line::styled(*title, theme::DIM.add_modifier(Modifier::BOLD)));
        lines.extend(keys.iter().map(|(key, does)| {
            Line::from(vec![Span::styled(format!("{key:<KEY_WIDTH$}"), theme::TITLE), Span::raw(*does)])
        }));
    }
    lines
}

/// Draws the help for the chosen tab over `area`, scrolled as `tui` has it; keeps the rows it
/// had room for.
pub fn draw_help(tui: &Tui, frame: &mut Frame<'_>, area: Rect) {
    let lines = help_lines(&tui.key_groups(), tui.options().mouse);
    let count = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    let height = count.saturating_add(2).min(area.height);
    let room = height.saturating_sub(2);
    tui.help_drawn(room);
    let [row] = Layout::vertical([Constraint::Length(height)]).flex(Flex::Center).areas(area);
    let [help] = Layout::horizontal([Constraint::Length(WIDTH)]).flex(Flex::Center).areas(row);
    let title = if count > room { "Help · ↑↓ scroll" } else { "Help" };
    let first = tui.help_scroll().min(count.saturating_sub(room));
    frame.render_widget(Clear, help);
    let pane = Paragraph::new(lines).block(theme::pane(title)).style(theme::BASE).scroll((first, 0));
    frame.render_widget(pane, help);
}
