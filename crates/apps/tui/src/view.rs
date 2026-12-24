//! Draws the UI: the header with the tab bar, the chosen tab's screen, the footer's keys, and
//! the help over them when it is open.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use crate::app::{self, Tui};
use crate::keymap::{self, KeyHelp};
use crate::screen::{Flight, Screen};
use crate::theme;

/// The keys every tab has, as the footer and the help show them.
const GLOBAL_KEYS: [KeyHelp; 4] = [("1-6", "choose tab"), ("tab", "next tab"), ("?", "help"), ("q", "quit")];

/// The global keys the footer still shows after a tab's own keys; the help lists the rest.
const SHORT_KEYS: [KeyHelp; 2] = [("?", "help"), ("q", "quit")];

/// The width of the help's key column.
const HELP_KEY_WIDTH: usize = 11;

/// The footer while quitting waits on what is in flight: a run, a load run, or both (see
/// [`flown`]).
const STOPPING: [&str; 3] = [
    " stopping the run in progress: its cleanups get a few seconds, then it is abandoned…",
    " stopping the load run in progress: its cleanups get a few seconds, then it is abandoned…",
    " stopping the run and the load run in progress: their cleanups get a few seconds, then they are abandoned…",
];

/// The footer when `q` waits to be pressed again: a run, a load run, or both in flight (see
/// [`flown`]).
const CONFIRM: [&str; 3] = [
    " a run is in progress: press q again to stop it and quit, any other key to stay",
    " a load run is in progress: press q again to stop it and quit, any other key to stay",
    " a run and a load run are in progress: press q again to stop them and quit, any other key to stay",
];

/// Which wording of [`STOPPING`] and [`CONFIRM`] fits `in_flight`: a run when the UI has not
/// heard of either.
const fn flown(in_flight: &[Flight]) -> usize {
    match in_flight {
        [Flight::Load] => 1,
        [_, _, ..] => 2,
        _ => 0,
    }
}

/// Draws `tui` as it was when it quit, its footer saying the run in progress is being ended.
pub fn draw_stopping(tui: &Tui, frame: &mut Frame<'_>) {
    paint(tui, frame);
    let area = frame.area();
    let footer = Rect { y: area.bottom().saturating_sub(1), height: area.height.min(1), ..area };
    frame.render_widget(Clear, footer);
    frame.render_widget(
        Paragraph::new(Span::styled(STOPPING[flown(tui.in_flight())], theme::WARN)).style(theme::BASE),
        footer,
    );
    tui.options().theme.repaint(frame.buffer_mut());
}

/// Draws `tui` into the whole of `frame`, in its theme.
pub fn draw(tui: &Tui, frame: &mut Frame<'_>) {
    paint(tui, frame);
    tui.options().theme.repaint(frame.buffer_mut());
}

/// Draws `tui` into the whole of `frame`, in the dark palette.
fn paint(tui: &Tui, frame: &mut Frame<'_>) {
    let [header, body, footer] = areas(frame.area());
    frame.render_widget(Block::new().style(theme::BASE), frame.area());
    draw_header(tui, frame, header);
    let own = tui.current().map(Screen::bindings).unwrap_or_default();
    if let Some(screen) = tui.current() {
        screen.draw(frame, body);
    }
    let global: &[KeyHelp] = if own.is_empty() { &GLOBAL_KEYS } else { &SHORT_KEYS };
    if tui.confirming() {
        frame.render_widget(Paragraph::new(Span::styled(CONFIRM[flown(tui.in_flight())], theme::WARN)), footer);
    } else {
        frame.render_widget(Paragraph::new(footer_keys(&own, global, footer.width)), footer);
    }
    if tui.help() {
        draw_help(&own, frame, body);
    }
}

/// The header, the chosen tab's area and the footer, of a terminal of `size`.
pub fn areas(size: Rect) -> [Rect; 3] {
    Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)]).areas(size)
}

