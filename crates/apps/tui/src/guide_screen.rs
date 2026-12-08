//! The guide's tutor (`vc guide`, D985): where the learner is, what the guide last saw of the
//! project, and what each key does. It is a pure state machine like [`crate::Tui`]: a key
//! gives back a [`GuideAsk`] for the terminal loop to carry out, and what that finds comes back
//! as a [`GuideUpdate`].

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::guide_check::{Seen, StepView, Verdict, judge_all};
use crate::guide_command::{Typed as Line, typed};
use crate::guide_files::Progress;
use crate::guide_lesson::{Files, Lesson, Step};
use crate::input::{Input, Typed};

/// Work a key asks for that needs the terminal, the engine or the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuideAsk {
    /// Open this file of the project in the learner's editor, at this line when known.
    Edit {
        /// Its path, relative to the project root.
        path: String,
        /// The line to open at, from 1.
        line: Option<u32>,
    },
    /// Run `vc` with these words and send back what it printed.
    Command(Vec<String>),
    /// Write these files, backing up those they replace, and look again.
    Write(Files),
    /// Begin this step: write its files, save the progress and look again.
    Begin(Progress),
}

/// What the terminal loop found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuideUpdate {
    /// What a look at the project saw.
    Seen(Seen),
    /// A command finished: its words, what it printed and its exit code.
    Ran {
        /// The words after `vc`.
        words: Vec<String>,
        /// Its standard output, then its standard error.
        output: String,
        /// Its exit code; `None` when a signal ended it.
        code: Option<i32>,
    },
    /// Something the learner should know went wrong, such as an editor that would not start.
    Failed(String),
}

/// What the keys go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The step: each key is one of the guide's.
    Steps,
    /// The `:` line, being typed.
    Command(Input),
    /// The help, until a key closes it.
    Help,
    /// The list of lessons, the cursor on one.
    Lessons(usize),
}

/// The guide's state.
#[derive(Clone, Debug)]
pub struct Tutor {
    lessons: Vec<Lesson>,
    lesson: usize,
    step: usize,
    seen: Seen,
    commands: Vec<Vec<String>>,
    baseline: Option<String>,
    mode: Mode,
    shown: Shown,
    output: Option<(String, String)>,
    message: Option<String>,
    verdict: Verdict,
    stage: Stage,
    running: bool,
    quit: bool,
}

/// What is shown beside the step.
#[derive(Clone, Copy, Debug, Default)]
struct Shown {
    hint: bool,
    answer: bool,
}

/// How far the learner is with the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Its checks have not all held yet.
    Working,
    /// Its checks held; it stays done until another step begins.
    Passed,
    /// The last step of the last lesson is done and the learner moved past it.
    Finished,
}

impl Tutor {
    /// The tutor over `lessons`, at `progress`, or the first step when it names none of them.
    pub fn new(lessons: Vec<Lesson>, progress: &Progress) -> Self {
        let lesson = lessons.iter().position(|lesson| lesson.id() == progress.lesson()).unwrap_or(0);
        let step = if lessons.get(lesson).is_some_and(|found| progress.step() < found.step_count()) {
            progress.step()
        } else {
            0
        };
        Self {
            lessons,
            lesson,
            step,
            seen: Seen::default(),
            commands: Vec::new(),
            baseline: None,
            mode: Mode::Steps,
            shown: Shown::default(),
            output: None,
            message: None,
            verdict: Verdict::Waiting("checking…".to_owned()),
            stage: Stage::Working,
            running: false,
            quit: false,
        }
    }

    /// The lesson shown.
    pub fn lesson(&self) -> Option<&Lesson> {
        self.lessons.get(self.lesson)
    }

    /// Every lesson, in order.
    pub fn lessons(&self) -> &[Lesson] {
        &self.lessons
    }

    /// The step shown.
    pub fn step(&self) -> Option<&Step> {
        self.lesson().and_then(|lesson| lesson.steps().get(self.step))
    }

