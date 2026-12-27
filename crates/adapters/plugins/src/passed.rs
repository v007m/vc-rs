//! What a plugin's process is started with: its program, and only the [`PASSED_ENV`] variables,
//! read from this process or from the environment its host was given, such as the desktop's
//! login shell's (D1826). A bare program name is looked for on the `PATH` passed.

use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;

use tokio::process::Command;
use vc_interfaces::Environment;

use crate::confine::Entry;

/// The only environment variables a plugin's process gets: enough to find programs and a
/// temporary folder, never the run's secrets.
pub const PASSED_ENV: [&str; 9] =
    ["PATH", "HOME", "USER", "LANG", "TMPDIR", "TEMP", "TMP", "SYSTEMROOT", "USERPROFILE"];

/// The [`PASSED_ENV`] variables a plugin gets, by name.
pub type Passed = Vec<(&'static str, String)>;

/// The [`PASSED_ENV`] variables: `environment`'s, over this process's.
pub fn passed(environment: Option<&dyn Environment>) -> Passed {
    let read = |name: &str| environment.and_then(|given| given.var(name)).or_else(|| std::env::var(name).ok());
    PASSED_ENV.iter().filter_map(|name| read(name).map(|value| (*name, value))).collect()
}

/// The `PATH` in `passed`, where a bare program name is looked for.
pub fn search_path(passed: &Passed) -> OsString {
    passed.iter().find(|(name, _)| *name == "PATH").map(|(_, value)| OsString::from(value)).unwrap_or_default()
}

/// `entry` run in `dir` with only `passed`.
pub fn command((program, args): Entry, dir: &Path, passed: &Passed) -> Command {
    let mut command = Command::new(program);
    command.args(args).current_dir(dir).env_clear().envs(passed.iter().map(|(name, value)| (name, value)));
    command.kill_on_drop(true).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    command
}

#[cfg(test)]
mod tests {
    use vc_testkit::MemoryEnvironment;

    use super::{PASSED_ENV, passed, search_path};

    #[test]
    fn only_the_passed_names_are_read_from_the_given_environment_over_the_process() {
        let login = MemoryEnvironment::new(&[("PATH", "/login/bin"), ("HOME", "/home/me"), ("API_TOKEN", "secret")]);
        let got = passed(Some(&login));
        assert_eq!(got[..2], [("PATH", "/login/bin".to_owned()), ("HOME", "/home/me".to_owned())]);
        assert!(got.iter().all(|(name, _)| PASSED_ENV.contains(name)), "{got:?}");
        assert_eq!(search_path(&got), "/login/bin");
        let process = passed(None);
        assert_eq!(
            got[2..],
            process.iter().filter(|(name, _)| !["PATH", "HOME"].contains(name)).cloned().collect::<Vec<_>>()
        );
        assert_eq!(search_path(&Vec::new()), "");
    }

    #[test]
    fn without_one_the_process_environment_is_read() {
        let got = passed(None);
        assert!(got.iter().all(|(name, _)| PASSED_ENV.contains(name)));
        assert_eq!(
            got.iter().find(|(name, _)| *name == "PATH").map(|(_, path)| path.clone()),
            std::env::var("PATH").ok()
        );
    }
}
