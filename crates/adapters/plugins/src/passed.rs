//! What a plugin's process is started with: its program, and only the [`PASSED_ENV`] variables,
//! read from this process or from the environment its host was given, such as the desktop's
//! login shell's (D1826). A bare program name is looked for on the `PATH` passed.

use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;
use vc_interfaces::Environment;

use crate::confine::{Entry, real};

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

/// The names in [`PASSED_ENV`] that name a temporary folder.
const TEMPORARY: [&str; 3] = ["TMPDIR", "TEMP", "TMP"];

/// The names in [`PASSED_ENV`] that name the home folder.
const HOMES: [&str; 2] = ["HOME", "USERPROFILE"];

/// Folders a temporary folder named anywhere inside is taken as one (D1841).
const SYSTEM_TEMPORARY: [&str; 3] = ["/tmp", "/var/tmp", "/var/folders"];

/// The last names a temporary folder elsewhere may have, in any case (D1841).
const TEMPORARY_NAMES: [&str; 3] = ["tmp", "temp", ".tmp"];

/// The temporary folders a plugin started with `passed` may write (D1837): this process's, and
/// the absolute ones `passed` names, which can differ when they come from the login shell, each
/// only when it is a [`temporary_folder`], links resolved (D1841). One that is not is left out.
pub fn temporary(passed: &Passed) -> Vec<PathBuf> {
    let homes: Vec<PathBuf> = named(passed, &HOMES).chain(std::env::home_dir()).map(|home| real(&home)).collect();
    let system: Vec<PathBuf> =
        SYSTEM_TEMPORARY.iter().map(PathBuf::from).chain([std::env::temp_dir()]).map(|folder| real(&folder)).collect();
    let given = named(passed, &TEMPORARY).filter(|folder| folder.is_absolute()).map(|folder| real(&folder));
    let safe = given.filter(|folder| temporary_folder(folder, &homes, &system));
    std::iter::once(std::env::temp_dir()).chain(safe).collect()
}

/// The folders `passed` gives the variables in `names`.
fn named<'a>(passed: &'a Passed, names: &'a [&str]) -> impl Iterator<Item = PathBuf> + 'a {
    passed.iter().filter(|(name, _)| names.contains(name)).map(|(_, value)| PathBuf::from(value))
}

/// Whether `folder` may be written as a temporary folder (D1841): written plainly, not a root,
/// not one of `homes` nor a folder holding one, and inside one of the `system` temporary folders
/// or named like one (`tmp`, `temp`, `.tmp`). A login shell's `TMP=$HOME` would open the home.
fn temporary_folder(folder: &Path, homes: &[PathBuf], system: &[PathBuf]) -> bool {
    let plain = folder
        .components()
        .all(|part| matches!(part, Component::Prefix(_) | Component::RootDir | Component::Normal(_)));
    let holds_home = homes.iter().any(|home| home.starts_with(folder));
    let name = folder.file_name().and_then(OsStr::to_str);
    let named = name.is_some_and(|name| TEMPORARY_NAMES.iter().any(|known| name.eq_ignore_ascii_case(known)));
    let inside = system.iter().any(|temporary| folder.starts_with(temporary));
    plain && folder.parent().is_some() && !holds_home && (named || inside)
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

    use std::path::Path;

    use super::{PASSED_ENV, passed, search_path, temporary, temporary_folder};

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
    fn the_temporary_folders_are_this_process_s_and_the_absolute_ones_passed() {
        let login = std::path::absolute("/login/tmp").unwrap();
        let shown = login.display().to_string();
        let passed =
            vec![("PATH", shown.clone()), ("TMPDIR", shown.clone()), ("TEMP", "tmp".to_owned()), ("TMP", shown)];
        assert_eq!(temporary(&passed), [std::env::temp_dir(), login.clone(), login]);
        assert_eq!(temporary(&Vec::new()), [std::env::temp_dir()]);
        assert_eq!(temporary(&vec![("HOME", "/".to_owned())]), [std::env::temp_dir()]);
    }

    #[test]
    fn a_login_temporary_folder_that_would_open_the_home_or_a_root_is_left_out() {
        let home = std::path::absolute("/no-such-home/me").unwrap();
        let shown = home.display().to_string();
        let passed = vec![("HOME", shown.clone()), ("TMPDIR", shown.clone()), ("TMP", shown)];
        assert_eq!(temporary(&passed), [std::env::temp_dir()]);
        let at = |text: &str| std::path::absolute(text).unwrap();
        let (homes, system) = ([at("/Users/me")], [at("/private/var/folders"), at("/tmp")]);
        let safe = |text: &str| temporary_folder(&at(text), &homes, &system);
        for refused in ["/Users/me", "/", "/Users", "/Users/me/stuff", "/data"] {
            assert!(!safe(refused), "{refused}");
        }
        for allowed in ["/Users/me/.tmp", "/private/var/folders/ab/xy/T", "/tmp/build", "/data/Temp", "/data/TMP"] {
            assert!(safe(allowed), "{allowed}");
        }
        assert!(!temporary_folder(Path::new("/tmp/../Users/me"), &homes, &system), "written plainly only");
        assert!(!temporary_folder(&at("/Users/me/.tmp"), &[at("/Users/me/.tmp")], &system), "the home itself");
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
