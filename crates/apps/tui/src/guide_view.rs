//! How the guide draws (`vc guide`, D985): the lesson on the left, the file the step is about on
//! the right with the lines changed since the step began marked, a result line saying what is
//! still to do, and the keys or the `:` line at the bottom.

use std::collections::BTreeSet;

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use crate::guide_check::Verdict;
use crate::guide_screen::{Mode, Tutor};
use crate::theme;

/// The keys the footer names, in order.
const KEYS: [(&str, &str); 8] = [
    ("e", "edit"),
    (":", "command"),
    ("h", "hint"),
    ("s", "answer"),
    ("n", "skip"),
    ("l", "lessons"),
    ("?", "help"),
    ("q", "quit"),
];

/// What the help says each key does.
const HELP: [(&str, &str); 9] = [
    ("e", "open the step's file in $VISUAL or $EDITOR"),
    (":", "run a vc command, such as :run or :check"),
    ("h", "show or hide the hint"),
    ("s", "show the answer; again, write it"),
    ("n", "skip to the next step"),
    ("enter", "go on once the step is done"),
    ("l", "choose a lesson"),
    ("esc", "hide the output, answer and hint"),
    ("q", "quit; the guide resumes here"),
];

/// Lines shown above the step's line in the preview, so it is not at the very top.
const CONTEXT: u16 = 3;

/// Draws `tutor` over the whole frame.
pub fn draw(tutor: &Tutor, frame: &mut Frame<'_>) {
    let area = frame.area();
    frame.render_widget(Paragraph::new("").style(theme::BASE), area);
    let [header, body, result, footer] = rows(area);
    let [left, right] = columns(body);
    frame.render_widget(Paragraph::new(header_line(tutor)), header);
    frame.render_widget(lesson_pane(tutor), left);
    draw_right(tutor, frame, right);
    frame.render_widget(Paragraph::new(result_line(tutor)), result);
    frame.render_widget(Paragraph::new(footer_line(tutor)), footer);
    match tutor.mode() {
        Mode::Help => draw_box(frame, body, help_box()),
        Mode::Lessons(cursor) => draw_box(frame, body, lessons_box(tutor, *cursor)),
        Mode::Steps | Mode::Command(_) => {}
    }
}

/// The header, body, result and footer rows of `area`.
fn rows(area: Rect) -> [Rect; 4] {
    Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1), Constraint::Length(1)])
        .areas(area)
}

/// The lesson and file panes of the body.
fn columns(body: Rect) -> [Rect; 2] {
    Layout::horizontal([Constraint::Percentage(45), Constraint::Fill(1)]).areas(body)
}

/// The cells of the right pane's title that name the step's file, and that file, for the link
/// a terminal can open (D985); `None` while the pane shows output or an answer, while a box is
/// over it, or when the title does not fit.
pub fn file_title(tutor: &Tutor, area: Rect) -> Option<(Rect, String)> {
    let step = tutor.step().filter(|_| matches!(tutor.mode(), Mode::Steps | Mode::Command(_)))?;
    if tutor.output().is_some() || (tutor.answer() && !step.answer.is_empty()) {
        return None;
    }
    let [_, body, _, _] = rows(area);
    let [_, right] = columns(body);
    let width = u16::try_from(step.file.chars().count()).ok()?;
    let fits = width.saturating_add(4) <= right.width;
    fits.then(|| (Rect::new(right.x + 2, right.y, width, 1), step.file.clone()))
}

/// `◆ vibranium guide  lesson 1/3 · Your first test  step 2/4`.
fn header_line(tutor: &Tutor) -> Line<'static> {
    let Some(lesson) = tutor.lesson() else { return Line::from(Span::styled("◆ vibranium guide", theme::TITLE)) };
    let step = tutor.progress().map_or(0, |progress| progress.step()) + 1;
    Line::from(vec![
        Span::styled("◆ vibranium guide", theme::TITLE),
        Span::styled(format!("  lesson {}/{} · ", lesson.number(), tutor.lessons().len()), theme::DIM),
        Span::raw(theme::clean(lesson.title())),
        Span::styled(format!("  step {step}/{}", lesson.step_count()), theme::DIM),
    ])
}

/// The lesson's introduction, the step and, when shown, its hint.
fn lesson_pane(tutor: &Tutor) -> Paragraph<'static> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    let intro = tutor.lesson().map(|lesson| lesson.text().to_owned()).unwrap_or_default();
    lines.extend(reflow(&intro).into_iter().map(|line| Line::styled(theme::clean(&line), theme::DIM)));
    lines.push(Line::raw(""));
    let step = tutor.step();
    lines.extend(step.into_iter().flat_map(|step| reflow(&step.text)).map(|line| Line::raw(theme::clean(&line))));
    if let Some(hint) = step.and_then(|step| step.hint.as_deref()).filter(|_| tutor.hint()) {
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!("hint: {}", theme::clean(hint)), theme::WARN));
    }
    Paragraph::new(lines).wrap(Wrap { trim: false }).block(theme::pane("Lesson"))
}

/// `text` with each prose paragraph on one line, for the pane to wrap at its own width; blank
/// lines and indented (code) lines stay as they are.
fn reflow(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut joining = false;
    for line in text.lines() {
        let prose = !line.trim().is_empty() && !line.starts_with(char::is_whitespace);
        if joining
            && prose
            && let Some(last) = out.last_mut()
        {
            last.push(' ');
            last.push_str(line);
        } else {
            out.push(line.to_owned());
        }
        joining = prose;
    }
    out
}

