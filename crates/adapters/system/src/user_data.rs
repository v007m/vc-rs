//! The user data folder and the Scratch Pad in it (D1681, D1682): where the Client keeps what it
//! saves when no project is open.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use vc_interfaces::Environment;

/// The bundle id the desktop app's data folder is named after (D1607); `vc ui` uses the same.
pub const BUNDLE_ID: &str = "io.github.v007m.vibranium";

/// The config vc seeds the Scratch Pad with, once.
const SEED: &str = "\
# Your Scratch Pad: requests saved without a project. Vibranium manages this folder.
syntaxVersion: 2
project: Scratch Pad
profiles:
  - id: local
    default: true
";

/// The operating systems whose data folders differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Os {
    Mac,
    Windows,
    Other,
}

impl Os {
    const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Other
        }
    }
}

/// The per-user data folder, `<data>`.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct UserData;

impl UserData {
    /// The Scratch Pad's folder inside the user data folder.
    pub const SCRATCHPAD: &str = "scratchpad";

    /// `<data>` on this OS: `~/Library/Application Support/<bundle>` on macOS,
    /// `%APPDATA%\<bundle>` on Windows, else `$XDG_DATA_HOME/<bundle>` or
    /// `~/.local/share/<bundle>`; `None` when `environment` names no such folder.
    #[must_use]
    pub fn default_path(environment: &dyn Environment) -> Option<PathBuf> {
        data_folder(Os::current(), environment)
    }

    /// The Scratch Pad in `data`: made (`0700` on Unix, as is `data`) when missing, and its
    /// config seeded with `create_new`, so an edited config is never overwritten.
    ///
    /// # Errors
    ///
    /// The I/O error when the folder cannot be made or the config cannot be written.
    pub fn scratchpad(data: &Path) -> io::Result<PathBuf> {
        let folder = data.join(Self::SCRATCHPAD);
        private_folder(data)?;
        private_folder(&folder)?;
        seed(&folder.join(vc_model::CONFIG_FILES[0]))?;
        Ok(folder)
    }
}

fn data_folder(os: Os, environment: &dyn Environment) -> Option<PathBuf> {
    let set = |name: &str| environment.var(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let folder = match os {
        Os::Mac => set("HOME").map(|home| home.join("Library").join("Application Support")),
        Os::Windows => set("APPDATA"),
        Os::Other => set("XDG_DATA_HOME").or_else(|| set("HOME").map(|home| home.join(".local").join("share"))),
    }?;
    Some(folder.join(BUNDLE_ID))
}

fn private_folder(folder: &Path) -> io::Result<()> {
    if folder.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    restrict(folder)
}

#[cfg(unix)]
fn restrict(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn restrict(_folder: &Path) -> io::Result<()> {
    Ok(())
}

fn seed(config: &Path) -> io::Result<()> {
    match OpenOptions::new().write(true).create_new(true).open(config) {
        Ok(mut file) => file.write_all(SEED.as_bytes()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "user_data_tests.rs"]
mod tests;
