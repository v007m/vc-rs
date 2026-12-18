//! `command:` actions: a shell line, or an argument list, run through the [`CommandRunner`] port
//! (D181, D1149).

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use indexmap::IndexMap;
use serde_json::{Value, json};
use vc_diagnostics::Code;
use vc_interfaces::{CommandError, CommandOutput, CommandRunner, CommandSpec, Transport};
use vc_model::{
    Action, ActionId, ActionKind, ActionOutcome, Background, CheckKind, CommandLine, CommandStep, Failure, Namespace,
    Part, Path, Program, Reference, Segment, Template, escapes,
};

use super::background::{self, Wait, readiness};
use super::{ActionExecutor, ActionRequest};
use super::{call, call_parts, request};
use crate::check::{self, MatcherRegistry, Subject};
use crate::{ActionReport, Render, own_limit};

/// How much of each stream a `command:` keeps: its last 64 KiB (D181).
const KEPT: usize = 64 * 1024;

/// How many lines of output a failure shows.
const SHOWN_LINES: usize = 20;

/// The prefixes the run's vars are exported under: `VC_VAR_userId`, and the old `VIB_VAR_userId` (D182, D876).
const VAR_PREFIXES: [&str; 2] = ["VC_VAR_", "VIB_VAR_"];

/// What `cmd` acts on inside a double-quoted word; a value holding one is refused.
const CMD_SPECIAL: &[char] = &['&', '|', '<', '>', '^', '%', '!', '"', '(', ')', '\n', '\r'];

/// Environment variables as `(name, value)` pairs.
type Env = Vec<(String, String)>;

/// Turns one rendered value into one shell word.
type Word = fn(&str) -> Result<String, Failure>;

/// The shell a `command:` line runs through: the program, its flag and how it quotes a value.
#[derive(Clone, Copy, Debug)]
pub struct CommandShell {
    program: &'static str,
    flag: &'static str,
    word: Word,
}

impl CommandShell {
    /// `sh -c`, each value single-quoted.
    pub const POSIX: Self = Self { program: "sh", flag: "-c", word: posix_word };
    /// `cmd /C`, each value double-quoted; a value `cmd` would still act on is refused (V5111).
    pub const CMD: Self = Self { program: "cmd", flag: "/C", word: cmd_word };
    /// The shell of the host the binary is built for: `cmd /C` on Windows, `sh -c` elsewhere.
    pub const HOST: Self = if cfg!(windows) { Self::CMD } else { Self::POSIX };

    /// The program and its arguments: the shell with the line, or the rendered `args` as they
    /// are, with no shell between.
    fn argv(self, render: &Render<'_>, line: &CommandLine) -> Result<(String, Vec<String>), Failure> {
        match line {
            CommandLine::Shell(template) => {
                Ok((self.program.to_owned(), vec![self.flag.to_owned(), self.line(render, template)?]))
            }
            CommandLine::Argv(args) => {
                let mut words = args.iter().map(|arg| render.text(arg).map_err(request::failed));
                let program =
                    words.next().ok_or_else(|| request::rendering("`args` is empty: name the program first"))??;
                let args = words.collect::<Result<Vec<_>, _>>()?;
                if self.batch(&program) {
                    args.iter().try_for_each(|arg| cmd_safe(arg))?;
                }
                Ok((program, args))
            }
        }
    }

    /// Whether `program` is a batch file, which Windows runs through `cmd` though no shell is
    /// asked for.
    fn batch(self, program: &str) -> bool {
        let batch = |extension: &std::ffi::OsStr| ["bat", "cmd"].iter().any(|bat| extension.eq_ignore_ascii_case(bat));
        self.program == Self::CMD.program && std::path::Path::new(program).extension().is_some_and(batch)
    }

    /// The line: literals as written, each reference rendered and quoted as one word.
    fn line(self, render: &Render<'_>, template: &Template) -> Result<String, Failure> {
        let part = |part: &Part| match part {
            Part::Literal(text) => Ok(text.clone()),
            Part::Ref(reference) => {
                (self.word)(&render.text(&request::lone(reference.clone())).map_err(request::failed)?)
            }
        };
        template.parts.iter().map(part).collect()
    }
}

