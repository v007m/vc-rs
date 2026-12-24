//! Draws the Explore tab: the status line or the reason being typed, the project by file, the
//! chosen item's details and its explanation, or the file being edited in their place.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use vc_engine::Listed;

use crate::edit_view;
use crate::explore_screen::{ExploreScreen, Note, RECENT_DAYS, is_api};
use crate::history_screen::ReadState;
use crate::hit;
use crate::input::Input;
use crate::theme::{self, clean};

/// The height of the Details pane, borders included.
const DETAILS_HEIGHT: u16 = 7;

/// Draws `screen` into `area`.
pub fn draw(screen: &ExploreScreen, frame: &mut Frame<'_>, area: Rect) {
    let [status, project, right] = areas(area);
    let [details, explain] = Layout::vertical([Constraint::Length(DETAILS_HEIGHT), Constraint::Fill(1)]).areas(right);
    frame.render_widget(Paragraph::new(status_line(screen)), status);
    draw_project(screen, frame, project);
    if let Some(session) = screen.editing() {
        edit_view::draw(session, frame, right);
        return;
    }
    frame.render_widget(details_pane(screen.chosen()), details);
    screen.explain_drawn(theme::pane("Explain").inner(explain).width);
    frame.render_widget(explain_pane(screen), explain);
}

/// An explanation's lines, wrapped as the Explain pane shows them.
fn explanation(text: &str) -> Paragraph<'static> {
    let lines: Vec<Line<'static>> = text.lines().map(|line| Line::raw(clean(line))).collect();
    Paragraph::new(lines).wrap(Wrap { trim: false })
}

/// The rows `text` takes in an Explain pane `width` columns wide within its borders, once its
/// long lines wrap.
pub fn explained_rows(text: &str, width: u16) -> usize {
    explanation(text).line_count(width)
}

/// The reason being typed, or what has been read, or what the last key came to.
fn status_line(screen: &ExploreScreen) -> Line<'static> {
    if let Some((target, reason)) = screen.reason() {
        return prompt(reason, target, screen.note());
    }
    if let Some(session) = screen.editing() {
        return match screen.note() {
            Some(Note::Failed(reason)) => failed(reason),
            _ => edit_view::status_line(session),
        };
    }
    match (screen.reading(), screen.note()) {
        (ReadState::Unread | ReadState::Reading, _) => Line::styled("reading the project…", theme::INFO),
        (ReadState::Failed(reason), _) | (ReadState::Read, Some(Note::Failed(reason))) => failed(reason),
        (ReadState::Read, Some(Note::Said(said))) => Line::styled(clean(said), theme::INFO),
        (ReadState::Read, None) => summary(screen),
    }
}

/// `error <reason>`.
pub fn failed(reason: &str) -> Line<'static> {
    Line::from(vec![Span::styled("error ", theme::FAIL), Span::raw(clean(reason))])
}

/// `skip users.crud#listsUsers because: flaky upstream▏  enter skips · esc cancels`.
fn prompt(reason: &Input, id: &str, note: Option<&Note>) -> Line<'static> {
    let hint = match note {
        Some(Note::Failed(why)) => Span::styled(format!("  {}", clean(why)), theme::FAIL),
        _ => Span::styled("  enter skips · esc cancels", theme::DIM),
    };
    Line::from(vec![
        Span::styled(format!("skip {} because: ", clean(id)), theme::WARN),
        Span::raw(clean(reason.text())),
        Span::styled("▏", theme::TITLE),
        hint,
    ])
}

/// `5 tests and 2 apis · enter explains, t skips or unskips, e edits`, then the notices; under
/// `c`, the counts are of what changed in the last week.
fn summary(screen: &ExploreScreen) -> Line<'static> {
    let items = screen.items();
    let apis = items.iter().filter(|item| is_api(item)).count();
    let counted = format!("{} tests and {apis} apis", items.len() - apis);
    let keys = " · enter explains, t skips or unskips, e edits";
    let mut spans = vec![Span::styled(counted, theme::DIM)];
    if screen.recent() {
        spans.push(Span::styled(format!(" changed in the last {RECENT_DAYS} days · c shows all"), theme::INFO));
    }
    spans.push(Span::styled(keys, theme::DIM));
    Line::from_iter(spans.into_iter().chain(theme::notices(screen.notices())))
}

/// The status line, the Project list and the right-hand side, of the tab drawn in `area`.
fn areas(area: Rect) -> [Rect; 3] {
    let [status, body] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    let [project, right] = Layout::horizontal([Constraint::Percentage(45), Constraint::Fill(1)]).areas(body);
    [status, project, right]
}

