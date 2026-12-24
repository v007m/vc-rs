//! Draws the Run tab: the status line, the tests by file, the chosen test and the requests.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use vc_engine::{RunReport, TestStatus, Totals};

use crate::detail_view::{Shown, detail_pane};
use crate::exchange_view::exchange_pane;
use crate::grid_view::Fit;
use crate::hit::{self, first_shown};
use crate::overview_view::overview_pane;
use crate::run_model::{FileGroup, Finished, Phase, RequestLine, RunModel};
use crate::run_screen::{RunScreen, RunView};
use crate::run_tree::{Order, Sort, Waiting};
use crate::step_line::millis_text;
use crate::theme::{self, clean};
use crate::transcript_view::transcript_pane;

/// The height of the Requests pane, borders included.
const REQUESTS_HEIGHT: u16 = 8;

/// Below this width the Test view takes the whole tab (D1561).
const NARROW: u16 = 100;

/// Draws `screen` into `area`: the tests on the left, the chosen test and the requests on the
/// right; the Test view alone when the tab is narrow.
pub fn draw(screen: &RunScreen, frame: &mut Frame<'_>, area: Rect) {
    let (status, panes) = panes(screen, area);
    frame.render_widget(Paragraph::new(status_line(screen.model())), status);
    let [tests, detail, requests] = match panes {
        Ok(panes) => panes,
        Err(body) => {
            draw_detail(screen, frame, body);
            return;
        }
    };
    draw_tests(screen, frame, tests);
    draw_detail(screen, frame, detail);
    frame.render_widget(requests_pane(screen.model(), requests.height), requests);
}

/// The status line, then the tests, detail and requests panes; or only the body, for the
/// Test view alone, when the tab is narrow.
fn panes(screen: &RunScreen, area: Rect) -> (Rect, Result<[Rect; 3], Rect>) {
    let [status, body] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    if screen.view() != RunView::Tree && body.width < NARROW {
        return (status, Err(body));
    }
    let [tests, right] = Layout::horizontal([Constraint::Percentage(40), Constraint::Fill(1)]).areas(body);
    let [detail, requests] = Layout::vertical([Constraint::Fill(1), Constraint::Length(REQUESTS_HEIGHT)]).areas(right);
    (status, Ok([tests, detail, requests]))
}

/// The position among the tests listed of the test row at `at`, the tab drawn in `area`.
pub fn test_at(screen: &RunScreen, area: Rect, at: Position) -> Option<usize> {
    let (_, Ok([tests, ..])) = panes(screen, area) else { return None };
    let (rows, chosen) = rows(screen);
    let row = hit::list_row(tests, at, (chosen, 0))?;
    let tests_before = rows.get(..row)?.iter().filter(|row| matches!(row, Row::Test(_))).count();
    matches!(rows.get(row), Some(Row::Test(_))).then_some(tests_before)
}

/// The chosen test, scrolled; a finished run's Overview before one is chosen (D1571); a
/// conversation with its chosen row in view in the Transcript view (D1622).
fn draw_detail(screen: &RunScreen, frame: &mut Frame<'_>, area: Rect) {
    screen.detail_drawn(area.width.saturating_sub(2));
    let conversation = screen.conversation().filter(|_| screen.view() == RunView::Transcript);
    if let Some(conversation) = conversation {
        let (pane, line) = transcript_pane(conversation, screen.transcript());
        let first = first_shown(Some(line), usize::from(area.height.saturating_sub(2)).max(1));
        frame.render_widget(pane.scroll((u16::try_from(first).unwrap_or(u16::MAX), 0)), area);
        return;
    }
    frame.render_widget(detail(screen).scroll((screen.scroll(), 0)), area);
}

/// The chosen test's pane, or the finished run's Overview before a test is chosen.
fn detail(screen: &RunScreen) -> Paragraph<'static> {
    match &screen.model().phase {
        Phase::Done(report) if !screen.selection().chosen() && screen.view() == RunView::Tree => {
            overview_pane(screen.model(), report, screen.detail_width())
        }
        _ => chosen(screen),
    }
}

/// The chosen test's pane, or its chosen step's exchange in the Exchange view.
fn chosen(screen: &RunScreen) -> Paragraph<'static> {
    let selected = screen.selected();
    if screen.view() == RunView::Exchange {
        return exchange_of(screen);
    }
    let summary = selected.and_then(|test| screen.model().summary(&test.test));
    let step = (screen.view() == RunView::Test).then_some(screen.step_cursor());
    let (diffs_folded, sources) = (screen.diffs_folded(), screen.sources());
    let grid = Fit { width: usize::from(screen.detail_width()), first: screen.grid_column() };
    detail_pane(selected, summary, &Shown { diffs_folded, sources, step, grid })
}

/// The chosen step's last exchange, titled with the step, or where to find it once not kept.
fn exchange_of(screen: &RunScreen) -> Paragraph<'static> {
    let mut title = screen.chosen_step().map_or_else(String::new, |step| step.name.clone());
    if screen.copied() {
        title.push_str(" · copied as curl");
    }
    exchange_pane(&title, screen.chosen_exchange(), screen.model().run_number())
}

