//! Draws the Run tab's Exchange view (D1567): a step's last exchange, its request and response
//! with their headers and bodies, the time of each phase as a bar, the stream's messages and
//! the asking pipes' notes.

use std::time::Duration;

use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::exchange_model::{BODY_BYTES, Body, KeptExchange};
use crate::step_line::millis_text;
use crate::theme;

/// The widest a phase's bar is drawn, for the longest phase.
const BAR: u128 = 30;

/// The exchange's pane, titled with the step's name; or why it is not kept.
pub fn exchange_pane(title: &str, exchange: Option<&KeptExchange>, run: Option<u64>) -> Paragraph<'static> {
    let lines = exchange.map_or_else(|| gone(run), exchange_lines);
    Paragraph::new(lines).block(theme::pane(title)).wrap(Wrap { trim: false })
}

/// `not kept; vc history show 12 has it`, once the run has a number.
fn gone(run: Option<u64>) -> Vec<Line<'static>> {
    let told = run.map_or_else(|| "not kept".to_owned(), |run| format!("not kept; vc history show {run} has it"));
    vec![Line::styled(told, theme::DIM)]
}

/// The exchange's lines, section by section.
pub fn exchange_lines(exchange: &KeptExchange) -> Vec<Line<'static>> {
    let code = if (200..400).contains(&exchange.status) { theme::PASS } else { theme::FAIL };
    let reused = if exchange.reused { " · reused connection" } else { "" };
    let mut lines = vec![Line::from(vec![
        Span::raw(exchange.request.clone()),
        Span::styled(format!("  {}", exchange.status), code),
        Span::styled(format!("  {}{reused}", millis_text(exchange.total)), theme::DIM),
    ])];
    lines.extend(section("Request", &exchange.request_headers, &exchange.request_body));
    lines.extend(section("Response", &exchange.response_headers, &exchange.response_body));
    lines.extend([Line::default(), Line::styled("Timing", theme::TITLE)]);
    lines.extend(timing_lines(&exchange.phases));
    lines.extend(titled("Stream", &exchange.messages));
    lines.extend(titled("Asked", &exchange.asked));
    lines
}

/// A request's or response's heading, its headers dimmed, then its body.
fn section(title: &str, headers: &[String], body: &Body) -> Vec<Line<'static>> {
    let mut lines = vec![Line::default(), Line::styled(title.to_owned(), theme::TITLE)];
    lines.extend(headers.iter().map(|header| Line::styled(format!("  {header}"), theme::DIM)));
    if body.lines.is_empty() {
        return lines;
    }
    lines.push(Line::default());
    lines.extend(body.lines.iter().map(|line| Line::raw(format!("  {line}"))));
    if body.cut {
        let told = format!("  … cut at {} KiB of {} KiB", BODY_BYTES / 1024, body.size.div_ceil(1024));
        lines.push(Line::styled(told, theme::DIM));
    }
    lines
}

/// A heading and its lines, when there are any.
fn titled(title: &str, items: &[String]) -> Vec<Line<'static>> {
    if items.is_empty() {
        return Vec::new();
    }
    let head = [Line::default(), Line::styled(title.to_owned(), theme::TITLE)];
    head.into_iter().chain(items.iter().map(|item| Line::raw(format!("  {item}")))).collect()
}

/// `  connect     ████████ 12ms` for each phase, the bars scaled to the longest; `–` for one
/// not spent.
fn timing_lines(phases: &[(&'static str, Option<Duration>)]) -> Vec<Line<'static>> {
    let longest = phases.iter().filter_map(|(_, spent)| *spent).max().unwrap_or_default().as_micros().max(1);
    let line = |(label, spent): &(&'static str, Option<Duration>)| {
        let Some(spent) = spent else { return Line::styled(format!("  {label:<11} –"), theme::DIM) };
        let width = usize::try_from(spent.as_micros() * BAR / longest).unwrap_or_default().max(1);
        Line::from(vec![
            Span::styled(format!("  {label:<11} "), theme::DIM),
            Span::styled("█".repeat(width), theme::INFO),
            Span::styled(format!(" {}", millis_text(*spent)), theme::DIM),
        ])
    };
    phases.iter().map(line).collect()
}

#[cfg(test)]
#[path = "exchange_view_tests.rs"]
mod tests;