/// The last command's output, else the answer when shown, else the step's file.
fn draw_right(tutor: &Tutor, frame: &mut Frame<'_>, area: Rect) {
    let Some(step) = tutor.step() else { return };
    if let Some((command, output)) = tutor.output() {
        let lines: Vec<Line<'static>> = output.lines().map(|line| Line::raw(theme::clean(line))).collect();
        let pane = Paragraph::new(lines).wrap(Wrap { trim: false }).block(theme::pane(&format!("vc {command}")));
        frame.render_widget(pane, area);
        return;
    }
    let answer = step.answer.iter().find(|(path, _)| *path == step.file).or_else(|| step.answer.first());
    let (title, text, marked) = match answer.filter(|_| tutor.answer()) {
        Some((path, text)) => (format!("answer · {path} · s writes it"), Some(text.as_str()), None),
        None => (step.file.clone(), tutor.seen().files.get(&step.file).map(String::as_str), tutor.baseline()),
    };
    let lines = numbered(text, marked);
    let scroll = step.line.and_then(|line| u16::try_from(line).ok()).map_or(0, |line| line.saturating_sub(CONTEXT));
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)).block(theme::pane(&title)), area);
}

/// `text` with line numbers, each line not in `baseline` marked `+`; a note when there is none.
fn numbered(text: Option<&str>, baseline: Option<&str>) -> Vec<Line<'static>> {
    let Some(text) = text else { return vec![Line::styled("not written yet", theme::DIM)] };
    let before: BTreeSet<&str> = baseline.map(|baseline| baseline.lines().collect()).unwrap_or_default();
    text.lines()
        .enumerate()
        .map(|(at, line)| {
            let changed = baseline.is_some() && !before.contains(line);
            let mark = if changed { Span::styled("+", theme::PASS) } else { Span::raw(" ") };
            Line::from(vec![mark, Span::styled(format!("{:>3} ", at + 1), theme::DIM), Span::raw(theme::clean(line))])
        })
        .collect()
}

/// What is still to do, or that the step is done and what enter does now.
fn result_line(tutor: &Tutor) -> Line<'static> {
    if tutor.finished() {
        return Line::styled("✓ you finished the guide · q quits · vc init starts a project of your own", theme::PASS);
    }
    if tutor.passed() {
        let next = if !tutor.last_step() {
            "enter for the next step"
        } else if tutor.lesson().is_some_and(|lesson| lesson.number() < tutor.lessons().len()) {
            "lesson done · enter for the next lesson"
        } else {
            "every lesson done · enter to finish"
        };
        return Line::styled(format!("✓ done · {next}"), theme::PASS);
    }
    if let Some(message) = tutor.message() {
        return Line::styled(theme::first_line(message), theme::WARN);
    }
    let running = if tutor.running() { "running… · " } else { "" };
    match tutor.verdict() {
        Verdict::Waiting(why) => Line::styled(format!("{running}{}", theme::first_line(why)), theme::DIM),
        Verdict::Passed => Line::raw(running.to_owned()),
    }
}

/// The `:` line while it is typed, else the keys.
fn footer_line(tutor: &Tutor) -> Line<'static> {
    if let Mode::Command(input) = tutor.mode() {
        return Line::from(vec![
            Span::styled(":", theme::TITLE),
            Span::raw(theme::clean(input.text())),
            Span::raw("█"),
        ]);
    }
    let spans = KEYS.iter().flat_map(|(key, label)| {
        [Span::raw(" "), Span::styled(format!(" {key} "), theme::KEY), Span::styled(format!(" {label}"), theme::DIM)]
    });
    Line::from(spans.collect::<Vec<_>>())
}

/// A titled box of lines, drawn centred over the body.
struct Boxed {
    title: &'static str,
    lines: Vec<Line<'static>>,
}

/// `boxed`, centred over `area`.
fn draw_box(frame: &mut Frame<'_>, area: Rect, boxed: Boxed) {
    let height = u16::try_from(boxed.lines.len()).unwrap_or(u16::MAX).saturating_add(2);
    let [row] = Layout::vertical([Constraint::Length(height)]).flex(Flex::Center).areas(area);
    let [shown] = Layout::horizontal([Constraint::Length(56)]).flex(Flex::Center).areas(row);
    frame.render_widget(Clear, shown);
    frame.render_widget(Paragraph::new(boxed.lines).block(theme::pane(boxed.title)).style(theme::BASE), shown);
}

/// What each key does.
fn help_box() -> Boxed {
    let lines = HELP
        .iter()
        .map(|(key, does)| Line::from(vec![Span::styled(format!("{key:<7}"), theme::TITLE), Span::raw(*does)]))
        .collect();
    Boxed { title: "Help", lines }
}

/// The lessons, the cursor on one.
fn lessons_box(tutor: &Tutor, cursor: usize) -> Boxed {
    let lines = tutor
        .lessons()
        .iter()
        .enumerate()
        .map(|(at, lesson)| {
            let style = if at == cursor { theme::SELECTED } else { theme::BASE };
            let text =
                format!(" {}. {} · {} steps", lesson.number(), theme::clean(lesson.title()), lesson.step_count());
            Line::styled(text, style)
        })
        .chain([Line::raw(""), Line::styled(" ↑↓ move · enter begins it · esc closes", theme::DIM)])
        .collect();
    Boxed { title: "Lessons", lines }
}

#[cfg(test)]
#[path = "guide_view_tests.rs"]
mod tests;
