//! Draws the Run tab's Test view (D1566): the chosen test's header (status, ID, place, duration
//! and attempts), the step timeline of its last attempt, its checks, its looped calls'
//! conversations and its summary.

use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use vc_engine::TestStatus;

use crate::run_model::{CheckLine, Finished, SummaryLine};
use crate::step_line::{StepLine, millis_text};
use crate::summary_view::summary_lines;
use crate::theme::{self, clean};
use crate::transcript_view::conversation_lines;

/// The chosen test, its tool rows whole when `open`, and its test's summary once it has one.
pub fn detail_pane(test: Option<&Finished>, summary: Option<&SummaryLine>, open: bool) -> Paragraph<'static> {
    let Some(test) = test else {
        return Paragraph::new(Span::styled("Choose a test with ↑↓.", theme::DIM)).block(theme::pane("Test"));
    };
    let mut lines = header(test);
    if !test.steps.is_empty() {
        lines.push(Line::default());
        lines.extend(test.steps.iter().map(step_line));
    }
    if !test.checks.is_empty() {
        lines.push(Line::default());
    }
    lines.extend(test.checks.iter().flat_map(check_lines));
    for conversation in &test.conversations {
        lines.push(Line::default());
        lines.extend(conversation_lines(conversation, open));
    }
    if let Some(summary) = summary {
        lines.push(Line::default());
        lines.extend(summary_lines(summary));
    }
    Paragraph::new(lines).block(theme::pane(&clean(&test.label))).wrap(Wrap { trim: false })
}

/// `✕ users.crud#createsUser`, then `services/users/crud.test.yaml:6 · 48ms · 2 attempts`, then
/// why it ended so.
fn header(test: &Finished) -> Vec<Line<'static>> {
    let (mark, style) = theme::mark(test.status);
    let mut lines = vec![Line::from(vec![Span::styled(format!("{mark} "), style), Span::raw(clean(&test.test))])];
    let mut place: Vec<String> = test.location.iter().map(|at| clean(at)).collect();
    if test.attempts > 0 {
        place.push(millis_text(test.duration));
    }
    if test.attempts > 1 {
        place.push(format!("{} attempts", test.attempts));
    }
    if !place.is_empty() {
        lines.push(Line::styled(place.join(" · "), theme::DIM));
    }
    let reason_style = if test.status == TestStatus::Skipped { theme::DIM } else { theme::FAIL };
    lines.extend(test.reason.clone().map(|reason| Line::styled(reason, reason_style)));
    lines
}

/// `✓ call users#create  POST /users  201  16ms`, `▸` while it runs.
fn step_line(step: &StepLine) -> Line<'static> {
    let (mark, style) = match step.failed {
        None => ("▸", theme::INFO),
        Some(false) => ("✓", theme::PASS),
        Some(true) => ("✕", theme::FAIL),
    };
    let mut spans = vec![Span::styled(format!("{mark} "), style), Span::raw(step.name.clone())];
    if let Some(request) = &step.request {
        spans.push(Span::raw(format!("  {request}")));
    }
    if let Some(status) = step.status {
        let code = if (200..400).contains(&status) { theme::PASS } else { theme::FAIL };
        spans.push(Span::styled(format!("  {status}"), code));
    }
    if let Some(millis) = step.millis {
        spans.push(Span::styled(format!("  {millis}ms"), theme::DIM));
    }
    Line::from(spans)
}

/// `✕ status :5`, or `✓ scores.citesPolicy 0.82 :9` with a score's value (`? … unknown` in the
/// warning colour, D1247), then why it failed, or a judge's critique when it held (D1249).
pub fn check_lines(check: &CheckLine) -> Vec<Line<'static>> {
    let (mark, style) = match (check.unknown, check.passed) {
        (true, _) => ("?", theme::WARN),
        (false, true) => ("✓", theme::PASS),
        (false, false) => ("✕", theme::FAIL),
    };
    let line = check.line.map(|line| format!(" :{line}")).unwrap_or_default();
    let score = check.score.as_ref().map(|score| format!(" {score}")).unwrap_or_default();
    let head = Line::from(vec![
        Span::styled(format!("{mark} "), style),
        Span::raw(check.label.clone()),
        Span::styled(score, if check.unknown { theme::WARN } else { theme::DIM }),
        Span::styled(line, theme::DIM),
    ]);
    let why = check.detail.clone().map(|detail| Line::styled(format!("    {detail}"), theme::FAIL));
    let critique = check.critique.clone().map(|critique| Line::styled(format!("    {critique}"), theme::DIM));
    std::iter::once(head).chain(why).chain(critique).collect()
}
