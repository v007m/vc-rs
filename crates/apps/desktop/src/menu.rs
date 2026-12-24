//! The native menus (D1597, D1598). An item that acts on the page sends it one palette ID as a
//! `vc:command` event through the webview's native eval; the page ignores IDs it does not know
//! and still has no way to call the shell. The page's own chords are never accelerators.

use tauri::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager as _, Wry};

use crate::window::MAIN;

/// An item that sends the page a palette ID.
#[derive(Debug, Clone, Copy)]
pub struct PageItem {
    /// The item's label.
    pub label: &'static str,
    /// Its accelerator, if any.
    pub accelerator: Option<&'static str>,
    /// The palette ID it sends (`web/src/lib/shell/commands.ts`, `palette.ts`).
    pub command: &'static str,
}

/// View: the spaces in rail order, ⌘1–⌘4 as the page binds them, then the palette.
pub const VIEW: [PageItem; 5] = [
    PageItem { label: "Client", accelerator: Some("CmdOrCtrl+1"), command: "client:/client" },
    PageItem { label: "Tests", accelerator: Some("CmdOrCtrl+2"), command: "tests:/tests" },
    PageItem { label: "Runs", accelerator: Some("CmdOrCtrl+3"), command: "runs:/runs" },
    PageItem { label: "Agents", accelerator: Some("CmdOrCtrl+4"), command: "agents:/agents" },
    PageItem { label: "Command Palette", accelerator: Some("CmdOrCtrl+K"), command: "shell:palette" },
];

/// App › Settings…, the page's Settings space.
pub const SETTINGS: PageItem =
    PageItem { label: "Settings…", accelerator: Some("CmdOrCtrl+,"), command: "settings:/settings" };

/// A menu ID that is a page item's, by prefix.
const PAGE: &str = "page:";
/// File › Close Window, on ⇧⌘W: ⌘W is the page's tab close (D493), and the standard item takes it.
const CLOSE: (&str, &str) = ("file:close", "CmdOrCtrl+Shift+W");
/// Help › Documentation.
const DOCS: (&str, &str) = ("help:docs", "https://v007m.github.io/vc-rs/");
/// Help › Report an Issue.
const ISSUES: (&str, &str) = ("help:issue", "https://github.com/v007m/vc-rs/issues/new");

/// The app's menu bar.
///
/// # Errors
///
/// [`tauri::Error`] when a menu cannot be made.
pub fn bar(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let close = MenuItem::with_id(app, CLOSE.0, "Close Window", true, Some(CLOSE.1))?;
    let file = Submenu::with_items(app, "File", true, &[&close])?;
    let minimize = PredefinedMenuItem::minimize(app, None)?;
    let window = Submenu::with_items(app, "Window", true, &[&minimize, &PredefinedMenuItem::maximize(app, None)?])?;
    Menu::with_items(app, &[&main(app)?, &file, &edit(app)?, &view(app)?, &window, &help(app)?])
}

/// The app menu: About, Settings…, Quit.
fn main(app: &AppHandle) -> tauri::Result<Submenu<Wry>> {
    let about = PredefinedMenuItem::about(app, None, Some(AboutMetadata::default()))?;
    let settings = page(app, SETTINGS)?;
    let (first, second) = (PredefinedMenuItem::separator(app)?, PredefinedMenuItem::separator(app)?);
    let quit = PredefinedMenuItem::quit(app, None)?;
    Submenu::with_items(app, "Vibranium", true, &[&about, &first, &settings, &second, &quit])
}

/// View: the spaces, then the palette.
fn view(app: &AppHandle) -> tauri::Result<Submenu<Wry>> {
    let items: Vec<MenuItem<Wry>> = VIEW.iter().map(|item| page(app, *item)).collect::<tauri::Result<_>>()?;
    let gap = PredefinedMenuItem::separator(app)?;
    Submenu::with_items(app, "View", true, &[&items[0], &items[1], &items[2], &items[3], &gap, &items[4]])
}

/// Help: the docs and the issue tracker, in the system browser.
fn help(app: &AppHandle) -> tauri::Result<Submenu<Wry>> {
    let docs = MenuItem::with_id(app, DOCS.0, "Documentation", true, None::<&str>)?;
    let issue = MenuItem::with_id(app, ISSUES.0, "Report an Issue", true, None::<&str>)?;
    Submenu::with_items(app, "Help", true, &[&docs, &issue])
}

/// Edit's standard roles, which `WKWebView` needs for copy and paste.
fn edit(app: &AppHandle) -> tauri::Result<Submenu<Wry>> {
    let items = [
        PredefinedMenuItem::undo(app, None)?,
        PredefinedMenuItem::redo(app, None)?,
        PredefinedMenuItem::separator(app)?,
        PredefinedMenuItem::cut(app, None)?,
        PredefinedMenuItem::copy(app, None)?,
        PredefinedMenuItem::paste(app, None)?,
        PredefinedMenuItem::select_all(app, None)?,
    ];
    Submenu::with_items(
        app,
        "Edit",
        true,
        &[&items[0], &items[1], &items[2], &items[3], &items[4], &items[5], &items[6]],
    )
}

fn page(app: &AppHandle, item: PageItem) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, format!("{PAGE}{}", item.command), item.label, true, item.accelerator)
}

/// Carries out the menu item `event` names.
pub fn chosen(app: &AppHandle, event: &MenuEvent) {
    let id = event.id().as_ref();
    let window = app.get_webview_window(MAIN);
    if let Some(command) = id.strip_prefix(PAGE) {
        if let Some(window) = window {
            drop(window.eval(script(command)));
        }
    } else if id == CLOSE.0 {
        if let Some(window) = window {
            drop(window.close());
        }
    } else if let Some((_, url)) = [DOCS, ISSUES].into_iter().find(|(known, _)| *known == id) {
        drop(tauri_plugin_opener::open_url(url, None::<&str>));
    }
}

/// The fixed script that hands the page `command`; the ID is written as a JSON string.
pub fn script(command: &str) -> String {
    let detail = serde_json::to_string(command).unwrap_or_default();
    format!("window.dispatchEvent(new CustomEvent('vc:command', {{detail: {detail}}}))")
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
