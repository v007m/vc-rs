//! Draws the Load tab: the status line, the scenarios, the live line with its bars, and the
//! seconds so far or the run's summary.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Sparkline};
use vc_engine::{Listed, LoadEnding, LoadReport};

use crate::history_screen::ReadState;
use crate::history_view::draw_bars;
use crate::hit;
use crate::load_dashboard::{counted, live_kpis, live_notes, report_kpis, report_notes};
use crate::load_screen::{LoadPhase, LoadScreen, Tick};
use crate::theme::{self, clean};

/// The height of the Live pane, borders included: the KPI row, the thresholds and host line,
/// then the rps, p95 and errors bars.
const LIVE_HEIGHT: u16 = 7;

/// Draws `screen` into `area`.
pub fn draw(screen: &LoadScreen, frame: &mut Frame<'_>, area: Rect) {
    let [status, scenarios, live, below] = areas(area);
    frame.render_widget(Paragraph::new(status_line(screen)), status);
    draw_scenarios(screen, frame, scenarios);
    draw_live(screen, frame, live);
    frame.render_widget(below_pane(screen, below.height), below);
}

/// What has been read, or where the run has got to, or why the run asked for did not start,
/// then why the last reload failed when a run is under way or over.
fn status_line(screen: &LoadScreen) -> Line<'static> {
    let mut line = screen.refused().map_or_else(|| phase_line(screen), failed);
    if let ReadState::Failed(reason) = screen.reading()
        && !matches!(screen.phase(), LoadPhase::Idle)
    {
        line.push_span(Span::styled("  reload failed: ", theme::FAIL));
        line.push_span(Span::raw(reason.clone()));
    }
    line
}

/// What has been read, or where the run has got to.
fn phase_line(screen: &LoadScreen) -> Line<'static> {
    match (screen.reading(), screen.phase()) {
        (_, LoadPhase::Failed(reason)) | (ReadState::Failed(reason), LoadPhase::Idle) => failed(reason),
        (ReadState::Unread | ReadState::Reading, LoadPhase::Idle) => {
            Line::styled("reading the scenarios…", theme::INFO)
        }
        (_, LoadPhase::Idle) => Line::styled(idle(screen.scenarios()), theme::DIM),
        (_, LoadPhase::Starting(scenario) | LoadPhase::Running(scenario)) => under_way(screen, scenario),
        (_, LoadPhase::Done(report)) => ended(report),
    }
}

/// `error …`.
fn failed(reason: &str) -> Line<'static> {
    Line::from(vec![Span::styled("error ", theme::FAIL), Span::raw(reason.to_owned())])
}

/// `starting users.peak…`, then `running users.peak · 12s · x stops it`, or `stopping` once
/// `x` asked it to stop.
fn under_way(screen: &LoadScreen, scenario: &str) -> Line<'static> {
    let scenario = clean(scenario);
    let second = screen.ticks().back().map_or(0, |tick| tick.second);
    match (matches!(screen.phase(), LoadPhase::Running(_)), screen.stopping()) {
        (false, false) => Line::styled(format!("starting {scenario}…"), theme::INFO),
        (false, true) => Line::styled(format!("stopping {scenario}…"), theme::WARN),
        (true, false) => Line::styled(format!("running {scenario} · {second}s · x stops it"), theme::INFO),
        (true, true) => Line::styled(format!("stopping {scenario} · {second}s"), theme::WARN),
    }
}

/// What `enter` does, or that there is nothing to run.
fn idle(scenarios: &[Listed]) -> String {
    match scenarios.len() {
        0 => "no load scenario in the project: a *.load.yaml file adds one".to_owned(),
        1 => "1 scenario · enter runs it, x stops it".to_owned(),
        count => format!("{count} scenarios · enter runs the chosen one, x stops it"),
    }
}

/// `users.peak finished after 30 s · exit 0 · run #12`.
fn ended(report: &LoadReport) -> Line<'static> {
    let mut spans = vec![
        Span::styled(format!("{} {}", clean(&report.scenario), report.ending.as_str()), ending(report)),
        Span::raw(format!(" after {} s · exit {}", report.seconds, report.exit)),
    ];
    spans.extend(report.run_id.map(|run| Span::styled(format!(" · run #{run}"), theme::DIM)));
    Line::from(spans)
}

/// The colour of how a run ended: within its thresholds, breached or aborted, or stopped short.
const fn ending(report: &LoadReport) -> Style {
    match (report.ending, report.exit) {
        (_, 0) => theme::PASS,
        (LoadEnding::Aborted, _) | (_, 3) => theme::FAIL,
        _ => theme::WARN,
    }
}

