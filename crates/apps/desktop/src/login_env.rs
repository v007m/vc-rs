//! The login shell's environment, read once at start (D1605). An app started from the Dock or a
//! file manager has the system's bare `PATH`; this asks the user's shell, as an interactive
//! login shell, for what it exports and hands that to `EngineBuilder::login_environment`. A
//! shell that does not answer within the limit is killed and the app goes on without it.

use std::io::Read as _;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// The login shell's variables, by name, as `EngineBuilder::login_environment` takes them.
pub type LoginVars = Vec<(String, String)>;

/// How long the shell may take (D1605).
pub const LIMIT: Duration = Duration::from_secs(3);

/// Brackets the variables in the shell's output, so whatever its startup files print is skipped.
const MARK: &str = "__vc_desktop_env__";

/// The variables a shell could not tell, or that would mislead the engine if copied over.
const SKIPPED: [&str; 4] = ["_", "PWD", "OLDPWD", "SHLVL"];

/// The variables `$SHELL` exports as an interactive login shell; `None` on Windows, with no
/// `SHELL`, or when it fails or takes longer than `limit`.
pub fn read(limit: Duration) -> Option<LoginVars> {
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var_os("SHELL")?;
    let script = format!("printf '%s' {MARK}; env -0; printf '%s' {MARK}");
    let mut command = Command::new(shell);
    command.args(["-i", "-l", "-c", &script]).stdin(Stdio::null()).stderr(Stdio::null());
    output(command, limit).and_then(|text| parsed(&text))
}

/// What `command` writes to stdout, or `None` when it cannot start or outlasts `limit`.
fn output(mut command: Command, limit: Duration) -> Option<String> {
    let mut child = command.stdout(Stdio::piped()).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        drop(sender.send(stdout.read_to_end(&mut bytes).map(|_| bytes)));
    });
    let read = receiver.recv_timeout(limit);
    if read.is_err() {
        drop(child.kill());
    }
    drop(child.wait());
    read.ok()?.ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The `NAME=value` entries between the two marks, NUL-separated as `env -0` writes them.
fn parsed(output: &str) -> Option<LoginVars> {
    let (_, rest) = output.split_once(MARK)?;
    let (entries, _) = rest.rsplit_once(MARK)?;
    let vars = entries
        .split('\0')
        .filter_map(|entry| entry.split_once('='))
        .filter(|(name, _)| !name.is_empty() && !SKIPPED.contains(name))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect::<LoginVars>();
    (!vars.is_empty()).then_some(vars)
}

#[cfg(test)]
#[path = "login_env_tests.rs"]
mod tests;
