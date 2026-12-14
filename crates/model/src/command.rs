//! A `command:` step (D181, D1149): a shell line or an argument list, the folder it runs in and
//! the environment it adds.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::Template;

/// A `command:` step. The string form is a [`CommandStep`] with `run` alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct CommandStep {
    /// `run` or `args`: what runs.
    pub line: CommandLine,
    /// `dir`: the folder it runs in, relative to the project root; the root when not written.
    pub dir: Option<Template>,
    /// `env`: variables the process gets on top of the run's environment.
    pub env: IndexMap<String, Template>,
}

impl CommandStep {
    /// The string form: `line` run through the shell, in the project root.
    #[must_use]
    pub fn shell(line: Template) -> Self {
        Self { line: CommandLine::Shell(line), ..Self::default() }
    }

    /// Every template it holds: the line or the arguments, `dir`, then the `env` values.
    pub fn templates(&self) -> impl Iterator<Item = &Template> {
        let line: &[Template] = match &self.line {
            CommandLine::Shell(run) => std::slice::from_ref(run),
            CommandLine::Argv(args) => args,
        };
        line.iter().chain(&self.dir).chain(self.env.values())
    }
}

/// What a `command:` step runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum CommandLine {
    /// `run`: a line for the host's shell, each value quoted as one word.
    Shell(Template),
    /// `args`: a program and its arguments, run with no shell.
    Argv(Vec<Template>),
}

impl Default for CommandLine {
    fn default() -> Self {
        Self::Shell(Template::default())
    }
}

/// Whether a folder written relative to the project root leaves it: an absolute path, a drive
/// (`C:`), or a `..` that climbs above the root. `/` and `\` both separate parts.
#[must_use]
pub fn escapes(dir: &str) -> bool {
    if dir.starts_with(['/', '\\']) || dir.as_bytes().get(1) == Some(&b':') {
        return true;
    }
    let mut depth = 0_usize;
    for part in dir.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => match depth.checked_sub(1) {
                Some(up) => depth = up,
                None => return true,
            },
            _ => depth = depth.saturating_add(1),
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{CommandLine, CommandStep, escapes};
    use crate::Template;

    #[test]
    fn a_folder_inside_the_root_stays() {
        for dir in ["", ".", "sub", "sub/deeper", "a/../b", "./sub", "sub\\win", "a/b/../../c"] {
            assert!(!escapes(dir), "{dir}");
        }
    }

    #[test]
    fn an_absolute_path_a_drive_or_a_climb_above_the_root_leaves() {
        for dir in ["/tmp", "\\\\server\\share", "C:\\out", "c:out", "..", "../out", "a/../../b", "..\\out", "./.."] {
            assert!(escapes(dir), "{dir}");
        }
    }

    #[test]
    fn the_string_form_is_run_alone() {
        let step = CommandStep::shell(Template::default());
        assert_eq!(step.line, CommandLine::Shell(Template::default()));
        assert!(step.dir.is_none() && step.env.is_empty());
    }

    #[test]
    fn templates_are_the_line_the_dir_and_the_env_values() {
        let text = |text: &str| Template { parts: vec![crate::Part::Literal(text.to_owned())] };
        let step = CommandStep {
            line: CommandLine::Argv(vec![text("ls"), text("-l")]),
            dir: Some(text("sub")),
            env: indexmap::IndexMap::from([("A".to_owned(), text("a"))]),
        };
        let all: Vec<_> = step.templates().filter_map(Template::as_literal).collect();
        assert_eq!(all, ["ls", "-l", "sub", "a"]);
    }
}
