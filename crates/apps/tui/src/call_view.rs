//! Draws the Call tab (D1592): the status line, the apis on the left, the vars and the last
//! call's checks and exchange on the right.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

use crate::call_screen::{CallPhase, CallScreen, Called, Field};
use crate::detail_view::check_lines;
use crate::exchange_view::exchange_lines;
use crate::hit;
use crate::load_dashboard::counted;
use crate::theme::{self, clean};

/// The height of the Vars pane, borders included.
const VARS_HEIGHT: u16 = 3;

/// Draws `screen` into `area`.
pub fn draw(screen: &CallScreen, frame: &mut Frame<'_>, area: Rect) {
    let [status, apis, vars, result] = areas(area);
    frame.render_widget(Paragraph::new(status_line(screen)), status);
    draw_apis(screen, frame, apis);
    frame.render_widget(vars_pane(screen), vars);
    frame.render_widget(result_pane(screen).scroll((screen.scroll(), 0)), result);
}

/// The status line, the Apis, Vars and result panes of the tab drawn in `area`.
fn areas(area: Rect) -> [Rect; 4] {
    let [status, body] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    let [apis, right] = Layout::horizontal([Constraint::Percentage(35), Constraint::Fill(1)]).areas(body);
    let [vars, result] = Layout::vertical([Constraint::Length(VARS_HEIGHT), Constraint::Fill(1)]).areas(right);
    [status, apis, vars, result]
}

/// The position among the apis listed of the one at `at`, the tab drawn in `area`.
pub fn api_at(screen: &CallScreen, area: Rect, at: Position) -> Option<usize> {
    let [_, apis, ..] = areas(area);
    let listed = screen.listed().len();
    hit::list_row(apis, at, ((listed > 0).then_some(screen.cursor()), 0)).filter(|row| *row < listed)
}

/// What was read, or where the call is.
fn status_line(screen: &CallScreen) -> Line<'static> {
    match (screen.read(), screen.phase()) {
        (_, CallPhase::Calling(api)) => Line::styled(format!("calling {}…", clean(api)), theme::INFO),
        (_, CallPhase::Done(called)) => done_line(called),
        (_, CallPhase::Failed { reason, .. }) | (Some(Err(reason)), CallPhase::Idle) => {
            Line::from(vec![Span::styled("error ", theme::FAIL), Span::raw(clean(reason))])
        }
        (None, CallPhase::Idle) => Line::styled("reading the apis…", theme::INFO),
        (Some(Ok(())), CallPhase::Idle) => {
            Line::styled("⏎ calls the chosen api with the vars, v types them as name=value", theme::DIM)
        }
    }
}

/// `users#list  200  12ms · ✓ 2 checks`, or `✕ 1 of 2 checks` in the failure colour.
fn done_line(called: &Called) -> Line<'static> {
    let mut spans = vec![Span::raw(clean(&called.api))];
    if let Some(exchange) = &called.exchange {
        spans.push(Span::raw(format!("  {}", exchange.status)));
    }
    let failed = called.checks.iter().filter(|check| !check.passed).count();
    let checks = u64::try_from(called.checks.len()).unwrap_or(u64::MAX);
    let (word, style) = match (called.exit, failed) {
        (0, _) => (format!(" · ✓ {}", counted(checks, "check")), theme::PASS),
        (_, 0) => (format!(" · exit {}", called.exit), theme::FAIL),
        _ => (format!(" · ✕ {failed} of {}", counted(checks, "check")), theme::FAIL),
    };
    spans.push(Span::styled(word, style));
    spans.extend(theme::notices(&called.notices));
    Line::from(spans)
}

/// The apis the filter lists, the chosen one highlighted.
fn draw_apis(screen: &CallScreen, frame: &mut Frame<'_>, area: Rect) {
    let listed = screen.listed();
    let items = listed.iter().map(|api| {
        let name = api.name.as_deref().map(|name| Span::styled(format!("  {}", clean(name)), theme::DIM));
        ListItem::new(Line::from(std::iter::once(Span::raw(clean(&api.id))).chain(name).collect::<Vec<_>>()))
    });
    let filter = match screen.typed() {
        Some((Field::Filter, typed)) => format!(" · /{}▏", clean(typed)),
        _ if !screen.filter().is_empty() => format!(" · /{}", clean(screen.filter().text())),
        _ => String::new(),
    };
    let list = List::new(items).block(theme::pane(&format!("Apis · {}{filter}", listed.len())));
    let chosen = (!listed.is_empty()).then_some(screen.cursor());
    let list = list.highlight_style(theme::SELECTED);
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(chosen));
}

/// The vars the next call sends, with a cursor while they are typed.
fn vars_pane(screen: &CallScreen) -> Paragraph<'static> {
    let line = match screen.typed() {
        Some((Field::Vars, typed)) => Line::raw(format!("{}▏", clean(typed))),
        _ if screen.vars().is_empty() => Line::styled("none · v types them: id=7 page=2", theme::DIM),
        _ => Line::raw(clean(screen.vars())),
    };
    Paragraph::new(line).block(theme::pane("Vars"))
}

/// The last call's checks then its exchange, or why it was refused and its help.
fn result_pane(screen: &CallScreen) -> Paragraph<'static> {
    let (title, lines) = match screen.phase() {
        CallPhase::Done(called) => (titled(called, screen.copied()), called_lines(called)),
        CallPhase::Failed { reason, help } => {
            let mut lines = vec![Line::styled(clean(reason), theme::FAIL)];
            lines.extend(help.as_deref().map(|help| Line::styled(format!("help: {}", clean(help)), theme::DIM)));
            ("Refused".to_owned(), lines)
        }
        _ => ("Result".to_owned(), vec![Line::styled("The call's checks and exchange show here.", theme::DIM)]),
    };
    Paragraph::new(lines).block(theme::pane(&title)).wrap(Wrap { trim: false })
}

/// `users#list · copied as curl`.
fn titled(called: &Called, copied: bool) -> String {
    let copied = if copied { " · copied as curl" } else { "" };
    format!("{}{copied}", clean(&called.api))
}

/// The call's checks, a blank, then its exchange section by section.
fn called_lines(called: &Called) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = called.checks.iter().flat_map(check_lines).collect();
    if let Some(exchange) = &called.exchange {
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        lines.extend(exchange_lines(exchange));
    }
    lines
}

/// The rows the result holds, as `pgdn` scrolls them.
pub fn result_lines(screen: &CallScreen) -> usize {
    match screen.phase() {
        CallPhase::Done(called) => called_lines(called).len(),
        _ => 1,
    }
}
