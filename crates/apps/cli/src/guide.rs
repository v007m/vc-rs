//! `vc guide`: the interactive tutorial (D984–D989). It writes `vc-guide/` as an ordinary
//! project, starts or joins the demo its lessons call, and opens the tutor, which needs a
//! terminal; `--list` does not.

use std::io::{IsTerminal, Write};
use std::path::Path;
use std::process::Command;

use clap::Args;
use serde_json::json;
use vc_engine::PluginStderr;
use vc_tui::{Lesson, Progress, Start};

use crate::{Outcome, project, stdout};

/// The folder the guide's project is written to, in the working folder or `--project`.
const FOLDER: &str = "vc-guide";

/// `vc guide`.
#[derive(Args)]
pub struct GuideArgs {
    /// The lesson to start at: its number (`2`) or ID (`matchers`).
    #[arg(value_name = "LESSON")]
    lesson: Option<String>,
    /// Prints the lessons, the one in progress marked; needs no terminal.
    #[arg(long)]
    list: bool,
    /// Writes the lesson's starting files again, first copying the files it replaces to
    /// `.vibranium/guide/backup/<time>/`.
    #[arg(long)]
    restart: bool,
    /// With `--list`: prints JSON.
    #[arg(long, requires = "list")]
    json: bool,
}

/// `vc guide [<lesson>] [--list] [--restart] [--json]`: runs the tutor until `q`; exit 0, or 2
/// without a terminal, with an unknown lesson or when the demo cannot start.
pub fn run(args: &GuideArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let dir = std::env::current_dir()?.join(project.unwrap_or_else(|| Path::new("."))).join(FOLDER);
    let lessons = vc_tui::lessons()?;
    if args.list {
        return list(&lessons, Progress::load(&dir, &lessons).as_ref(), args.json);
    }
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        let help = "run it in a terminal; `vc guide --list` prints the lessons".to_owned();
        return Ok(Outcome::Helped("vc guide needs a terminal".to_owned(), Some(help)));
    }
    match start(args, &lessons, &dir) {
        Ok(start) => open(&dir, &lessons, start),
        Err(outcome) => Ok(outcome),
    }
}

/// Starts the demo, writes the project and runs the tutor in it from `start`.
fn open(dir: &Path, lessons: &[Lesson], start: Start) -> anyhow::Result<Outcome> {
    if let Some(outcome) = demo()? {
        return Ok(outcome);
    }
    let (progress, backup) = vc_tui::prepare(dir, lessons, start)?;
    if let Some(backup) = backup {
        writeln!(stdout::out(), "copied the files it replaced to {}", backup.display())?;
    }
    let located = match project::locate_with(Some(dir), |builder| builder.plugin_stderr(PluginStderr::Log))? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let quit = runtime.block_on(vc_tui::guide(located.engine, progress));
    crate::run::close(runtime, matches!(quit, Ok(vc_tui::Quit::Interrupted)));
    quit?;
    Ok(Outcome::Done)
}

/// Where the arguments start the tutor: the named lesson, else where the progress says;
/// `--restart` without a lesson restarts the lesson in progress, else the first.
fn start(args: &GuideArgs, lessons: &[Lesson], dir: &Path) -> Result<Start, Outcome> {
    let named = match args.lesson.as_deref() {
        Some(name) => Some(vc_tui::find(lessons, name).ok_or_else(|| unknown(name))?),
        None => None,
    };
    let current = || {
        let saved = Progress::load(dir, lessons).and_then(|progress| vc_tui::find(lessons, progress.lesson()));
        saved.or_else(|| lessons.first().cloned()).ok_or_else(|| Outcome::Refused("there are no lessons".to_owned()))
    };
    Ok(match (named, args.restart) {
        (Some(lesson), true) => Start::Restart(lesson),
        (Some(lesson), false) => Start::Lesson(lesson),
        (None, true) => Start::Restart(current()?),
        (None, false) => Start::Resume,
    })
}

/// No lesson is called `name`.
fn unknown(name: &str) -> Outcome {
    Outcome::Helped(format!("there is no lesson {name}"), Some("`vc guide --list` prints the lessons".to_owned()))
}

/// Starts the demo the lessons call, or joins one that already answers, by running
/// `vc demo start --detach`; its exit code when it could not, as it has said why.
fn demo() -> anyhow::Result<Option<Outcome>> {
    let status = Command::new(std::env::current_exe()?).args(["demo", "start", "--detach"]).status()?;
    let code = status.code().and_then(|code| u8::try_from(code).ok()).unwrap_or(2);
    Ok((!status.success()).then_some(Outcome::Exit(code)))
}

/// The lessons, the one `progress` is in marked, as text or JSON.
fn list(lessons: &[Lesson], progress: Option<&Progress>, json: bool) -> anyhow::Result<Outcome> {
    let mut out = stdout::out();
    let current = progress.map(Progress::lesson);
    if json {
        let row = |lesson: &Lesson| {
            let (number, id, title) = (lesson.number(), lesson.id(), lesson.title());
            json!({"number": number, "id": id, "title": title, "steps": lesson.step_count(), "current": current == Some(id)})
        };
        let at = progress.map(|progress| json!({"lesson": progress.lesson(), "step": progress.step() + 1}));
        writeln!(out, "{:#}", json!({"lessons": lessons.iter().map(row).collect::<Vec<_>>(), "progress": at}))?;
        return Ok(Outcome::Done);
    }
    for lesson in lessons {
        let mark = if current == Some(lesson.id()) { "▸" } else { " " };
        let (number, id, steps) = (lesson.number(), lesson.id(), lesson.step_count());
        writeln!(out, "{mark} {number:>2}  {id:<12} {} · {steps} steps", lesson.title())?;
    }
    if let Some(progress) = progress {
        writeln!(
            out,
            "\nin progress: lesson {}, step {}; `vc guide` resumes there",
            progress.lesson(),
            progress.step() + 1
        )?;
    }
    Ok(Outcome::Done)
}
