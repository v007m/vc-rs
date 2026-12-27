//! The native menus (D1597, D1598). An item that acts on the page sends it one palette ID as a
//! `vc:command` event through the webview's native eval; the page ignores IDs it does not know
//! and still has no way to call the shell. The page's own chords are never accelerators. The
//! shell's own items are a table from menu ID to [`Action`], shared with the tray.

use std::path::{Path, PathBuf};

use tauri::menu::{AboutMetadata, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager as _, Wry};
use tokio::sync::mpsc::UnboundedSender;

use crate::deep_link::View;
use crate::lifecycle::{Input, Request};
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

/// Which folder picker an item shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// File › Open Project….
    Open,
    /// File › New Project…: a folder to set up, which the onboarding then initialises (D716).
    New,
}

/// What a chosen menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action<'a> {
    /// Sends the page this palette ID.
    Page(&'a str),
    /// Opens the recent project at this index.
    Recent(usize),
    /// Opens the Scratch Pad (D1684).
    Scratchpad,
    /// Shows a folder picker, then opens the folder.
    Pick(Pick),
    /// Closes the window, which hides or quits as the lifecycle says.
    Close,
    /// Quits, asking first when runs are in flight.
    Quit,
    /// Asks GitHub for a newer release.
    Updates,
    /// Shows the window.
    Show,
    /// Opens this page in the system browser.
    Browse(&'static str),
}

/// A menu ID that is a page item's, by prefix.
const PAGE: &str = "page:";
/// A menu ID that is a recent project's, by prefix, then its index.
pub const RECENT: &str = "recent:";
/// File › Scratch Pad, also pinned first in Open Recent (D1684).
const SCRATCHPAD: &str = "file:scratchpad";
/// File › Open Project….
pub const OPEN: (&str, &str) = ("file:open", "CmdOrCtrl+O");
/// File › New Project….
const NEW: &str = "file:new";
/// File › Close Window, on ⇧⌘W: ⌘W is the page's tab close (D493), and the standard item takes it.
pub const CLOSE: (&str, &str) = ("file:close", "CmdOrCtrl+Shift+W");
/// Quit, the shell's own item, so a quit with runs in flight can ask first.
pub const QUIT: (&str, &str) = ("app:quit", "CmdOrCtrl+Q");
/// Help › Check for Updates….
const UPDATES: &str = "help:updates";
/// The tray's Show Vibranium.
pub const SHOW: &str = "tray:show";
/// Help › Documentation.
const DOCS: (&str, &str) = ("help:docs", "https://v007m.github.io/vc-rs/");
/// Help › Report an Issue.
const ISSUES: (&str, &str) = ("help:issue", "https://github.com/v007m/vc-rs/issues/new");

/// The shell's own items, by menu ID: a registry, not a string `match`.
const SHELL: [(&str, Action<'static>); 9] = [
    (SCRATCHPAD, Action::Scratchpad),
    (OPEN.0, Action::Pick(Pick::Open)),
    (NEW, Action::Pick(Pick::New)),
    (CLOSE.0, Action::Close),
    (QUIT.0, Action::Quit),
    (UPDATES, Action::Updates),
    (SHOW, Action::Show),
    (DOCS.0, Action::Browse(DOCS.1)),
    (ISSUES.0, Action::Browse(ISSUES.1)),
];

/// What the item with menu ID `id` does; `None` for an item with no action of the shell's.
pub fn action(id: &str) -> Option<Action<'_>> {
    if let Some(command) = id.strip_prefix(PAGE) {
        return Some(Action::Page(command));
    }
    if let Some(index) = id.strip_prefix(RECENT) {
        return index.parse().ok().map(Action::Recent);
    }
    SHELL.iter().find(|(known, _)| *known == id).map(|(_, action)| *action)
}

/// The app's menu bar, with `recent` in File › Open Recent.
///
/// # Errors
///
/// [`tauri::Error`] when a menu cannot be made.
pub fn bar(app: &AppHandle, recent: &[PathBuf]) -> tauri::Result<Menu<Wry>> {
    let minimize = PredefinedMenuItem::minimize(app, None)?;
    let window = Submenu::with_items(app, "Window", true, &[&minimize, &PredefinedMenuItem::maximize(app, None)?])?;
    Menu::with_items(app, &[&main(app)?, &file(app, recent)?, &edit(app)?, &view(app)?, &window, &help(app)?])
}

/// File › Open Recent: the Scratch Pad pinned first (D1684), then `recent`, newest first, or one
/// disabled line when there is none.
///
/// # Errors
///
/// [`tauri::Error`] when the menu cannot be made.
pub fn recent_menu(app: &AppHandle, recent: &[PathBuf]) -> tauri::Result<Submenu<Wry>> {
    let pinned = MenuItem::with_id(app, SCRATCHPAD, "Scratch Pad", true, None::<&str>)?;
    let gap = PredefinedMenuItem::separator(app)?;
    let mut items = Vec::new();
    for (index, path) in recent.iter().enumerate() {
        items.push(MenuItem::with_id(app, format!("{RECENT}{index}"), recent_label(path), true, None::<&str>)?);
    }
    if items.is_empty() {
        items.push(MenuItem::with_id(app, "recent:none", "No Recent Projects", false, None::<&str>)?);
    }
    let mut refs: Vec<&dyn IsMenuItem<Wry>> = vec![&pinned, &gap];
    refs.extend(items.iter().map(|item| item as &dyn IsMenuItem<Wry>));
    Submenu::with_items(app, "Open Recent", true, &refs)
}

/// A recent project as Open Recent lists it: its folder's name, then the folder it is in.
pub fn recent_label(path: &Path) -> String {
    let name = path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned());
    path.parent().map_or_else(|| name.clone(), |parent| format!("{name} \u{2014} {}", parent.display()))
}

