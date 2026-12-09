//! The guide's step checks (`vc guide`, D986): each is a registry entry, named by a key of a
//! step's `check:` map, that judges what the guide last saw of the project. They are pure, so
//! a test hands them a [`StepView`] and reads the verdict.

use std::collections::BTreeMap;

use crate::guide_yaml::Yaml;

/// A diagnostic `vc check` reported, as a check reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Its code, such as `V2105`.
    pub code: String,
    /// Its message, on one line.
    pub message: String,
    /// The file it points into, relative to the project root.
    pub path: String,
    /// The line it points at, from 1.
    pub line: u32,
    /// Whether it is an error, which fails `vc check`.
    pub error: bool,
}

/// A finished run, as a check reads it: each test instance's ID and whether it passed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunSeen {
    /// The run's number in the history.
    pub id: String,
    /// `(test ID, passed)`, in the run's order; a flaky pass counts as passed.
    pub tests: Vec<(String, bool)>,
}

/// What the guide last saw of the project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Whether a check has finished since the step began: until then the diagnostics are empty.
    pub checked: bool,
    /// The diagnostics of the last check.
    pub diagnostics: Vec<Found>,
    /// The runs that finished since the step began, newest first.
    pub runs: Vec<RunSeen>,
    /// The text of each file the step names, by path; a missing file is left out.
    pub files: BTreeMap<String, String>,
    /// The newest run in the history, of any time, so the guide sees when another one lands.
    pub latest: Option<String>,
}

/// What a step's checks judge: what the guide saw, and the commands typed since the step began.
#[derive(Clone, Copy, Debug)]
pub struct StepView<'a> {
    /// What the guide last saw.
    pub seen: &'a Seen,
    /// Each command typed on the `:` line since the step began, split into words.
    pub commands: &'a [Vec<String>],
}

/// A check's verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The step's goal is met.
    Passed,
    /// Not yet, and what is still to do or what went wrong, on one line.
    Waiting(String),
}

/// A judge: the check's argument and the view, to a verdict.
type Judge = fn(&Yaml, &StepView<'_>) -> Verdict;

/// One kind of check: its name in a lesson, how its argument is read, and its judge.
struct Kind {
    name: &'static str,
    /// Why the argument is not one this check takes; `None` when it is.
    refuses: fn(&Yaml) -> Option<&'static str>,
    judge: Judge,
}

/// Every kind of check (D986).
const KINDS: [Kind; 6] = [
    Kind { name: "cleanCheck", refuses: refuses_true, judge: clean_check },
    Kind { name: "fileHas", refuses: refuses_file_has, judge: file_has },
    Kind { name: "diagnostic", refuses: refuses_text, judge: diagnostic },
    Kind { name: "runPassed", refuses: refuses_text, judge: run_passed },
    Kind { name: "runFailed", refuses: refuses_text, judge: run_failed },
    Kind { name: "ran", refuses: refuses_text, judge: ran },
];

/// One check of a step: its kind and argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    kind: usize,
    argument: Yaml,
}

impl Check {
    /// The check `name` with `argument`, as a step's `check:` map writes it.
    ///
    /// # Errors
    ///
    /// Why it is not one: an unknown name, or an argument the check does not take.
    pub fn new(name: &str, argument: &Yaml) -> Result<Self, String> {
        let Some(kind) = KINDS.iter().position(|kind| kind.name == name) else {
            let known: Vec<&str> = KINDS.iter().map(|kind| kind.name).collect();
            return Err(format!("`{name}` is not a check; the checks are {}", known.join(", ")));
        };
        if let Some(why) = KINDS.get(kind).and_then(|found| (found.refuses)(argument)) {
            return Err(format!("`{name}` {why}"));
        }
        Ok(Self { kind, argument: argument.clone() })
    }

    /// The code a `diagnostic` check wants; `None` for any other check.
    #[cfg(test)]
    pub fn wants_code(&self) -> Option<&str> {
        self.text_of("diagnostic")
    }

    /// The argument's text when this is a `name` check (the test ID of a `runPassed`, the
    /// command of a `ran`); `None` for a check of another kind.
    pub fn text_of(&self, name: &str) -> Option<&str> {
        KINDS.get(self.kind).filter(|kind| kind.name == name).and_then(|_| self.argument.text())
    }