    /// What the guide last saw.
    pub const fn seen(&self) -> &Seen {
        &self.seen
    }

    /// The step's file as it was when the step began, once seen.
    pub fn baseline(&self) -> Option<&str> {
        self.baseline.as_deref()
    }

    /// What the keys go to.
    pub const fn mode(&self) -> &Mode {
        &self.mode
    }

    /// Whether the hint is shown.
    pub const fn hint(&self) -> bool {
        self.shown.hint
    }

    /// Whether the answer is shown.
    pub const fn answer(&self) -> bool {
        self.shown.answer
    }

    /// The last command's words, joined, and what it printed, until a key clears it.
    pub fn output(&self) -> Option<(&str, &str)> {
        self.output.as_ref().map(|(command, text)| (command.as_str(), text.as_str()))
    }

    /// A note for the learner, such as why a command was refused.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// What the step's checks say.
    pub const fn verdict(&self) -> &Verdict {
        &self.verdict
    }

    /// Whether the step is done; it stays done until another step begins.
    pub fn passed(&self) -> bool {
        self.stage != Stage::Working
    }

    /// Whether the last step of the last lesson is done and the learner moved past it.
    pub fn finished(&self) -> bool {
        self.stage == Stage::Finished
    }

    /// Whether the last step of its lesson is shown.
    pub fn last_step(&self) -> bool {
        self.lesson().is_some_and(|lesson| self.step + 1 >= lesson.step_count())
    }

    /// Whether a command is running.
    pub const fn running(&self) -> bool {
        self.running
    }

    /// Whether a key asked to quit.
    pub const fn quitting(&self) -> bool {
        self.quit
    }

    /// Where the guide is, as the progress saves it.
    pub fn progress(&self) -> Option<Progress> {
        self.lesson().map(|lesson| Progress::at(lesson, self.step))
    }