/// Runs `command:` actions through a [`CommandRunner`].
///
/// A `run` line runs through the host's shell ([`CommandShell::HOST`]) unless
/// [`CommandExecutor::with_shell`] names another. Literal text goes to the shell
/// as written; each `${…}` is rendered and quoted as one word. `args` run with no shell: the
/// first is the program, each rendered value one argument. It runs in the project root, or in its
/// `dir` there; a `dir` that leaves the root, by `..`, an absolute path or a link, runs nothing
/// (V5140). The child gets `env` (the
/// `.env` values the process does not set), the run's config vars as `VC_VAR_<name>` (and `VIB_VAR_<name>`)
/// and the step's own `env`, over the process environment; an `env` value drawn from a secret is
/// hidden from the run's output. A non-zero exit fails the action (V5110) with the exit code and the
/// last lines of output, unless its `expect` checks `exitCode`; the limit is the action's own
/// `timeout`, else the config's `defaults.timeout` (V5104). Once it exits, its `exitCode`,
/// `stdout` and `stderr` bind as `command` (D1149): its checks read them, masked by the run's
/// redactor, and only when every check holds does it save its `save` values, unmasked. A
/// `background` command keeps running: the step waits until it is `ready` (a `ready.url` asks
/// through [`CommandExecutor::with_transport`]'s transport), and the owner's cleanup stops it.
#[derive(Clone)]
pub struct CommandExecutor {
    runner: Arc<dyn CommandRunner>,
    root: PathBuf,
    env: Vec<(String, String)>,
    shell: CommandShell,
    matchers: Arc<MatcherRegistry>,
    transport: Option<Arc<dyn Transport>>,
}

impl std::fmt::Debug for CommandExecutor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandExecutor").field("root", &self.root).finish_non_exhaustive()
    }
}

impl CommandExecutor {
    /// An executor that runs each line with `runner` in `root`, adding `env` to the child's.
    #[must_use]
    pub fn new(runner: Arc<dyn CommandRunner>, root: PathBuf, env: Vec<(String, String)>) -> Self {
        let matchers = Arc::new(MatcherRegistry::standard());
        Self { runner, root, env, shell: CommandShell::HOST, matchers, transport: None }
    }

    /// This executor, asking a background command's `ready.url` through `transport`.
    #[must_use]
    pub fn with_transport(mut self, transport: Arc<dyn Transport>) -> Self {
        self.transport = Some(transport);
        self
    }

    /// This executor, running each line through `shell` rather than the host's.
    #[must_use]
    pub const fn with_shell(mut self, shell: CommandShell) -> Self {
        self.shell = shell;
        self
    }

    async fn command(&self, request: &ActionRequest) -> Result<ActionReport, Failure> {
        let action =
            request.cx.action(request.action).ok_or_else(|| Failure::new("the action is not in the program"))?;
        let ActionKind::Command(step) = &action.kind else {
            return Err(Failure::new("the action runs no command"));
        };
        let mut render = Render::new(request).map_err(request::failed)?;
        let spec = self.spec(&render, step, action)?;
        let report = match &step.background {
            Some(background) => {
                let wait = self.waiting(&render, &spec, (step, background))?;
                background::start(&*self.runner, (&spec, request.action), wait).await
            }
            None => self.foreground(&mut render, action, &spec).await?,
        };
        let warnings = render.warnings();
        Ok(ActionReport { fakes: render.into_memo(), warnings, ..report })
    }

    /// Runs `spec` until it exits, then judges and saves from its result.
    async fn foreground(
        &self,
        render: &mut Render<'_>,
        action: &Action,
        spec: &CommandSpec,
    ) -> Result<ActionReport, Failure> {
        let output = self.runner.run(spec).await.map_err(|error| not_run(&error))?;
        let checks_exit = action.expect.checks.iter().any(|check| check.kind == CheckKind::ExitCode);
        if !checks_exit && !output.success() {
            return Err(exited(&output));
        }
        Ok(self.settle(render, action, &output))
    }