/// The status line, the Scenarios list, the dashboard and what is below it, of the tab drawn in
/// `area`.
fn areas(area: Rect) -> [Rect; 4] {
    let [status, body] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    let [scenarios, right] = Layout::horizontal([Constraint::Percentage(25), Constraint::Fill(1)]).areas(body);
    let [live, below] = Layout::vertical([Constraint::Length(LIVE_HEIGHT), Constraint::Fill(1)]).areas(right);
    [status, scenarios, live, below]
}

/// The position of the scenario at `at`, the tab drawn in `area`.
pub fn scenario_at(screen: &LoadScreen, area: Rect, at: Position) -> Option<usize> {
    let [_, scenarios, ..] = areas(area);
    let listed = screen.scenarios().len();
    hit::list_row(scenarios, at, ((listed > 0).then_some(screen.cursor()), 0)).filter(|row| *row < listed)
}

fn draw_scenarios(screen: &LoadScreen, frame: &mut Frame<'_>, area: Rect) {
    let items = screen.scenarios().iter().map(|scenario| {
        let name = scenario.name.as_deref().map(|name| Span::styled(format!("  {}", clean(name)), theme::DIM));
        ListItem::new(Line::from(std::iter::once(Span::raw(clean(&scenario.id))).chain(name).collect::<Vec<_>>()))
    });
    let stale = matches!(screen.reading(), ReadState::Failed(_)) && !screen.scenarios().is_empty();
    let title = if stale { "Scenarios (stale)" } else { "Scenarios" };
    let list = List::new(items).block(theme::pane(title)).highlight_style(theme::SELECTED).highlight_symbol("▸ ");
    let chosen = (!screen.scenarios().is_empty()).then_some(screen.cursor());
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(chosen));
}

/// The dashboard (D1623): the KPI row and the thresholds line of the newest second, or of the
/// whole run once it is over, then the rps, p95 and errors of each second kept.
fn draw_live(screen: &LoadScreen, frame: &mut Frame<'_>, area: Rect) {
    let block = theme::pane("Live");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [kpis, notes, rps, p95, errors] = Layout::vertical([Constraint::Length(1); 5]).areas(inner);
    let (top, under) = match (screen.phase(), screen.ticks().back()) {
        (LoadPhase::Done(report), _) => (report_kpis(report), report_notes(report)),
        (_, Some(tick)) => (live_kpis(tick), live_notes(tick)),
        (_, None) => (Line::styled("a run's figures show here each second", theme::DIM), Line::default()),
    };
    frame.render_widget(Paragraph::new(top), kpis);
    frame.render_widget(Paragraph::new(under), notes);
    let series = |of: fn(&Tick) -> u64| screen.ticks().iter().map(of).collect::<Vec<u64>>();
    let slow = series(|tick| u64::try_from(tick.latencies[1]).unwrap_or(u64::MAX));
    draw_bars(frame, rps, ("rps", Sparkline::default().data(series(|tick| tick.rps)).style(theme::INFO)));
    draw_bars(frame, p95, ("p95 ms", Sparkline::default().data(slow).style(theme::WARN)));
    draw_bars(frame, errors, ("errors", Sparkline::default().data(series(|tick| tick.errors)).style(theme::FAIL)));
}

/// `   12s  50 users  412 rps  p50 31 ms  p95 88 ms  p99 140 ms  0 errors  breaching: p95`.
fn tick_line(tick: &Tick) -> Line<'static> {
    let [p50, p95, p99] = tick.latencies;
    let mut spans = vec![
        Span::styled(format!("{:>5}s", tick.second), theme::DIM),
        Span::raw(format!("  {}  {} rps  ", counted(u64::from(tick.users), "user"), tick.rps)),
        Span::styled(format!("p50 {p50} ms  p95 {p95} ms  p99 {p99} ms  "), theme::INFO),
        Span::styled(counted(tick.errors, "error"), if tick.errors == 0 { theme::DIM } else { theme::FAIL }),
    ];
    if !tick.breaching.is_empty() {
        spans.push(Span::styled(format!("  breaching: {}", tick.breaching.join(", ")), theme::WARN));
    }
    Line::from(spans)
}

/// The run's summary once it is over; until then the seconds kept, newest first.
fn below_pane(screen: &LoadScreen, height: u16) -> Paragraph<'static> {
    if let LoadPhase::Done(report) = screen.phase() {
        let lines: Vec<Line<'static>> = report.text().lines().map(|line| Line::raw(clean(line))).collect();
        return Paragraph::new(lines).block(theme::pane("Summary"));
    }
    let shown = usize::from(height.saturating_sub(2));
    let lines: Vec<Line<'static>> = screen.ticks().iter().rev().take(shown).map(tick_line).collect();
    Paragraph::new(lines).block(theme::pane("Seconds"))
}
