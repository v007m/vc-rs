//! Programs this adapter starts get no console window on Windows (D1834): the desktop app is a
//! GUI program, so each console program it started would otherwise open one for a moment. Every
//! program started here has its stdin, stdout and stderr piped or closed, which the flag keeps.

use std::process::Command;

/// Windows' `CREATE_NO_WINDOW` process creation flag.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `command`, started with no console window on Windows; elsewhere as it is.
#[cfg_attr(not(windows), expect(clippy::missing_const_for_fn, reason = "`creation_flags` is not const"))]
pub fn windowless(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    command
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::windowless;

    #[test]
    fn a_windowless_program_still_answers_through_its_pipes() {
        let mut command = if cfg!(windows) { Command::new("cmd") } else { Command::new("sh") };
        command.args(if cfg!(windows) { ["/C", "echo hi"] } else { ["-c", "echo hi"] });
        let output = windowless(command.stdin(Stdio::null())).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "hi");
    }
}