    /// What a background `spec` waits for before the next step (D1149).
    fn waiting<'a>(
        &self,
        render: &Render<'a>,
        spec: &CommandSpec,
        (step, background): (&CommandStep, &Background),
    ) -> Result<Wait<'a>, Failure> {
        let written = render.text(background.ready.template()).map_err(request::failed)?;
        let ready = readiness(&background.ready, written, self.transport.as_ref())
            .map_err(|message| request::rendering(&message))?;
        let shell = matches!(step.line, CommandLine::Shell(_));
        let shown = background::shown(spec, shell, render.redactor());
        Ok(Wait { ready, within: background.within.get(), shown, redactor: render.redactor() })
    }

    /// The command's result bound as `command`, its checks judged against it, then its saves when
    /// every check holds.
    fn settle(&self, render: &mut Render<'_>, action: &Action, output: &CommandOutput) -> ActionReport {
        let result = result(output);
        render.bind(Namespace::Command, result.clone());
        let size = u64::try_from(output.stdout.len()).unwrap_or(u64::MAX);
        let checks = call::judge(&self.matchers, render, (&action.expect.checks, Subject { response: &result, size }));
        let saved = check::verdict(&checks).map_or_else(|| call_parts::saves(render, &[&action.save]), Err);
        let mut report = ActionReport { checks, ..ActionReport::passed() };
        match saved {
            Ok(saved) => report.saved = saved,
            Err(failure) => report.outcome = ActionOutcome::Failed(failure),
        }
        report
    }

    fn spec(&self, render: &Render<'_>, step: &CommandStep, action: &Action) -> Result<CommandSpec, Failure> {
        let (program, args) = self.shell.argv(render, &step.line)?;
        let mut spec = CommandSpec::new(program, args)
            .in_dir(self.root.clone())
            .with_timeout(own_limit(render.program(), action))
            .with_output_cap(KEPT);
        if let Some(dir) = &step.dir {
            spec = spec.in_dir(self.root.join(folder(render, dir)?)).confined(self.root.clone());
        }
        spec.env.extend(self.env.iter().cloned());
        spec.env.extend(exported(render, action));
        spec.env.extend(own_env(render, &step.env)?);
        Ok(spec)
    }
}

#[async_trait]
impl ActionExecutor for CommandExecutor {
    async fn execute(&self, request: ActionRequest) -> ActionReport {
        if let Some(stopper) = &request.frame.stopping {
            return background::stop(stopper, request.action).await;
        }
        let mut report = self.command(&request).await.unwrap_or_else(ActionReport::failed);
        if let ActionOutcome::Failed(failure) = report.outcome {
            report.outcome = ActionOutcome::Failed(failure.at(request.action));
        }
        report
    }

    fn follows(&self, _program: &Program, _action: &Action) -> Vec<ActionId> {
        vec![]
    }
}

/// The run's config vars that render in the action's scope, as `VC_VAR_<name>` and `VIB_VAR_<name>`; a var that
/// does not render here, such as one reading a response, is left out.
fn exported(render: &Render<'_>, action: &Action) -> Vec<(String, String)> {
    let mut names: Vec<String> = render.values().config().keys().cloned().collect();
    names.sort_unstable();
    let var = |name: String| {
        let reference = Reference {
            ns: Namespace::Var,
            path: Path { segments: vec![Segment::Key(name.clone())] },
            args: Vec::new(),
            pipes: Vec::new(),
            span: action.span,
            root_span: action.span,
            bare: false,
        };
        let value = render.text(&request::lone(reference)).ok()?;
        Some(VAR_PREFIXES.map(|prefix| (format!("{prefix}{name}"), value.clone())))
    };
    names.into_iter().filter_map(var).flatten().collect()
}