/// The Project list's rows: each item's position, the first of a file's under the file's
/// path, a row that is `true` here.
fn project_rows(items: &[Listed]) -> Vec<(usize, bool)> {
    let mut rows = Vec::with_capacity(items.len());
    let mut file = None;
    for (position, item) in items.iter().enumerate() {
        if file != Some(item.path.as_str()) {
            file = Some(item.path.as_str());
            rows.push((position, true));
        }
        rows.push((position, false));
    }
    rows
}

/// The row of `rows` the cursor is on.
fn chosen_row(rows: &[(usize, bool)], cursor: usize) -> Option<usize> {
    rows.iter().position(|row| *row == (cursor, false))
}

/// The position of the item at `at`, the tab drawn in `area`; a file's path is none.
pub fn item_at(screen: &ExploreScreen, area: Rect, at: Position) -> Option<usize> {
    let [_, project, _] = areas(area);
    let rows = project_rows(screen.items());
    let row = hit::list_row(project, at, (chosen_row(&rows, screen.cursor()), 0))?;
    rows.get(row).filter(|(_, path)| !path).map(|(position, _)| *position)
}

/// The items under their files' paths, the chosen one highlighted.
fn draw_project(screen: &ExploreScreen, frame: &mut Frame<'_>, area: Rect) {
    let (items, rows) = (screen.items(), project_rows(screen.items()));
    let lines = rows.iter().filter_map(|(position, path)| {
        let item = items.get(*position)?;
        Some(ListItem::new(if *path { Line::styled(clean(&item.path), theme::DIM) } else { item_line(item) }))
    });
    let list = List::new(lines).block(theme::pane("Project")).highlight_style(theme::SELECTED).highlight_symbol("▸ ");
    let chosen = chosen_row(&rows, screen.cursor());
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(chosen));
}

/// `  deletesUser  Deletes a user  – skipped`: the ID within its file, the name and the skip.
fn item_line(item: &Listed) -> Line<'static> {
    let short = item.id.split_once('#').map_or(item.id.as_str(), |(_, short)| short);
    let mut spans = vec![Span::raw(format!("  {}", clean(short)))];
    if let Some(name) = &item.name {
        spans.push(Span::styled(format!("  {}", clean(name)), theme::DIM));
    }
    if item.skipped {
        spans.push(Span::styled("  – skipped", theme::WARN));
    }
    Line::from(spans)
}

/// The chosen item's ID, name, file, tags, and for a test whether it runs.
fn details_pane(chosen: Option<&Listed>) -> Paragraph<'static> {
    let Some(item) = chosen else {
        return Paragraph::new(Line::styled("nothing to show yet", theme::DIM)).block(theme::pane("Details"));
    };
    let none = || "—".to_owned();
    let mut lines = vec![
        field("id", clean(&item.id), Style::new()),
        field("name", item.name.as_deref().map_or_else(none, clean), Style::new()),
        field("file", clean(&item.path), Style::new()),
        field("tags", if item.tags.is_empty() { none() } else { clean(&item.tags.join(", ")) }, Style::new()),
    ];
    if !is_api(item) {
        let (runs, style) = if item.skipped { ("skipped · t unskips", theme::WARN) } else { ("runs", theme::PASS) };
        lines.push(field("status", runs.to_owned(), style));
    }
    Paragraph::new(lines).block(theme::pane("Details"))
}

/// `name    List users`: a label, then its value in `style`.
fn field(label: &str, value: String, style: Style) -> Line<'static> {
    Line::from(vec![Span::styled(format!("{label:<8}"), theme::DIM), Span::styled(value, style)])
}

/// How a run sees the chosen item, once explained, or how to ask.
fn explain_pane(screen: &ExploreScreen) -> Paragraph<'static> {
    let block = theme::pane("Explain");
    if let Some(id) = screen.explaining() {
        return Paragraph::new(Line::styled(format!("explaining {}…", clean(id)), theme::INFO)).block(block);
    }
    match (screen.explained(), screen.chosen()) {
        (Some((id, text)), Some(chosen)) if *id == chosen.id => {
            explanation(text).scroll((screen.scroll(), 0)).block(block)
        }
        (_, Some(chosen)) => {
            let hint = format!("enter shows how a run sees {}: its URL, vars and checks", clean(&chosen.id));
            Paragraph::new(Line::styled(hint, theme::DIM)).wrap(Wrap { trim: true }).block(block)
        }
        (_, None) => Paragraph::new("").block(block),
    }
}