    /// Whether `view` meets this check.
    pub fn judge(&self, view: &StepView<'_>) -> Verdict {
        KINDS.get(self.kind).map_or(Verdict::Waiting(String::new()), |kind| (kind.judge)(&self.argument, view))
    }
}

/// The first of `checks` that `view` does not meet, else [`Verdict::Passed`].
pub fn judge_all(checks: &[Check], view: &StepView<'_>) -> Verdict {
    checks.iter().map(|check| check.judge(view)).find(|verdict| *verdict != Verdict::Passed).unwrap_or(Verdict::Passed)
}

fn refuses_true(argument: &Yaml) -> Option<&'static str> {
    (argument.text() != Some("true")).then_some("takes `true`")
}

fn refuses_text(argument: &Yaml) -> Option<&'static str> {
    argument.text().is_none_or(str::is_empty).then_some("takes one word of text")
}

fn refuses_file_has(argument: &Yaml) -> Option<&'static str> {
    let text = |key| argument.get(key).and_then(Yaml::text).is_some();
    (!(text("path") && text("text"))).then_some("takes `{path, text}`")
}

/// `cleanCheck: true`: the last check found no error.
fn clean_check(_: &Yaml, view: &StepView<'_>) -> Verdict {
    if !view.seen.checked {
        return Verdict::Waiting("checking…".to_owned());
    }
    let error = view.seen.diagnostics.iter().find(|found| found.error);
    error.map_or(Verdict::Passed, |found| {
        Verdict::Waiting(format!("fix {} at {}:{}: {}", found.code, found.path, found.line, found.message))
    })
}

/// `fileHas: {path, text}`: the file holds the text.
fn file_has(argument: &Yaml, view: &StepView<'_>) -> Verdict {
    let path = argument.get("path").and_then(Yaml::text).unwrap_or_default();
    let text = argument.get("text").and_then(Yaml::text).unwrap_or_default();
    if view.seen.files.get(path).is_some_and(|written| written.contains(text)) {
        Verdict::Passed
    } else {
        Verdict::Waiting(format!("{path} does not have `{text}` yet"))
    }
}

/// `diagnostic: V2105`: the last check reported that code.
fn diagnostic(argument: &Yaml, view: &StepView<'_>) -> Verdict {
    let code = argument.text().unwrap_or_default();
    if view.seen.diagnostics.iter().any(|found| found.code == code) {
        Verdict::Passed
    } else {
        Verdict::Waiting(format!("vc check does not report {code} yet"))
    }
}

/// `runPassed: <test ID>`: the newest run of the test since the step began passed it.
fn run_passed(argument: &Yaml, view: &StepView<'_>) -> Verdict {
    ran_test(argument, view, true)
}

/// `runFailed: <test ID>`: the newest run of the test since the step began failed it.
fn run_failed(argument: &Yaml, view: &StepView<'_>) -> Verdict {
    ran_test(argument, view, false)
}

/// Whether the newest run since the step began that ran `argument`'s test had it pass, when
/// `wanted` is set, or fail.
fn ran_test(argument: &Yaml, view: &StepView<'_>, wanted: bool) -> Verdict {
    let test = argument.text().unwrap_or_default();
    let newest = view.seen.runs.iter().find_map(|run| {
        let passed = run.tests.iter().filter(|(id, _)| id == test).map(|(_, passed)| *passed);
        passed.reduce(|all, one| all && one).map(|passed| (run, passed))
    });
    let goal = if wanted { "pass" } else { "fail" };
    match newest {
        Some((_, passed)) if passed == wanted => Verdict::Passed,
        Some((run, _)) => Verdict::Waiting(format!("{test} did not {goal} in run {}", run.id)),
        None => Verdict::Waiting(format!("run {test} and see it {goal}: type :run")),
    }
}

/// `ran: <command>`: a command typed since the step began starts with these words.
fn ran(argument: &Yaml, view: &StepView<'_>) -> Verdict {
    let wanted: Vec<&str> = argument.text().unwrap_or_default().split_whitespace().collect();
    let typed = view
        .commands
        .iter()
        .any(|words| words.len() >= wanted.len() && words.iter().zip(&wanted).all(|(word, want)| word == want));
    if typed { Verdict::Passed } else { Verdict::Waiting(format!("type :{}", wanted.join(" "))) }
}

#[cfg(test)]
#[path = "guide_check_tests.rs"]
mod tests;
