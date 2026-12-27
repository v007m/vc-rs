//! `vc secrets list|set|remove --scratchpad` (D1704): the Scratch Pad's secrets in the OS
//! keychain, by name. A value is read from stdin, never from an argument, and never printed.

use std::io::{BufRead as _, IsTerminal as _, Write as _};

use clap::{Args, Subcommand};
use vc_engine::{Engine, EngineBuilder};

use crate::{Outcome, stdout};

/// `vc secrets …`.
#[derive(Args)]
pub struct SecretsArgs {
    #[command(subcommand)]
    command: SecretsCommand,
    /// Works on the Scratch Pad's secrets, in the OS keychain. Required: a project's secrets
    /// live in its own provider.
    #[arg(long, global = true)]
    scratchpad: bool,
}

#[derive(Subcommand)]
enum SecretsCommand {
    /// Lists the secrets by name, and whether the keychain holds each one's value.
    List,
    /// Stores a secret's value, read from stdin (hidden at a terminal), replacing any it had.
    Set {
        /// The secret's name, as `${secret.NAME}` reads it.
        name: String,
    },
    /// Deletes secrets from the keychain.
    Remove {
        /// The names to delete.
        names: Vec<String>,
        /// Deletes every Scratch Pad secret.
        #[arg(long, conflicts_with = "names")]
        all: bool,
    },
}

