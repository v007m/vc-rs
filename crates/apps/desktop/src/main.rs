//! `vc-desktop` (#98, D1590–D1612): the web UI in a native window, with the engine, its
//! scheduler, MCP and the web server in this process on one runtime, served on `127.0.0.1`
//! only. The window shows the page `vc ui` serves; the shell has no IPC with it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod error;
mod login_env;
mod menu;
mod navigation;
mod notify;
mod serve;
mod state;
mod window;

use std::path::PathBuf;
use std::process::ExitCode;

use tauri::{Manager as _, RunEvent};

use crate::error::DesktopError;

fn main() -> ExitCode {
    // Started as the Linux plugin launcher, it is one and nothing else (D1606).
    if let Some(failure) = vc_engine::launch_plugin(std::env::args_os()) {
        eprintln!("error: {failure}");
        return ExitCode::from(70);
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vc-desktop: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Serves the project and shows it until the app quits, then stops the server gracefully.
fn run() -> Result<(), DesktopError> {
    // The login shell is asked while the folder is picked: it may take up to its limit (D1605).
    let login = std::thread::spawn(|| login_env::read(login_env::LIMIT));
    let folder = folder().ok_or(DesktopError::NoFolder)?;
    let login = login.join().ok().flatten();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(DesktopError::Runtime)?;
    tauri::async_runtime::set(runtime.handle().clone());
    let app = window::app()?;
    let data = app.path().app_data_dir()?;
    let mut remembered = state::load(&data);
    let engine = serve::engine(&folder, login)?;
    remembered.opened(engine.root());
    let (serving, notices) = serve::start(&runtime, engine, serve::free(remembered.port))?;
    remembered.port = Some(serving.port);
    if let Err(error) = state::save(&data, &remembered) {
        eprintln!("vc-desktop: cannot save the recent projects: {error}");
    }
    window::open(&app, &serving)?;
    notify::post(app.handle().clone(), notices);
    let mut serving = Some(serving);
    app.run(move |_, event| {
        if matches!(event, RunEvent::Exit)
            && let Some(serving) = serving.take()
        {
            serving.stop(&runtime);
        }
    });
    Ok(())
}

/// The project folder: the first argument that is a folder, else one the user picks.
fn folder() -> Option<PathBuf> {
    let given = std::env::args_os().skip(1).map(PathBuf::from).find(|path| path.is_dir());
    given.or_else(|| rfd::FileDialog::new().set_title("Open a Vibranium project").pick_folder())
}
