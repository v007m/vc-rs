use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{GuideAsk, GuideUpdate, Mode, Tutor};
use crate::guide_check::{RunSeen, Seen, Verdict};
use crate::guide_files::Progress;
use crate::guide_lesson::lessons;

/// The tutor at step `step` (from 0) of lesson `lesson` (from 0).
fn tutor(lesson: usize, step: usize) -> Tutor {
    let lessons = lessons().unwrap();
    let progress = Progress::at(lessons.get(lesson).unwrap(), step);
    Tutor::new(lessons, &progress)
}

fn press(tutor: &mut Tutor, code: KeyCode) -> Option<GuideAsk> {
    tutor.press(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(tutor: &mut Tutor, line: &str) -> Option<GuideAsk> {
    assert_eq!(press(tutor, KeyCode::Char(':')), None);
    for char in line.chars() {
        assert_eq!(press(tutor, KeyCode::Char(char)), None);
    }
    press(tutor, KeyCode::Enter)
}

fn checked() -> Seen {
    Seen { checked: true, ..Seen::default() }
}

fn ran(test: &str, passed: bool) -> Seen {
    let run = RunSeen { id: "4".to_owned(), tests: vec![(test.to_owned(), passed)] };
    Seen { checked: true, runs: vec![run], ..Seen::default() }
}

#[test]
fn a_saved_step_is_where_the_tutor_starts_and_a_stale_one_starts_at_the_first() {
    let at = tutor(1, 2);
    assert_eq!((at.lesson().unwrap().id(), at.progress().unwrap().step()), ("matchers", 2));
    let lessons = lessons().unwrap();
    let beyond = Progress::at(lessons.get(1).unwrap(), 99);
    assert_eq!(Tutor::new(lessons, &beyond).progress().unwrap().step(), 0);
}

#[test]
fn e_opens_the_steps_file_at_its_line() {
    let mut tutor = tutor(0, 1);
    let path = "services/users/crud.test.yaml".to_owned();
    assert_eq!(press(&mut tutor, KeyCode::Char('e')), Some(GuideAsk::Edit { path, line: Some(4) }));
}

#[test]
fn a_typed_command_runs_counts_for_ran_and_shows_its_output() {
    let mut tutor = tutor(0, 0);
    tutor.update(GuideUpdate::Seen(checked()));
    assert_eq!(tutor.verdict(), &Verdict::Waiting("type :check".to_owned()));
    assert_eq!(typed(&mut tutor, "vc check"), Some(GuideAsk::Command(vec!["check".to_owned()])));
    assert!(tutor.running() && tutor.passed(), "typing it is enough for `ran`; the check was clean");
    assert_eq!(typed(&mut tutor, "run"), None);
    assert_eq!(tutor.message(), Some("a command is running; wait for it"));
    tutor.update(GuideUpdate::Ran { words: vec!["check".to_owned()], output: "ok\n".to_owned(), code: Some(1) });
    assert_eq!(tutor.output(), Some(("check", "exit 1\nok\n")));
    assert!(!tutor.running());
    press(&mut tutor, KeyCode::Char('h'));
    assert_eq!((tutor.output(), tutor.hint()), (None, true), "a key clears the output");
}

#[test]
fn a_refused_or_dropped_command_runs_nothing() {
    let mut tutor = tutor(0, 0);
    assert_eq!(typed(&mut tutor, "demo stop"), None);
    assert!(tutor.message().is_some_and(|why| why.contains("takes over the terminal")));
    press(&mut tutor, KeyCode::Char(':'));
    press(&mut tutor, KeyCode::Char('r'));
    assert_eq!(press(&mut tutor, KeyCode::Esc), None);
    assert_eq!(tutor.mode(), &Mode::Steps);
    assert!(!tutor.running());
}

#[test]
fn a_passed_step_stays_passed_and_enter_begins_the_next() {
    let mut tutor = tutor(0, 2);
    assert_eq!(press(&mut tutor, KeyCode::Enter), None, "enter does nothing before the step passes");
    tutor.update(GuideUpdate::Seen(ran("users.crud#listsSeedUsers", true)));
    assert!(tutor.passed());
    tutor.update(GuideUpdate::Seen(ran("users.crud#listsSeedUsers", false)));
    assert!(tutor.passed(), "a later failure does not undo it");
    let lessons = lessons().unwrap();
    let next = Progress::at(lessons.first().unwrap(), 3);
    assert_eq!(press(&mut tutor, KeyCode::Enter), Some(GuideAsk::Begin(next)));
    assert!(!tutor.passed() && *tutor.seen() == Seen::default(), "the next step starts afresh");
}

#[test]
fn the_last_step_of_a_lesson_leads_to_the_next_lesson_and_the_last_one_finishes() {
    let lessons = lessons().unwrap();
    let mut tutor = tutor(0, 3);
    assert_eq!(press(&mut tutor, KeyCode::Char('n')), Some(GuideAsk::Begin(Progress::at(lessons.get(1).unwrap(), 0))));
    let mut last = self::tutor(lessons.len() - 1, 2);
    assert_eq!(press(&mut last, KeyCode::Char('n')), None);
    assert!(!last.finished() && last.message().is_some(), "skipping past the end is refused");
    let load = vec!["load".to_owned(), "smoke".to_owned()];
    assert_eq!(typed(&mut last, "load smoke"), Some(GuideAsk::Command(load.clone())));
    last.update(GuideUpdate::Ran { words: load, output: String::new(), code: Some(0) });
    let file = ("services/users/crud.test.yaml".to_owned(), "name: Ada Lovelace".to_owned());
    last.update(GuideUpdate::Seen(Seen { files: [file].into(), ..checked() }));
    assert_eq!(press(&mut last, KeyCode::Enter), None);
    assert!(last.finished());
}

#[test]
fn s_shows_the_answer_then_writes_it() {
    let mut tutor = tutor(0, 1);
    assert_eq!(press(&mut tutor, KeyCode::Char('s')), None);
    assert!(tutor.answer());
    let Some(GuideAsk::Write(files)) = press(&mut tutor, KeyCode::Char('s')) else { panic!("a second s writes") };
    assert!(files.iter().any(|(_, text)| text.contains("status: 200")));
    let mut no_answer = self::tutor(0, 0);
    assert_eq!(press(&mut no_answer, KeyCode::Char('s')), None);
    assert!(!no_answer.answer() && no_answer.message().is_some());
}

#[test]
fn the_lessons_list_begins_the_chosen_lesson() {
    let mut tutor = tutor(0, 2);
    press(&mut tutor, KeyCode::Char('l'));
    assert_eq!(tutor.mode(), &Mode::Lessons(0));
    let lessons = lessons().unwrap();
    for _ in 0..=lessons.len() {
        press(&mut tutor, KeyCode::Down);
    }
    let last = lessons.len() - 1;
    assert_eq!(tutor.mode(), &Mode::Lessons(last), "the cursor stops at the last lesson");
    assert_eq!(press(&mut tutor, KeyCode::Enter), Some(GuideAsk::Begin(Progress::at(lessons.get(last).unwrap(), 0))));
    assert_eq!(tutor.mode(), &Mode::Steps);
}

#[test]
fn the_baseline_is_the_steps_file_as_first_seen() {
    let mut tutor = tutor(0, 1);
    let mut seen = checked();
    seen.files.insert("services/users/crud.test.yaml".to_owned(), "one\n".to_owned());
    tutor.update(GuideUpdate::Seen(seen.clone()));
    seen.files.insert("services/users/crud.test.yaml".to_owned(), "two\n".to_owned());
    tutor.update(GuideUpdate::Seen(seen));
    assert_eq!(tutor.baseline(), Some("one\n"));
}

#[test]
fn help_closes_on_any_key_and_q_or_ctrl_c_quit() {
    let mut tutor = tutor(0, 0);
    press(&mut tutor, KeyCode::Char('?'));
    assert_eq!(tutor.mode(), &Mode::Help);
    press(&mut tutor, KeyCode::Char('x'));
    assert_eq!(tutor.mode(), &Mode::Steps);
    press(&mut tutor, KeyCode::Char('q'));
    assert!(tutor.quitting());
    let mut typing = self::tutor(0, 0);
    press(&mut typing, KeyCode::Char(':'));
    typing.press(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(typing.quitting());
}