/// The tab whose name in the tab bar of `header` is at `column`.
pub fn tab_at(tui: &Tui, header: Rect, column: u16) -> Option<usize> {
    let mut left = bar_area(tui, header).x;
    for (position, span) in tab_bar(tui).spans.iter().enumerate() {
        let right = left.saturating_add(u16::try_from(span.width()).unwrap_or(u16::MAX));
        if (left..right).contains(&column) {
            return (position % 2 == 0).then_some(position / 2);
        }
        left = right;
    }
    None
}

/// Where the tab bar sits: at the right of `header`.
fn bar_area(tui: &Tui, header: Rect) -> Rect {
    let width = u16::try_from(tab_bar(tui).width()).unwrap_or(u16::MAX);
    let [_, bar] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)]).areas(header);
    bar
}

/// The product mark, project and profiles on the left; the tab bar on the right.
fn draw_header(tui: &Tui, frame: &mut Frame<'_>, area: Rect) {
    let options = tui.options();
    let profiles = if options.profiles.is_empty() { "default".to_owned() } else { options.profiles.join(",") };
    let left = Line::from(vec![
        Span::styled("◆ vibranium ", theme::TITLE),
        Span::raw(theme::clean(&options.project)),
        Span::styled("  profile ", theme::DIM),
        Span::raw(theme::clean(&profiles)),
    ]);
    let bar = bar_area(tui, area);
    frame.render_widget(Paragraph::new(left), Rect { width: bar.x.saturating_sub(area.x), ..area });
    frame.render_widget(Paragraph::new(tab_bar(tui)), bar);
}

/// `1 Run  2 Explore …`, the chosen one highlighted.
fn tab_bar(tui: &Tui) -> Line<'static> {
    let spans = tui.screens().iter().enumerate().flat_map(|(position, screen)| {
        let style = if position == tui.position() { theme::SELECTED } else { theme::DIM };
        [Span::styled(format!(" {} {} ", position + 1, screen.title()), style), Span::raw(" ")]
    });
    Line::from(spans.collect::<Vec<_>>())
}

/// As many of the tab's `own` keys as fit `width` beside the `global` ones, the last dropped first,
/// then the `global` ones, so `? help` always shows; the help lists every key.
fn footer_keys(own: &[KeyHelp], global: &[KeyHelp], width: u16) -> Line<'static> {
    let room = usize::from(width).saturating_sub(keys(global.iter()).width());
    let fits = |count: &usize| own.get(..*count).is_some_and(|kept| keys(kept.iter()).width() <= room);
    let shown = (0..=own.len()).rev().find(fits).unwrap_or(0);
    keys(own.iter().take(shown).chain(global))
}

/// `key label` pairs, each key marked.
fn keys<'a>(pairs: impl Iterator<Item = &'a KeyHelp>) -> Line<'static> {
    let spans = pairs.flat_map(|(key, label)| {
        [Span::raw(" "), Span::styled(format!(" {key} "), theme::KEY), Span::styled(format!(" {label}"), theme::DIM)]
    });
    Line::from(spans.collect::<Vec<_>>())
}

/// The help, centred over `area`: the tab's own keys, then the global ones, from their keymaps.
fn draw_help(own: &[KeyHelp], frame: &mut Frame<'_>, area: Rect) {
    let global = keymap::helps(&app::KEYMAP);
    let lines: Vec<Line<'static>> = own
        .iter()
        .chain(&global)
        .map(|(key, does)| {
            Line::from(vec![Span::styled(format!("{key:<HELP_KEY_WIDTH$}"), theme::TITLE), Span::raw(*does)])
        })
        .collect();
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX).saturating_add(2);
    let [row] = Layout::vertical([Constraint::Length(height)]).flex(Flex::Center).areas(area);
    let [help] = Layout::horizontal([Constraint::Length(44)]).flex(Flex::Center).areas(row);
    frame.render_widget(Clear, help);
    frame.render_widget(Paragraph::new(lines).block(theme::pane("Help")).style(theme::BASE), help);
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
