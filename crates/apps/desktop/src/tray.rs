//! The tray icon (D1603): Show Vibranium, Open Recent, how many runs are in flight, and Quit. Its
//! items are the menu bar's IDs, so the app's menu handler carries them out. On Linux the tray
//! needs libayatana-appindicator; without it there is no tray and the app runs on.

use std::path::PathBuf;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Wry};

use crate::menu::{self, QUIT, SHOW};

/// The tray icon's ID.
const TRAY: &str = "main";

/// The tray's disabled line that counts the runs in flight.
pub fn runs_label(runs: usize) -> String {
    match runs {
        0 => "No runs in progress".to_owned(),
        1 => "1 run in progress".to_owned(),
        _ => format!("{runs} runs in progress"),
    }
}

/// Puts the tray icon up, with the app's icon.
///
/// # Errors
///
/// [`tauri::Error`] when the tray or its menu cannot be made.
pub fn show(app: &AppHandle) -> tauri::Result<()> {
    let mut builder = TrayIconBuilder::with_id(TRAY).tooltip("Vibranium").menu(&tray_menu(app, &[], 0)?);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app).map(drop)
}

/// Shows `recent` and the count of `runs` in the tray's menu.
///
/// # Errors
///
/// [`tauri::Error`] when the menu cannot be made.
pub fn update(app: &AppHandle, recent: &[PathBuf], runs: usize) -> tauri::Result<()> {
    match app.tray_by_id(TRAY) {
        Some(tray) => tray.set_menu(Some(tray_menu(app, recent, runs)?)),
        None => Ok(()),
    }
}

fn tray_menu(app: &AppHandle, recent: &[PathBuf], runs: usize) -> tauri::Result<Menu<Wry>> {
    let show = MenuItem::with_id(app, SHOW, "Show Vibranium", true, None::<&str>)?;
    let count = MenuItem::with_id(app, "tray:runs", runs_label(runs), false, None::<&str>)?;
    let gap = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, QUIT.0, "Quit Vibranium", true, None::<&str>)?;
    Menu::with_items(app, &[&show, &menu::recent_menu(app, recent)?, &count, &gap, &quit])
}

#[cfg(test)]
mod tests {
    use super::runs_label;

    #[test]
    fn the_tray_counts_the_runs_in_flight() {
        assert_eq!(runs_label(0), "No runs in progress");
        assert_eq!(runs_label(1), "1 run in progress");
        assert_eq!(runs_label(4), "4 runs in progress");
    }
}
