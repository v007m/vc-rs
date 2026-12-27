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

/// Runs `read` with the terminal's echo off when `terminal` is set (Unix).
#[cfg(unix)]
fn hidden<T>(terminal: bool, read: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
    let stdin = std::io::stdin();
    let saved = if terminal { tcgetattr(&stdin).ok() } else { None };
    if let Some(mut quiet) = saved.clone() {
        quiet.local_modes.remove(LocalModes::ECHO);
        let _ = tcsetattr(&stdin, OptionalActions::Now, &quiet);
    }
    let result = read();
    if let Some(saved) = saved {
        let _ = tcsetattr(&stdin, OptionalActions::Now, &saved);
    }
    result
}

/// Runs `read`; the console echoes as it is.
#[cfg(not(unix))]
fn hidden<T>(_terminal: bool, read: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    read()
}

#[cfg(test)]
mod tests {
    use super::lasting;

    #[test]
    fn a_lifetime_is_a_note_after_the_text() {
        assert_eq!(lasting("stored A\n".to_owned(), Some("for the session")), "stored A\nnote: for the session\n");
        assert_eq!(lasting("stored A\n".to_owned(), None), "stored A\n");
    }
}
