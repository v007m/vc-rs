//! The guide's lessons (`vc guide`, D984–D989): YAML files built into the binary, each a list
//! of steps. A step says what to do, which file it is about, the files it writes as it begins,
//! the answer `s` shows, and the checks that tell when it is done.

use crate::TuiError;
use crate::guide_check::Check;
use crate::guide_yaml::Yaml;

/// The lesson files, in order.
const SOURCES: [&str; 10] = [
    include_str!("../lessons/01-first-test.yaml"),
    include_str!("../lessons/02-matchers.yaml"),
    include_str!("../lessons/03-chaining.yaml"),
    include_str!("../lessons/04-vars.yaml"),
    include_str!("../lessons/05-data-driven.yaml"),
    include_str!("../lessons/06-lifecycle.yaml"),
    include_str!("../lessons/07-auth.yaml"),
    include_str!("../lessons/08-contract.yaml"),
    include_str!("../lessons/09-break-fix.yaml"),
    include_str!("../lessons/10-load.yaml"),
];

/// The project every lesson starts from: its files are written when missing.
const BASE: &str = include_str!("../lessons/base.yaml");

/// Files by path relative to the guide's project, with their text, in written order.
pub type Files = Vec<(String, String)>;

/// One lesson of the guide.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Lesson {
    id: String,
    number: usize,
    title: String,
    text: String,
    steps: Vec<Step>,
}

/// One step of a lesson.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// What to do.
    pub text: String,
    /// More help, which `h` shows.
    pub hint: Option<String>,
    /// The file the step is about, which the preview shows and `e` opens.
    pub file: String,
    /// The line of that file to show and open at, from 1.
    pub line: Option<u32>,
    /// The files written as the step begins, each backed up first when it is replaced.
    pub files: Files,
    /// The files as they are once the step is done, which `s` shows and a second `s` writes.
    pub answer: Files,
    /// What must hold for the step to be done: every check.
    pub checks: Vec<Check>,
}

impl Lesson {
    /// Its ID, such as `first-test`.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Its number, from 1.
    #[must_use]
    pub const fn number(&self) -> usize {
        self.number
    }

    /// Its title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// How many steps it has.
    #[must_use]
    pub const fn step_count(&self) -> usize {
        self.steps.len()
    }

    /// Its introduction, shown above each step.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Its steps.
    pub(crate) fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The lesson `source` holds, numbered `number`.
    fn parse(source: &str, number: usize) -> Result<Self, String> {
        let yaml = Yaml::parse(source)?;
        let steps: Vec<Step> = match yaml.get("steps") {
            Some(Yaml::List(steps)) => steps.iter().enumerate().map(|(at, step)| parse_step(step, at)).collect(),
            _ => Err("it has no `steps` list".to_owned()),
        }?;
        Ok(Self {
            id: required(&yaml, "id")?,
            number,
            title: required(&yaml, "title")?,
            text: required(&yaml, "text")?,
            steps,
        })
    }
}

/// Every lesson, in order.
///
/// # Errors
///
/// [`TuiError::Guide`] when a lesson built into the binary does not parse, which the tests
/// rule out.
pub fn lessons() -> Result<Vec<Lesson>, TuiError> {
    SOURCES
        .iter()
        .enumerate()
        .map(|(at, source)| {
            Lesson::parse(source, at + 1)
                .map_err(|reason| TuiError::Guide { reason: format!("lesson {}: {reason}", at + 1) })
        })
        .collect()
}

/// The lesson `name` picks from `lessons`: its number (`2`, `02`) or its ID (`matchers`).
#[must_use]
pub fn find(lessons: &[Lesson], name: &str) -> Option<Lesson> {
    let number = name.parse::<usize>().ok();
    lessons.iter().find(|lesson| lesson.id == name || Some(lesson.number) == number).cloned()
}

/// The base project's files.
pub fn base_files() -> Result<Files, TuiError> {
    let yaml = Yaml::parse(BASE).map_err(|reason| TuiError::Guide { reason: format!("base: {reason}") })?;
    files(yaml.get("files")).map_err(|reason| TuiError::Guide { reason: format!("base: {reason}") })
}

/// Step `at` (from 0), as `yaml` writes it.
fn parse_step(yaml: &Yaml, at: usize) -> Result<Step, String> {
    let step = || -> Result<Step, String> {
        let line =
            yaml.get("line").map(|line| line.text().and_then(|text| text.parse().ok()).ok_or("`line` is not a number"));
        Ok(Step {
            text: required(yaml, "text")?,
            hint: yaml.get("hint").and_then(Yaml::text).map(str::to_owned),
            file: required(yaml, "file")?,
            line: line.transpose()?,
            files: files(yaml.get("files"))?,
            answer: files(yaml.get("answer"))?,
            checks: checks(yaml.get("check"))?,
        })
    };
    step().map_err(|reason| format!("step {}: {reason}", at + 1))
}

/// The text under `key`.
fn required(yaml: &Yaml, key: &str) -> Result<String, String> {
    yaml.get(key).and_then(Yaml::text).map(str::to_owned).ok_or_else(|| format!("`{key}` is missing or not text"))
}

/// A map of paths to text; none when `yaml` is absent.
fn files(yaml: Option<&Yaml>) -> Result<Files, String> {
    let entries = yaml.map(Yaml::entries).unwrap_or_default();
    let file = |(path, text): &(String, Yaml)| -> Result<(String, String), String> {
        let text = text.text().ok_or_else(|| format!("`{path}` is not text"))?;
        crate::guide_files::checked_path(path)?;
        Ok((path.clone(), text.to_owned()))
    };
    entries.iter().map(file).collect()
}

/// The checks of a `check:` map; at least one.
fn checks(yaml: Option<&Yaml>) -> Result<Vec<Check>, String> {
    let entries = yaml.map(Yaml::entries).unwrap_or_default();
    if entries.is_empty() {
        return Err("`check` names no check".to_owned());
    }
    entries.iter().map(|(name, argument)| Check::new(name, argument)).collect()
}

#[cfg(test)]
#[path = "guide_lesson_tests.rs"]
mod tests;