/// The rows the chosen test's pane holds, wrapped at the width it was last drawn.
pub fn detail_lines(screen: &RunScreen) -> usize {
    detail(screen).line_count(screen.detail_width().max(1))
}

/// `running 2/3  ✓ 1  ✕ 1 …`, or what the run is waiting for or how it ended, or why the run
/// asked for did not start.
fn status_line(model: &RunModel) -> Line<'static> {
    let mut spans = model.refused.as_deref().map_or_else(|| phase_spans(model), failed);
    if model.missed > 0 {
        spans.push(Span::styled(format!("  missed {} events; `vc history` has them", model.missed), theme::WARN));
    }
    Line::from(spans)
}

/// `error …`.
fn failed(reason: &str) -> Vec<Span<'static>> {
    vec![Span::styled("error ", theme::FAIL), Span::raw(reason.to_owned())]
}

/// Where the run is, `stopping` once `x` asked it to stop.
fn phase_spans(model: &RunModel) -> Vec<Span<'static>> {
    match &model.phase {
        Phase::Idle => {
            vec![Span::styled("no run yet · a runs every test, R reruns the last run's failures", theme::DIM)]
        }
        Phase::Starting if model.stopping => vec![Span::styled("stopping…", theme::WARN)],
        Phase::Starting => vec![Span::styled("starting…", theme::INFO)],
        Phase::Running if model.stopping => progress("stopping…", theme::WARN, model),
        Phase::Running => progress("running", theme::INFO, model),
        Phase::Done(report) => {
            let (word, style) = ending(report);
            let numbered = progress(word, style, model).into_iter().chain(report.run.map(run_number));
            numbered.chain(theme::notices(&report.notices)).collect()
        }
        Phase::Failed(reason) => failed(reason),
        Phase::Stored(run) => {
            let mut spans = vec![Span::styled(format!("stored run #{run}"), theme::INFO)];
            spans.extend(counts(&model.totals, false));
            spans.push(Span::styled("  · a runs every test", theme::DIM));
            spans
        }
    }
}

fn progress(word: &'static str, style: Style, model: &RunModel) -> Vec<Span<'static>> {
    let mut spans = vec![Span::styled(word, style), Span::raw(format!(" {}/{} ", model.finished(), model.planned))];
    spans.extend(counts(&model.totals, true));
    let failed = model.totals.summaries_failed;
    if failed > 0 {
        let word = if failed == 1 { "summary" } else { "summaries" };
        spans.push(Span::styled(format!("  {failed} {word} failed"), theme::FAIL));
    }
    spans.push(Span::styled(format!("  {} requests", model.sent), theme::DIM));
    spans
}

/// ` ✓ 2  ✕ 1  ⊘ 0  ↻ 0  – 1`, without the zeros unless `zeros`.
pub fn counts(totals: &Totals, zeros: bool) -> Vec<Span<'static>> {
    let counted = [
        (TestStatus::Passed, totals.passed),
        (TestStatus::Failed, totals.failed),
        (TestStatus::Blocked, totals.blocked),
        (TestStatus::Flaky, totals.flaky),
        (TestStatus::Skipped, totals.skipped),
        (TestStatus::AllowedFailure, totals.allowed_failures),
    ];
    counted
        .into_iter()
        .filter(|(_, count)| zeros || *count > 0)
        .map(|(status, count)| {
            let (mark, style) = theme::mark(status);
            Span::styled(format!(" {mark} {count} "), style)
        })
        .collect()
}

/// How a finished run ended, by its exit code.
const fn ending(report: &RunReport) -> (&'static str, Style) {
    match report.exit {
        0 => ("passed", theme::PASS),
        2 => ("nothing ran", theme::DIM),
        130 => ("cancelled", theme::WARN),
        _ => ("failed", theme::FAIL),
    }
}

fn run_number(run: u64) -> Span<'static> {
    Span::styled(format!("  run #{run}"), theme::DIM)
}

/// A row of the Tests pane: a file, a test of it listed, or one still waiting (D1584).
enum Row<'a> {
    File(&'a FileGroup),
    Test(&'a Finished),
    Waiting(&'a Waiting),
}

impl Row<'_> {
    /// Its place in its file.
    const fn order(&self) -> Order {
        match self {
            Row::File(_) => (0, 0),
            Row::Test(test) => test.order,
            Row::Waiting(waiting) => waiting.order,
        }
    }
}

/// The Tests pane's rows, each file then its rows, and the chosen test's position.
fn rows(screen: &RunScreen) -> (Vec<Row<'_>>, Option<usize>) {
    let (mut rows, mut chosen, mut position) = (Vec::new(), None, 0);
    for group in &screen.model().files {
        let listed = group_rows(screen, group);
        if listed.is_empty() {
            continue;
        }
        rows.push(Row::File(group));
        for row in listed {
            if matches!(row, Row::Test(_)) {
                chosen = chosen.or_else(|| (position == screen.selection().cursor()).then_some(rows.len()));
                position += 1;
            }
            rows.push(row);
        }
    }
    (rows, chosen)
}

/// A file's rows: its tests listed and, unless only failures are, those waiting; in plan order
/// the waiting go among the finished, in another order after them.
fn group_rows<'a>(screen: &RunScreen, group: &'a FileGroup) -> Vec<Row<'a>> {
    let selection = screen.selection();
    let mut rows: Vec<Row<'a>> = selection.ordered(group).into_iter().map(Row::Test).collect();
    rows.extend(group.waiting.iter().filter(|waiting| selection.shows_waiting(waiting)).map(Row::Waiting));
    if selection.sort() == Sort::Plan {
        rows.sort_by_key(Row::order);
    }
    rows
}

