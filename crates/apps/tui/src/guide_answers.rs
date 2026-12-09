//! What each step of a lesson expects of the project once its answer is written (`vc guide`,
//! D988, D1037), so a test can walk every lesson against the live demo and prove that each
//! answer does what its step says.

use crate::TuiError;
use crate::guide_lesson::{Files, Lesson, Step, base_files};

/// One step's answer and what `vc` must say of the project once it is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Answer {
    /// The files to write, in order, over what the steps before left: the step's own files,
    /// then its answer. The first step's begin with the base project.
    pub files: Files,
    /// The code `vc check` must report, which makes it exit 2; `None` when it must exit 0.
    pub diagnostic: Option<String>,
    /// The commands the step has the learner type, each split into words, without `vc`.
    pub commands: Vec<Vec<String>>,
    /// The test IDs a `vc run` of each must pass.
    pub passes: Vec<String>,
    /// The test IDs a `vc run` of each must fail.
    pub fails: Vec<String>,
}

/// Each step of `lesson`, in order, as an [`Answer`].
///
/// # Errors
///
/// [`TuiError::Guide`] when the base project built into the binary does not parse, which the
/// tests rule out.
pub fn answers(lesson: &Lesson) -> Result<Vec<Answer>, TuiError> {
    let mut walked: Vec<Answer> = lesson.steps().iter().map(answer).collect();
    if let Some(first) = walked.first_mut() {
        let mut files = base_files()?;
        files.append(&mut first.files);
        first.files = files;
    }
    Ok(walked)
}

/// `step`'s answer, with the files it begins with.
fn answer(step: &Step) -> Answer {
    let texts = |name: &'static str| step.checks.iter().filter_map(move |check| check.text_of(name)).map(str::to_owned);
    Answer {
        files: step.files.iter().chain(&step.answer).cloned().collect(),
        diagnostic: texts("diagnostic").next(),
        commands: texts("ran").map(|line| line.split_whitespace().map(str::to_owned).collect()).collect(),
        passes: texts("runPassed").collect(),
        fails: texts("runFailed").collect(),
    }
}

#[cfg(test)]
#[path = "guide_answers_tests.rs"]
mod tests;