/// The app menu: About, Settings…, Quit.
fn main(app: &AppHandle) -> tauri::Result<Submenu<Wry>> {
    let about = PredefinedMenuItem::about(app, None, Some(AboutMetadata::default()))?;
    let settings = page(app, SETTINGS)?;
    let (first, second) = (PredefinedMenuItem::separator(app)?, PredefinedMenuItem::separator(app)?);
    let quit = MenuItem::with_id(app, QUIT.0, "Quit Vibranium", true, Some(QUIT.1))?;
    Submenu::with_items(app, "Vibranium", true, &[&about, &first, &settings, &second, &quit])
}

/// File: Scratch Pad, Open Project…, New Project…, Open Recent, Close Window.
fn file(app: &AppHandle, recent: &[PathBuf]) -> tauri::Result<Submenu<Wry>> {
    let scratchpad = MenuItem::with_id(app, SCRATCHPAD, "Scratch Pad", true, None::<&str>)?;
    let open = MenuItem::with_id(app, OPEN.0, "Open Project…", true, Some(OPEN.1))?;
    let new = MenuItem::with_id(app, NEW, "New Project…", true, None::<&str>)?;
    let gap = PredefinedMenuItem::separator(app)?;
    let close = MenuItem::with_id(app, CLOSE.0, "Close Window", true, Some(CLOSE.1))?;
    let items: [&dyn IsMenuItem<Wry>; 6] = [&scratchpad, &open, &new, &recent_menu(app, recent)?, &gap, &close];
    Submenu::with_items(app, "File", true, &items)
}

/// View: the spaces, then the palette.
fn view(app: &AppHandle) -> tauri::Result<Submenu<Wry>> {
    let items: Vec<MenuItem<Wry>> = VIEW.iter().map(|item| page(app, *item)).collect::<tauri::Result<_>>()?;
    let gap = PredefinedMenuItem::separator(app)?;
    Submenu::with_items(app, "View", true, &[&items[0], &items[1], &items[2], &items[3], &gap, &items[4]])
}

/// Help: the docs and the issue tracker in the system browser, and Check for Updates….
fn help(app: &AppHandle) -> tauri::Result<Submenu<Wry>> {
    let docs = MenuItem::with_id(app, DOCS.0, "Documentation", true, None::<&str>)?;
    let issue = MenuItem::with_id(app, ISSUES.0, "Report an Issue", true, None::<&str>)?;
    let gap = PredefinedMenuItem::separator(app)?;
    let updates = MenuItem::with_id(app, UPDATES, "Check for Updates…", true, None::<&str>)?;
    Submenu::with_items(app, "Help", true, &[&docs, &issue, &gap, &updates])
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
    let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|item| item as &dyn IsMenuItem<Wry>).collect();
    Submenu::with_items(app, "Edit", true, &refs)
}

fn page(app: &AppHandle, item: PageItem) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, format!("{PAGE}{}", item.command), item.label, true, item.accelerator)
}

/// Carries out the menu item `event` names, sending the lifecycle what it must decide.
pub fn chosen(app: &AppHandle, event: &MenuEvent, inputs: &UnboundedSender<Input>) {
    let Some(action) = action(event.id().as_ref()) else { return };
    let window = app.get_webview_window(MAIN);
    let input = match action {
        Action::Page(command) => {
            drop(window.map(|window| window.eval(script(command))));
            None
        }
        Action::Close => {
            drop(window.map(|window| window.close()));
            None
        }
        Action::Browse(url) => {
            drop(tauri_plugin_opener::open_url(url, None::<&str>));
            None
        }
        Action::Pick(pick) => {
            picked(inputs.clone(), pick, None);
            None
        }
        Action::Recent(index) => Some(Input::Recent { index, view: None }),
        Action::Scratchpad => Some(Input::Open(Request::scratchpad(None))),
        Action::Quit => Some(Input::QuitRequested),
        Action::Updates => Some(Input::CheckUpdates),
        Action::Show => Some(Input::Show),
    };
    if let Some(input) = input {
        drop(inputs.send(input));
    }
}

/// Shows the folder picker for `pick` and opens the folder chosen, if any, then `view` in it.
pub fn picked(inputs: UnboundedSender<Input>, pick: Pick, view: Option<View>) {
    let title = if pick == Pick::Open { "Open a Vibranium project" } else { "Choose a folder for the new project" };
    tauri::async_runtime::spawn(async move {
        let dialog = rfd::AsyncFileDialog::new().set_title(title).set_can_create_directories(true);
        if let Some(folder) = dialog.pick_folder().await {
            let request = Request { view, ..Request::chosen(folder.path().to_path_buf()) };
            drop(inputs.send(Input::Open(request)));
        }
    });
}

/// The fixed script that hands the page `command`; the ID is written as a JSON string.
pub fn script(command: &str) -> String {
    let detail = serde_json::to_string(command).unwrap_or_default();
    format!("window.dispatchEvent(new CustomEvent('vc:command', {{detail: {detail}}}))")
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
