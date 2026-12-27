//! The login shell's environment, read once at start (D1605). An app started from the Dock or a
//! file manager has the system's bare `PATH`; this asks the user's shell, as an interactive
//! login shell, for what it exports and hands that to `EngineBuilder::login_environment`. A
//! shell that does not answer within the limit is killed and the app goes on without it.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// The login shell's variables, by name, as `EngineBuilder::login_environment` takes them.
pub type LoginVars = Vec<(String, String)>;

/// How long the shell may take (D1605).
pub const LIMIT: Duration = Duration::from_secs(3);

/// Comes before the variables in the shell's output, so whatever its startup files print is skipped.
const MARK: &str = "__vc_desktop_env__";

/// Comes after them: once it is read, the rest is not waited for (D1824).
const END: &str = "__vc_desktop_env_end__";

/// The variables a shell could not tell, or that would mislead the engine if copied over.
const SKIPPED: [&str; 4] = ["_", "PWD", "OLDPWD", "SHLVL"];

/// The variables `$SHELL` exports as an interactive login shell; `None` on Windows, with no
/// `SHELL`, or when it fails or takes longer than `limit`.
pub fn read(limit: Duration) -> Option<LoginVars> {
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var_os("SHELL")?;
    let script = format!("printf '%s' {MARK}; env -0; printf '%s' {END}");
    let mut command = Command::new(shell);
    command.args(["-i", "-l", "-c", &script]).stdin(Stdio::null()).stderr(Stdio::null());
    output(command, limit).and_then(|text| parsed(&text))
}

/// What `command` writes to stdout, up to [`END`] or its end, whichever comes first; `None` when
/// it cannot start or outlasts `limit`. It runs in a process group of its own, which is killed
/// once read, so a program a startup file left running cannot hold the read up (D1824).
fn output(mut command: Command, limit: Duration) -> Option<String> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.stdout(Stdio::piped()).spawn().ok()?;
    let stdout = child.stdout.take()?;
    let (sender, chunks) = mpsc::channel();
    std::thread::spawn(move || forward(stdout, &sender));
    let read = collected(&chunks, Instant::now() + limit);
    ended(&mut child);
    read
}

/// Sends each chunk read from `stdout` until it ends or nobody listens.
fn forward(mut stdout: impl Read, sender: &Sender<Vec<u8>>) {
    let mut buffer = [0; 8192];
    while let Ok(read @ 1..) = stdout.read(&mut buffer) {
        if sender.send(buffer[..read].to_vec()).is_err() {
            return;
        }
    }
}

/// The text `chunks` make, once it holds [`MARK`] then [`END`] or they end; `None` past `deadline`.
fn collected(chunks: &Receiver<Vec<u8>>, deadline: Instant) -> Option<String> {
    let mut bytes = Vec::new();
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        match chunks.recv_timeout(left) {
            Ok(chunk) => bytes.extend(chunk),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => return None,
        }
        if complete(&String::from_utf8_lossy(&bytes)) {
            break;
        }
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether `text` holds [`END`] after [`MARK`].
fn complete(text: &str) -> bool {
    text.split_once(MARK).is_some_and(|(_, rest)| rest.contains(END))
}

/// Kills `child` and, on Unix, every process of its group, then reaps it.
fn ended(child: &mut Child) {
    #[cfg(unix)]
    drop(Command::new("kill").args(["-s", "KILL", "--", &format!("-{}", child.id())]).stderr(Stdio::null()).status());
    drop(child.kill());
    drop(child.wait());
}

/// The `NAME=value` entries between [`MARK`] and [`END`], NUL-separated as `env -0` writes them.
fn parsed(output: &str) -> Option<LoginVars> {
    let (_, rest) = output.split_once(MARK)?;
    let (entries, _) = rest.rsplit_once(END)?;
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
