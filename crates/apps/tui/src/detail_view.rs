//! Draws the Run tab's Test view (D1566): the chosen test's header (status, ID, place, duration
//! and attempts), the step timeline of its last attempt, its checks, its looped calls'
//! conversations and its summary.

use std::collections::HashMap;

use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use vc_engine::TestStatus;

use crate::diff_view::diff_lines;
use crate::excerpt::excerpt;
use crate::grid_view::Fit;
use crate::run_model::{CheckLine, Finished, SummaryLine};
use crate::step_line::{StepLine, millis_text};
use crate::summary_view::summary_lines;
use crate::theme::{self, clean};
use crate::transcript_view::conversation_lines;

/// How the chosen test is shown: its tool rows whole or cut, its diffs open or folded, and the
/// files read for its excerpts.
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    /// Whether Enter opened each tool row of a conversation whole (D1384).
    pub tools_open: bool,
    /// Whether `d` folded the failed checks' diffs.
    pub diffs_folded: bool,
    /// The files read for the excerpts, by path; `None` while read or when they could not be.
    pub sources: &'a HashMap<String, Option<String>>,
    /// The chosen step, marked, in the Test view.
    pub step: Option<usize>,
    /// Where the summary's grid is drawn (D1589).
    pub grid: Fit,
}

/// The chosen test as `shown`, and its test's summary once it has one.
pub fn detail_pane(test: Option<&Finished>, summary: Option<&SummaryLine>, shown: &Shown<'_>) -> Paragraph<'static> {
    let Some(test) = test else {
        return Paragraph::new(Span::styled("Choose a test with ↑↓.", theme::DIM)).block(theme::pane("Test"));
    };
    let mut lines = header(test);
    if !test.steps.is_empty() {
        lines.push(Line::default());
        lines.extend(test.steps.iter().enumerate().map(|(at, step)| step_line(step, shown.step == Some(at))));
    }
    if !test.checks.is_empty() {
        lines.push(Line::default());
    }
    lines.extend(test.checks.iter().flat_map(|check| check_block(check, shown)));
    for conversation in &test.conversations {
        lines.push(Line::default());
        lines.extend(conversation_lines(conversation, shown.tools_open));
    }
    if let Some(summary) = summary {
        lines.push(Line::default());
        lines.extend(summary_lines(summary, shown.grid));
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

/// `✓ call users#create  POST /users  201  16ms`, `▸` while it runs; highlighted when `chosen`.
fn step_line(step: &StepLine, chosen: bool) -> Line<'static> {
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
    let line = Line::from(spans);
    if chosen { line.style(theme::SELECTED) } else { line }
}

/// A check's lines, then, when it failed, its source excerpt once its file is read and its diff
/// unless folded.
fn check_block(check: &CheckLine, shown: &Shown<'_>) -> Vec<Line<'static>> {
    let mut lines = check_lines(check);
    if check.passed {
        return lines;
    }
    let source = check.at.as_ref().and_then(|at| Some((at, shown.sources.get(&at.path)?.as_deref()?)));
    lines.extend(source.map(|(at, text)| excerpt(text, at)).unwrap_or_default());
    if !shown.diffs_folded {
        lines.extend(check.diff.as_deref().map(diff_lines).unwrap_or_default());
    }
    lines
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