    /// Applies `key` and says what it asks for.
    pub fn press(&mut self, key: KeyEvent) -> Option<GuideAsk> {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit = true;
            return None;
        }
        match self.mode.clone() {
            Mode::Steps => self.press_step(key.code),
            Mode::Command(input) => self.press_command(input, key),
            Mode::Help => {
                self.mode = Mode::Steps;
                None
            }
            Mode::Lessons(cursor) => self.press_lessons(cursor, key.code),
        }
    }

    /// Takes what the terminal loop found.
    pub fn update(&mut self, update: GuideUpdate) {
        match update {
            GuideUpdate::Seen(seen) => {
                if self.baseline.is_none() {
                    let file = self.step().map(|step| step.file.as_str()).unwrap_or_default();
                    self.baseline = Some(seen.files.get(file).cloned().unwrap_or_default());
                }
                self.seen = seen;
            }
            GuideUpdate::Ran { words, output, code } => {
                self.running = false;
                let failed = code.filter(|code| *code != 0).map_or(String::new(), |code| format!("exit {code}\n"));
                self.output = Some((words.join(" "), format!("{failed}{output}")));
            }
            GuideUpdate::Failed(why) => self.message = Some(why),
        }
        self.judge();
    }

    /// A key on the step.
    fn press_step(&mut self, code: KeyCode) -> Option<GuideAsk> {
        let showing = self.output.take().is_some();
        self.message = None;
        match code {
            KeyCode::Char('e') => self.step().map(|step| GuideAsk::Edit { path: step.file.clone(), line: step.line }),
            KeyCode::Char(':') => {
                self.mode = Mode::Command(Input::default());
                None
            }
            KeyCode::Char('s') => self.show_answer(),
            KeyCode::Char('n') => self.next(),
            KeyCode::Enter if self.passed() => self.next(),
            KeyCode::Esc => {
                if !showing {
                    self.shown = Shown::default();
                }
                None
            }
            other => self.toggle(other),
        }
    }

    /// The keys that only change what is shown.
    fn toggle(&mut self, code: KeyCode) -> Option<GuideAsk> {
        match code {
            KeyCode::Char('h') => self.shown.hint = !self.shown.hint,
            KeyCode::Char('l') => self.mode = Mode::Lessons(self.lesson),
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Char('q') => self.quit = true,
            _ => {}
        }
        None
    }

    /// `s`: shows the answer, and once it is shown, writes it.
    fn show_answer(&mut self) -> Option<GuideAsk> {
        let answer = self.step().map(|step| step.answer.clone()).unwrap_or_default();
        if answer.is_empty() {
            self.message = Some("this step writes no file: do as it says".to_owned());
            return None;
        }
        if !self.shown.answer {
            self.shown.answer = true;
            return None;
        }
        self.shown.answer = false;
        self.message = Some("wrote the answer; what it replaced is in .vibranium/guide/backup".to_owned());
        Some(GuideAsk::Write(answer))
    }

    /// A key on the `:` line.
    fn press_command(&mut self, mut input: Input, key: KeyEvent) -> Option<GuideAsk> {
        match input.press(key) {
            Typed::Editing => {
                self.mode = Mode::Command(input);
                return None;
            }
            Typed::Dropped => {
                self.mode = Mode::Steps;
                return None;
            }
            Typed::Done => self.mode = Mode::Steps,
        }
        match typed(input.text()) {
            Line::Refused(why) => self.message = Some(why),
            Line::Run(_) if self.running => self.message = Some("a command is running; wait for it".to_owned()),
            Line::Run(words) => {
                self.running = true;
                self.commands.push(words.clone());
                self.judge();
                return Some(GuideAsk::Command(words));
            }
        }
        None
    }

    /// A key on the list of lessons.
    fn press_lessons(&mut self, cursor: usize, code: KeyCode) -> Option<GuideAsk> {
        let last = self.lessons.len().saturating_sub(1);
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.mode = Mode::Lessons(cursor.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => self.mode = Mode::Lessons(cursor.saturating_add(1).min(last)),
            KeyCode::Enter => {
                self.mode = Mode::Steps;
                return self.begin(cursor, 0);
            }
            KeyCode::Esc | KeyCode::Char('q' | 'l') => self.mode = Mode::Steps,
            _ => {}
        }
        None
    }

    /// The step after this one, the next lesson's first after a lesson's last; past the last
    /// lesson, the guide is finished.
    fn next(&mut self) -> Option<GuideAsk> {
        if !self.last_step() {
            return self.begin(self.lesson, self.step + 1);
        }
        if self.lesson + 1 < self.lessons.len() {
            return self.begin(self.lesson + 1, 0);
        }
        if self.passed() {
            self.stage = Stage::Finished;
        } else {
            self.message = Some("this is the last step: finish it, or press l for the lessons".to_owned());
        }
        None
    }

    /// Moves to step `step` of lesson `lesson`, forgetting what was seen of the last one.
    fn begin(&mut self, lesson: usize, step: usize) -> Option<GuideAsk> {
        let found = self.lessons.get(lesson)?;
        let progress = Progress::at(found, step);
        self.lesson = lesson;
        self.step = step;
        self.seen = Seen::default();
        self.commands.clear();
        self.baseline = None;
        self.shown = Shown::default();
        self.stage = Stage::Working;
        self.judge();
        Some(GuideAsk::Begin(progress))
    }

    /// Judges the step again; once it passes, it stays passed.
    fn judge(&mut self) {
        let checks = self.step().map(|step| step.checks.as_slice()).unwrap_or_default();
        self.verdict = judge_all(checks, &StepView { seen: &self.seen, commands: &self.commands });
        if self.stage == Stage::Working && self.verdict == Verdict::Passed {
            self.stage = Stage::Passed;
        }
    }
}

#[cfg(test)]
#[path = "guide_screen_tests.rs"]
mod tests;