/// The rendered `dir`, refused when it leaves the project (V5140).
fn folder(render: &Render<'_>, dir: &Template) -> Result<String, Failure> {
    let written = render.text(dir).map_err(request::failed)?;
    if escapes(&written) {
        return Err(escaped(&written));
    }
    Ok(written)
}

/// The step's `env`, rendered; each value drawn from a secret is hidden from the run's output.
fn own_env(render: &Render<'_>, env: &IndexMap<String, Template>) -> Result<Env, Failure> {
    let rendered = env
        .iter()
        .map(|(name, value)| Ok((name.clone(), render.text(value).map_err(request::failed)?)))
        .collect::<Result<Env, Failure>>()?;
    let secret = |value: &Template| value.references().any(|reference| reference.ns == Namespace::Secret);
    let drawn = env.values().zip(&rendered).filter(|(value, _)| secret(value));
    render.redactor().hide_values(drawn.map(|(_, (_, text))| text));
    Ok(rendered)
}

/// The V5140 failure for a folder outside the project.
fn escaped(dir: &str) -> Failure {
    Failure::new(format!("the folder `{dir}` is not inside the project")).with_code(Code::V5140.to_string())
}

/// One POSIX shell word: single quotes, with `'` written as `'\''`.
#[expect(clippy::unnecessary_wraps, reason = "shares the `Word` signature with `cmd_word`, which can fail")]
fn posix_word(value: &str) -> Result<String, Failure> {
    Ok(format!("'{}'", value.replace('\'', r"'\''")))
}

/// One `cmd` word: double quotes, refusing a value `cmd` would still act on (V5111).
fn cmd_word(value: &str) -> Result<String, Failure> {
    cmd_safe(value).map(|()| format!("\"{value}\""))
}

/// `Ok` unless `value` holds a character `cmd` would act on (V5111).
fn cmd_safe(value: &str) -> Result<(), Failure> {
    value.chars().find(|found| CMD_SPECIAL.contains(found)).map_or(Ok(()), |found| {
        Err(request::rendering(&format!(
            "a value in the command holds {found:?}, which `cmd` would act on; pass it through a var instead"
        )))
    })
}

/// The failure for a command that could not be run, ran past its timeout (V5104), or whose folder
/// leads out of the project through a link (V5140).
pub fn not_run(error: &CommandError) -> Failure {
    let code = match error {
        CommandError::TimedOut { .. } => Code::V5104,
        CommandError::Escaped { .. } => Code::V5140,
        _ => Code::V5110,
    };
    Failure::new(error.to_string()).with_code(code.to_string())
}

/// What `${command}` holds once a command exits: its exit code (null when a signal ended it) and
/// what it wrote, as raw text (D1149).
fn result(output: &CommandOutput) -> Value {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    json!({"exitCode": output.status, "stdout": text(&output.stdout), "stderr": text(&output.stderr)})
}

/// The V5110 failure for a command that did not exit with 0.
fn exited(output: &CommandOutput) -> Failure {
    let ended = ended(output);
    let tail = tail(output);
    let message =
        if tail.is_empty() { format!("the command {ended}") } else { format!("the command {ended}:\n{tail}") };
    Failure::new(message).with_code(Code::V5110.to_string())
}

/// How the command ended: `exited with <code>`, or `was ended by a signal`.
pub fn ended(output: &CommandOutput) -> String {
    output.status.map_or_else(|| "was ended by a signal".to_owned(), |code| format!("exited with {code}"))
}

/// The last lines a failure shows: of stderr, or of stdout when stderr is empty.
pub fn tail(output: &CommandOutput) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let shown = if stderr.trim().is_empty() { String::from_utf8_lossy(&output.stdout) } else { stderr };
    last_lines(&shown, SHOWN_LINES).to_owned()
}

/// The last `count` lines of `text`, without the final line break.
fn last_lines(text: &str, count: usize) -> &str {
    let text = text.trim_end_matches(['\n', '\r']);
    text.rmatch_indices('\n').nth(count.saturating_sub(1)).map_or(text, |(at, _)| text.get(at + 1..).unwrap_or(text))
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
