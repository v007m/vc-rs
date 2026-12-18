//! A `command:` step (D181, D1149): a shell line or an argument list, the folder it runs in, the
//! environment it adds, and whether it keeps running in the background.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{Duration, Template};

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
    /// `background`: it keeps running after the step, until the owner's cleanup stops it.
    pub background: Option<Background>,
}

impl CommandStep {
    /// The string form: `line` run through the shell, in the project root.
    #[must_use]
    pub fn shell(line: Template) -> Self {
        Self { line: CommandLine::Shell(line), ..Self::default() }
    }

    /// Every template it holds: the line or the arguments, `dir`, the `env` values, then what
    /// `background.ready` waits for.
    pub fn templates(&self) -> impl Iterator<Item = &Template> {
        let line: &[Template] = match &self.line {
            CommandLine::Shell(run) => std::slice::from_ref(run),
            CommandLine::Argv(args) => args,
        };
        let ready = self.background.as_ref().map(|background| background.ready.template());
        line.iter().chain(&self.dir).chain(self.env.values()).chain(ready)
    }
}

/// `background:` on a command: it is ready once `ready` holds, and must be within `within`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Background {
    /// What it waits for before the next step.
    pub ready: Ready,
    /// How long it may take to be ready; 60s when not written.
    pub within: Duration,
}

/// What a background command waits for (`background.ready`), exactly one of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Ready {
    /// `port`: something listens on this localhost port.
    Port(Template),
    /// `url`: a GET of this url answers 2xx.
    Url(Template),
    /// `log`: this text shows up in its stdout or stderr.
    Log(Template),
}

impl Ready {
    /// The port, url or text it waits for.
    #[must_use]
    pub const fn template(&self) -> &Template {
        match self {
            Self::Port(template) | Self::Url(template) | Self::Log(template) => template,
        }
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
    let absolute = dir.starts_with(['/', '\\']) || dir.as_bytes().get(1) == Some(&b':');
    absolute || crate::resolve_path(&[], &dir.replace('\\', "/")).is_none()
}

#[cfg(test)]
mod tests {
    use super::{Background, CommandLine, CommandStep, Ready, escapes};
    use crate::{Duration, Template};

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
        assert!(step.dir.is_none() && step.env.is_empty() && step.background.is_none());
    }

    #[test]
    fn templates_are_the_line_the_dir_and_the_env_values() {
        let text = |text: &str| Template { parts: vec![crate::Part::Literal(text.to_owned())] };
        let step = CommandStep {
            line: CommandLine::Argv(vec![text("ls"), text("-l")]),
            dir: Some(text("sub")),
            env: indexmap::IndexMap::from([("A".to_owned(), text("a"))]),
            background: Some(Background {
                ready: Ready::Log(text("up")),
                within: Duration::new(std::time::Duration::from_secs(1)),
            }),
        };
        let all: Vec<_> = step.templates().filter_map(Template::as_literal).collect();
        assert_eq!(all, ["ls", "-l", "sub", "a", "up"]);
    }
}