/// `vc secrets …`: exit 0 done, 2 without `--scratchpad`, with nothing to remove, or when the
/// keychain refuses.
pub fn run(args: &SecretsArgs) -> anyhow::Result<Outcome> {
    if !args.scratchpad {
        let help = "pass `--scratchpad`; a project's secrets live in `.env`, the environment or Varlock";
        return Ok(Outcome::Helped("vc secrets works on the Scratch Pad only".to_owned(), Some(help.to_owned())));
    }
    let engine = match EngineBuilder::scratchpad().and_then(EngineBuilder::build) {
        Ok(engine) => engine,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    let done = match &args.command {
        SecretsCommand::List => list(&engine),
        SecretsCommand::Set { name } => set(&engine, name)?,
        SecretsCommand::Remove { names, all } => remove(&engine, names, *all),
    };
    Ok(done.map_or_else(Outcome::Engine, |text| {
        let _ = write!(stdout::out(), "{text}");
        Outcome::Done
    }))
}

fn list(engine: &Engine) -> Result<String, vc_engine::EngineError> {
    let secrets = engine.scratchpad_secrets()?;
    let lifetime = engine.scratchpad_secrets_lifetime();
    if secrets.is_empty() {
        return Ok(lasting("no Scratch Pad secrets\n".to_owned(), lifetime));
    }
    let line = |secret: &vc_engine::ScratchSecret| {
        format!("{}  {}\n", secret.name, if secret.stored { "stored" } else { "missing" })
    };
    Ok(lasting(secrets.iter().map(line).collect(), lifetime))
}

/// `text`, then a `note:` line saying how long a value lasts when the keychain forgets it on
/// its own (Linux, D1755).
fn lasting(text: String, lifetime: Option<&str>) -> String {
    match lifetime {
        Some(lifetime) => format!("{text}note: {lifetime}\n"),
        None => text,
    }
}

fn set(engine: &Engine, name: &str) -> anyhow::Result<Result<String, vc_engine::EngineError>> {
    let stdin = std::io::stdin();
    let terminal = stdin.is_terminal();
    if terminal && !HIDES {
        return Ok(Err(not_hidden(name)));
    }
    if terminal {
        eprint!("Value for {name} (hidden): ");
    }
    let mut value = String::new();
    hidden(terminal, || stdin.lock().read_line(&mut value))?;
    if terminal {
        eprintln!();
    }
    let value = value.trim_end_matches(['\r', '\n']).to_owned();
    let stored = |()| lasting(format!("stored {name} in the OS keychain\n"), engine.scratchpad_secrets_lifetime());
    Ok(engine.set_scratchpad_secret(name, value).map(stored))
}

/// Whether a value typed at a terminal is read with its echo off: on Unix. Elsewhere the console
/// would show it, so only a value piped in is read.
const HIDES: bool = cfg!(unix);

/// The refusal of a value typed at a console that would show it (Windows).
fn not_hidden(name: &str) -> vc_engine::EngineError {
    vc_engine::EngineError::Setting {
        origin: "Scratch Pad".to_owned(),
        reason: "this console would show the value as it is typed".to_owned(),
        help: Some(format!("pipe the value in: `Get-Clipboard | vc secrets set {name} --scratchpad`")),
    }
}

fn remove(engine: &Engine, names: &[String], all: bool) -> Result<String, vc_engine::EngineError> {
    let names =
        if all { engine.scratchpad_secrets()?.into_iter().map(|secret| secret.name).collect() } else { names.to_vec() };
    let done = engine.remove_scratchpad_secrets(&names)?;
    let removed = done.removed.iter().map(|name| format!("removed {name}\n"));
    let kept = done
        .kept
        .iter()
        .map(|name| format!("removed the value of {name}; a saved request still uses it, so it stays declared\n"));
    let text: String = removed.chain(kept).collect::<Vec<_>>().concat();
    Ok(if text.is_empty() { "no Scratch Pad secrets\n".to_owned() } else { text })
}

/// Runs `read` with the terminal's echo off when `terminal` is set (Unix). The echo comes back
/// however `read` ends, and on a Ctrl-C, which then exits 130 as a cancelled command does.
#[cfg(unix)]
fn hidden<T>(terminal: bool, read: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
    let Some(saved) = terminal.then(|| tcgetattr(std::io::stdin()).ok()).flatten() else { return read() };
    let mut quiet = saved.clone();
    quiet.local_modes.remove(LocalModes::ECHO);
    let restore = move || {
        let _ = tcsetattr(std::io::stdin(), OptionalActions::Now, &saved);
    };
    let _restored = Restored(Some(restore.clone()));
    let _listening = interrupted(restore)?;
    let _ = tcsetattr(std::io::stdin(), OptionalActions::Now, &quiet);
    read()
}

/// Runs `read`; a console that would show the value is refused before (see [`HIDES`]).
#[cfg(not(unix))]
fn hidden<T>(_terminal: bool, read: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    read()
}

/// Runs its function once, when dropped: the terminal comes back however a read ends.
#[cfg(any(unix, test))]
struct Restored<F: FnOnce()>(Option<F>);

#[cfg(any(unix, test))]
impl<F: FnOnce()> Drop for Restored<F> {
    fn drop(&mut self) {
        if let Some(restore) = self.0.take() {
            restore();
        }
    }
}

/// A runtime listening for Ctrl-C while it is held: on one, `restore` runs and vc exits 130,
/// since the blocked read cannot be woken. The listener is in place before this returns.
#[cfg(unix)]
fn interrupted(restore: impl FnOnce() + Send + 'static) -> std::io::Result<tokio::runtime::Runtime> {
    use tokio::signal::unix::{SignalKind, signal};
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build()?;
    let mut interrupts = {
        let _entered = runtime.enter();
        signal(SignalKind::interrupt())?
    };
    runtime.spawn(async move {
        if interrupts.recv().await.is_some() {
            restore();
            eprintln!();
            std::process::exit(130);
        }
    });
    Ok(runtime)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{Restored, lasting, not_hidden};

    #[test]
    fn a_lifetime_is_a_note_after_the_text() {
        assert_eq!(lasting("stored A\n".to_owned(), Some("for the session")), "stored A\nnote: for the session\n");
        assert_eq!(lasting("stored A\n".to_owned(), None), "stored A\n");
    }

    #[test]
    fn the_terminal_is_restored_once_however_the_read_ends() {
        let restored = Cell::new(0);
        {
            let _guard = Restored(Some(|| restored.set(restored.get() + 1)));
            assert_eq!(restored.get(), 0, "not while the read runs");
        }
        assert_eq!(restored.get(), 1);
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = Restored(Some(|| restored.set(restored.get() + 1)));
            std::panic::resume_unwind(Box::new("the read failed"));
        }));
        assert!(failed.is_err());
        assert_eq!(restored.get(), 2, "an unwinding read restores it too");
    }

    #[test]
    fn a_read_off_a_terminal_runs_as_it_is() {
        assert_eq!(super::hidden(false, || Ok::<_, std::io::Error>(7)).unwrap_or_default(), 7);
    }

    #[test]
    fn a_console_that_would_show_the_value_is_refused_with_how_to_pipe_it() {
        let refused = not_hidden("GITHUB_TOKEN");
        let shown = format!("{refused:?}");
        assert!(shown.contains("this console would show the value as it is typed"), "{shown}");
        assert!(shown.contains("`Get-Clipboard | vc secrets set GITHUB_TOKEN --scratchpad`"), "{shown}");
        assert_eq!(super::HIDES, cfg!(unix));
    }
}
