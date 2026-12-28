//! A plugin, and npm and tar as a plugin is fetched, get no console window on Windows (D1834),
//! which a console program started from the desktop app would open for a moment. Only a program
//! whose stdin, stdout and stderr are all piped or closed is started so: one that writes to an
//! inherited console needs one.

use std::process::Command;

/// Windows' `CREATE_NO_WINDOW` process creation flag.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `command` with no console window on Windows; elsewhere unchanged.
#[cfg_attr(not(windows), expect(clippy::missing_const_for_fn, reason = "`creation_flags` is not const"))]
pub fn windowless(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    command
}