/// The tests by file, the chosen one highlighted and kept in view; only the rows in view are
/// drawn.
fn draw_tests(screen: &RunScreen, frame: &mut Frame<'_>, area: Rect) {
    let (rows, chosen) = rows(screen);
    let room = usize::from(area.height.saturating_sub(2)).max(1);
    let first = first_shown(chosen, room);
    let items = rows.iter().skip(first).take(room).map(|row| match row {
        Row::File(group) => ListItem::new(file_row(group)),
        Row::Test(test) => ListItem::new(test_row(test, screen.selection().marks().contains(&test.test))),
        Row::Waiting(waiting) => ListItem::new(waiting_row(waiting)),
    });
    let files = screen.model().files.len();
    let selection = screen.selection();
    let only = if selection.failures_only() { " · failures only" } else { "" };
    let title = format!("Tests · {files} files{only}{}{}", selection.sort().title(), filtered(screen));
    let list = List::new(items).block(theme::pane(&title)).highlight_style(theme::SELECTED);
    let selected = chosen.map(|chosen| chosen.saturating_sub(first));
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(selected));
}

/// `▾ users.crud  1✕ 2✓`.
fn file_row(group: &FileGroup) -> Line<'static> {
    let mut totals = Totals::default();
    for test in &group.tests {
        totals.add(test.status);
    }
    let head = Span::styled(format!("▾ {} ", clean(&group.file)), theme::TITLE);
    let waiting = (!group.waiting.is_empty()).then(|| Span::styled(format!("  · {}", group.waiting.len()), theme::DIM));
    Line::from(std::iter::once(head).chain(counts(&totals, false)).chain(waiting).collect::<Vec<_>>())
}

/// `  · placesOrder` while it waits, `  ▸ placesOrder` once it runs.
fn waiting_row(waiting: &Waiting) -> Line<'static> {
    let (mark, style) = if waiting.running { ("▸", theme::INFO) } else { ("·", theme::DIM) };
    Line::from(vec![Span::raw("  "), Span::styled(mark, style), Span::styled(format!(" {}", waiting.label), style)])
}

/// ` · /crud @failed` for the filter line in force, with a cursor while it is typed.
fn filtered(screen: &RunScreen) -> String {
    let filter = screen.selection().filter();
    match screen.filter_typed() {
        Some(typed) => format!(" · /{}▏", clean(typed)),
        None if !filter.is_empty() => format!(" · /{}", clean(filter.text())),
        None => String::new(),
    }
}

/// `  ✕ createsUser ×2  48ms`, `● ` in front once marked.
fn test_row(test: &Finished, marked: bool) -> Line<'static> {
    let (mark, style) = theme::mark(test.status);
    let lead = if marked { Span::styled("● ", theme::INFO) } else { Span::raw("  ") };
    let mut spans = vec![lead, Span::styled(mark, style), Span::raw(format!(" {}", clean(&test.label)))];
    if test.attempts > 1 {
        spans.push(Span::styled(format!(" ×{}", test.attempts), theme::DIM));
    }
    if test.attempts > 0 {
        spans.push(Span::styled(format!("  {}", millis_text(test.duration)), theme::DIM));
    }
    Line::from(spans)
}

/// The latest requests that fit in `height`, newest last, each with its asking pipes' notes.
fn requests_pane(model: &RunModel, height: u16) -> Paragraph<'static> {
    let room = usize::from(height.saturating_sub(2));
    let mut lines: Vec<Line<'static>> = Vec::new();
    for request in model.requests.iter().rev() {
        let asked = request.asked.iter().rev().map(|note| Line::styled(format!("  ↳ {note}"), theme::DIM));
        lines.extend(asked);
        lines.push(request_line(request));
        if lines.len() >= room {
            break;
        }
    }
    lines.truncate(room);
    lines.reverse();
    Paragraph::new(lines).block(theme::pane("Requests"))
}

/// `GET /users  200  0ms  call users#list`.
fn request_line(request: &RequestLine) -> Line<'static> {
    let style = match request.status {
        200..=399 => theme::PASS,
        _ => theme::FAIL,
    };
    Line::from(vec![
        Span::raw(format!("{}  ", request.request)),
        Span::styled(request.status.to_string(), style),
        Span::styled(format!("  {}ms  {}", request.millis, request.by), theme::DIM),
    ])
}

#[cfg(test)]
#[path = "run_view_tests.rs"]
mod tests;
