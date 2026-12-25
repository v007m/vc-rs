//! Finding the project: from `--project <dir>` when given, else from the working folder; and
//! the folder relative paths and selectors start from.

use std::io::IsTerminal as _;
use std::path::{Path, PathBuf};

use vc_engine::{Engine, EngineBuilder};

use crate::Outcome;

/// The project's engine, and where relative paths start: the project root with `--project`,
/// else the working folder.
pub struct Located {
    pub engine: Engine,
    pub base: PathBuf,
}

/// The project at or above `project`, else at or above the working folder.
///
/// # Errors
///
/// [`Outcome::Helped`] when the folder does not exist, [`Outcome::Engine`] when no project
/// holds it; an `Err` when the working folder cannot be read.
pub fn locate(project: Option<&Path>) -> anyhow::Result<Result<Located, Outcome>> {
    locate_with(project, |builder| builder)
}

/// [`locate`], the engine's builder passed through `configure` first.
///
/// # Errors
///
/// As [`locate`].
pub fn locate_with(
    project: Option<&Path>,
    configure: fn(EngineBuilder) -> EngineBuilder,
) -> anyhow::Result<Result<Located, Outcome>> {
    let cwd = std::env::current_dir()?;
    let start = match project {
        Some(dir) if !cwd.join(dir).is_dir() => return Ok(Err(missing(dir))),
        Some(dir) => cwd.join(dir),
        None => cwd.clone(),
    };
    let builder = EngineBuilder::for_project(&start).map(configure).map(launcher);
    let engine = match builder.and_then(EngineBuilder::build) {
        Ok(engine) => engine,
        Err(error) => return Ok(Err(Outcome::Engine(error))),
    };
    let base = if project.is_some() { engine.root().to_path_buf() } else { cwd };
    Ok(Ok(Located { engine, base }))
}

/// As [`locate`], for a command that runs requests (`vc run`, `vc call`, `vc load`): a device
/// sign-in may show its code when a person is at the terminal.
///
/// # Errors
///
/// As [`locate`].
pub fn locate_signing_in(project: Option<&Path>) -> anyhow::Result<Result<Located, Outcome>> {
    locate_with(project, |builder| {
        let ci = std::env::var_os("CI");
        builder.device_sign_in(sign_in_allowed(std::io::stderr().is_terminal(), ci.as_deref()))
    })
}

/// Whether a device sign-in may prompt: stderr is a terminal and `CI` is unset or empty, which
/// catches CI systems that give the job a terminal.
fn sign_in_allowed(terminal: bool, ci: Option<&std::ffi::OsStr>) -> bool {
    terminal && ci.is_none_or(std::ffi::OsStr::is_empty)
}

/// As [`locate`], but with no project found the engine is rooted at the folder the search
/// started in, where the web UI's onboarding writes a new one (D716).
#[cfg_attr(not(feature = "web-ui"), expect(dead_code, reason = "only `vc ui` starts without a project"))]
pub fn locate_or_start(project: Option<&Path>) -> anyhow::Result<Result<Located, Outcome>> {
    match locate(project)? {
        Err(Outcome::Engine(vc_engine::EngineError::NoProject { .. })) => {
            let cwd = std::env::current_dir()?;
            let builder = project.map_or_else(EngineBuilder::scratchpad, |dir| Ok(EngineBuilder::new(cwd.join(dir))));
            Ok(builder
                .map(launcher)
                .and_then(EngineBuilder::build)
                .map(|engine| Located { engine, base: cwd })
                .map_err(Outcome::Engine))
        }
        other => Ok(other),
    }
}

/// `builder`, confining plugins on Linux through this program as their launcher (D254), as it
/// is when the program's path cannot be found; captured when `VC_CAPTURE` says (#187).
fn launcher(builder: EngineBuilder) -> EngineBuilder {
    let builder = match crate::capture::from_env() {
        Some(capture) => builder.capture(capture),
        None => builder,
    };
    match std::env::current_exe() {
        Ok(vc) => builder.plugin_launcher(vc),
        Err(_) => builder,
    }
}

/// The project root at or above `dir`, for commands that need only the folder.
///
/// # Errors
///
/// As [`locate`].
pub fn root(dir: &Path) -> anyhow::Result<Result<PathBuf, Outcome>> {
    Ok(locate(Some(dir))?.map(|located| located.engine.root().to_path_buf()))
}

fn missing(dir: &Path) -> Outcome {
    let help = "pass the folder that holds `vibranium.config.yaml`, or a folder inside it".to_owned();
    Outcome::Helped(format!("--project {}: no such folder", dir.display()), Some(help))
}

impl Located {
    /// Each path relative to the project root with `/` separators, resolved from the base.
    ///
    /// # Errors
    ///
    /// The path that is not a file or folder in the project.
    pub fn project_paths(&self, paths: &[PathBuf]) -> Result<Vec<String>, String> {
        paths.iter().map(|path| self.project_path(path)).collect()
    }

    /// `path` relative to the project root, when it is a file or folder in the project.
    pub fn project_path(&self, path: &Path) -> Result<String, String> {
        self.engine.project_path(&self.base, path).ok_or_else(|| {
            format!("{}: not a file or folder in the project at {}", path.display(), self.engine.root().display())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::sign_in_allowed;

    #[test]
    fn a_device_sign_in_prompts_only_at_a_terminal_outside_ci() {
        assert!(sign_in_allowed(true, None));
        assert!(sign_in_allowed(true, Some(OsStr::new(""))));
        assert!(!sign_in_allowed(true, Some(OsStr::new("true"))));
        assert!(!sign_in_allowed(false, None));
    }
}
