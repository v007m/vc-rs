//! `vc-desktop` (#98, D1590–D1612): the web UI in a native window, with the engine, its
//! scheduler, MCP and the web server in this process on one runtime, served on `127.0.0.1`
//! only. The window shows the page `vc ui` serves; the shell has no IPC with it. One shell task
//! owns the server and carries out the lifecycle's commands (D1594).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod deep_link;
mod error;
mod lifecycle;
mod links;
mod login_env;
mod menu;
mod navigation;
mod notify;
mod paths;
mod prompts;
mod requests;
mod serve;
mod shell;
mod state;
mod tray;
mod unsaved;
mod window;

use std::path::PathBuf;
use std::process::ExitCode;

use crate::error::DesktopError;
use crate::shell::{Shell, Start};

fn main() -> ExitCode {
    // Started as the Linux plugin launcher, it is one and nothing else (D1606).
    if let Some(failure) = vc_engine::launch_plugin(std::env::args_os()) {
        eprintln!("error: {failure}");
        return ExitCode::from(70);
    }
    // Started as the login-shell probe, it becomes the shell (D1827).
    if let Some(failure) = login_env::probe(std::env::args_os()) {
        eprintln!("vc-desktop: {failure}");
        return ExitCode::from(70);
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vc-desktop: {error}");
            cannot_start(&error);
            ExitCode::FAILURE
        }
    }
}

/// Serves the folder it was given, else the last place, else the Scratch Pad (D1684), and shows
/// it until the app quits; the shell stops the server gracefully before the app exits. No
/// folder picker shows at start.
fn run() -> Result<(), DesktopError> {
    // The login shell is asked while the runtime and the app start: it may take up to its limit
    // (D1605).
    let login = std::thread::spawn(|| login_env::read(login_env::LIMIT));
    let folder = folder(std::env::args_os().skip(1).map(PathBuf::from));
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(DesktopError::Runtime)?;
    tauri::async_runtime::set(runtime.handle().clone());
    let (inputs, received) = tokio::sync::mpsc::unbounded_channel();
    let app = window::app(&inputs)?;
    let login = login.join().ok().flatten();
    let (shell, lifecycle) = Shell::start(&app, &runtime, Start { folder, login, inputs: inputs.clone() })?;
    runtime.spawn(shell.run(lifecycle, received));
    app.run(move |_, event| window::on_event(&event, &inputs));
    Ok(())
}

/// Says why the app cannot start in a native dialog, as an app started from the Dock has no
/// terminal to print to (D1822).
fn cannot_start(error: &DesktopError) {
    let prompt = prompts::cannot_start(&error.to_string());
    drop(
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(&prompt.title)
            .set_description(&prompt.description)
            .set_buttons(rfd::MessageButtons::OkCustom(prompt.yes.to_owned()))
            .show(),
    );
}

/// The first of `args` that is a folder: the project the app was started with, if any.
fn folder(mut args: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    args.find(|path| path.is_dir())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::folder;

    #[test]
    fn the_first_argument_that_is_a_folder_is_the_project() {
        let project = tempfile::tempdir().unwrap();
        let file = project.path().join("notes.txt");
        std::fs::write(&file, "").unwrap();
        let args = [PathBuf::from("--flag"), file, project.path().to_path_buf()];
        assert_eq!(folder(args.into_iter()), Some(project.path().to_path_buf()));
        assert_eq!(folder([PathBuf::from("/no/such/vc-folder")].into_iter()), None);
        assert_eq!(folder(std::iter::empty()), None);
    }
}
