use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use insta::assert_snapshot;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

use super::{draw, file_title, numbered, reflow};
use crate::guide_check::{Found, Seen};
use crate::guide_files::Progress;
use crate::guide_lesson::lessons;
use crate::guide_screen::{GuideUpdate, Tutor};

/// The text `tutor` draws on a 100 by 24 terminal.
fn screen(tutor: &Tutor) -> String {
    let (width, height) = (100, 24);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(tutor, frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let row = |y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>().trim_end().to_owned();
    (0..height).map(row).collect::<Vec<_>>().join("\n")
}

fn tutor(lesson: usize, step: usize) -> Tutor {
    let lessons = lessons().unwrap();
    let progress = Progress::at(lessons.get(lesson).unwrap(), step);
    Tutor::new(lessons, &progress)
}

fn press(tutor: &mut Tutor, code: KeyCode) {
    tutor.press(KeyEvent::new(code, KeyModifiers::NONE));
}

const CRUD: &str = "services/users/crud.test.yaml";
const BEGUN: &str = "tests:\n  - id: listsSeedUsers\n    name: Lists the seed users\n    call: users#listUsers\n";

/// What the guide sees once the learner added a check to `BEGUN`, with `diagnostics`.
fn edited(diagnostics: Vec<Found>) -> Seen {
    let mut seen = Seen { checked: true, ..Seen::default() };
    seen.files.insert(CRUD.to_owned(), BEGUN.to_owned());
    seen.diagnostics = diagnostics;
    seen
}

#[test]
fn a_step_shows_the_lesson_the_file_with_changed_lines_and_what_is_left() {
    let mut tutor = tutor(0, 1);
    tutor.update(GuideUpdate::Seen(edited(Vec::new())));
    let mut seen = edited(vec![Found {
        code: "V1001".to_owned(),
        message: "a mapping value is not allowed here".to_owned(),
        path: CRUD.to_owned(),
        line: 6,
        error: true,
    }]);
    seen.files.insert(CRUD.to_owned(), format!("{BEGUN}    expect:\n      status 200\n"));
    tutor.update(GuideUpdate::Seen(seen));
    assert_snapshot!("guide_step_waiting", screen(&tutor));
}

#[test]
fn a_passed_step_says_enter_goes_on_and_the_typed_line_shows_in_the_footer() {
    let mut tutor = tutor(0, 1);
    tutor.update(GuideUpdate::Seen(edited(Vec::new())));
    let mut seen = edited(Vec::new());
    seen.files.insert(CRUD.to_owned(), format!("{BEGUN}    expect:\n      status: 200\n"));
    tutor.update(GuideUpdate::Seen(seen));
    press(&mut tutor, KeyCode::Char('h'));
    press(&mut tutor, KeyCode::Char(':'));
    press(&mut tutor, KeyCode::Char('r'));
    press(&mut tutor, KeyCode::Char('u'));
    assert_snapshot!("guide_step_passed", screen(&tutor));
}

#[test]
fn the_answer_the_output_help_and_lessons_each_show_on_top() {
    let mut tutor = tutor(0, 1);
    press(&mut tutor, KeyCode::Char('s'));
    assert_snapshot!("guide_answer", screen(&tutor));
    tutor.update(GuideUpdate::Ran {
        words: vec!["run".to_owned()],
        output: "✓ users.crud#listsSeedUsers  12ms\n1 passed\n".to_owned(),
        code: Some(0),
    });
    assert_snapshot!("guide_output", screen(&tutor));
    press(&mut tutor, KeyCode::Char('?'));
    assert_snapshot!("guide_help", screen(&tutor));
    press(&mut tutor, KeyCode::Esc);
    press(&mut tutor, KeyCode::Char('l'));
    assert_snapshot!("guide_lessons", screen(&tutor));
}

#[test]
fn only_lines_not_there_when_the_step_began_are_marked() {
    let marks = |text, baseline| {
        numbered(Some(text), baseline)
            .iter()
            .map(|line| line.spans.first().unwrap().content.to_string())
            .collect::<String>()
    };
    assert_eq!(marks("a\nb\nc", Some("a\nc\n")), " + ");
    assert_eq!(marks("a\nb", None), "  ", "nothing is marked before the step's file is first seen");
    assert_eq!(numbered(None, None).len(), 1, "a missing file says so");
}

#[test]
fn the_file_title_is_linked_only_while_the_pane_shows_the_steps_file_and_fits() {
    let area = Rect::new(0, 0, 100, 24);
    let mut tutor = tutor(0, 1);
    let (cells, file) = file_title(&tutor, area).unwrap();
    assert_eq!(file, CRUD);
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal.draw(|frame| draw(&tutor, frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let shown: String = cells.positions().map(|at| buffer[at].symbol()).collect();
    assert_eq!(shown, CRUD);
    assert_eq!(file_title(&tutor, Rect::new(0, 0, 40, 24)), None);
    press(&mut tutor, KeyCode::Char('s'));
    assert_eq!(file_title(&tutor, area), None);
    press(&mut tutor, KeyCode::Esc);
    press(&mut tutor, KeyCode::Char('l'));
    assert_eq!(file_title(&tutor, area), None);
}

#[test]
fn prose_paragraphs_join_into_one_line_and_code_and_blank_lines_stay() {
    let text = "Press e to open it. Under the call,\nadd a check:\n\n    expect:\n      status: 200\n\nSave it.\n";
    let joined =
        ["Press e to open it. Under the call, add a check:", "", "    expect:", "      status: 200", "", "Save it."];
    assert_eq!(reflow(text), joined);
}
