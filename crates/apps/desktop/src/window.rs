//! The app and its one window (D1594, D1596). The window loads the launch URL and may go only
//! to the server this app bound: an `https:` link opens in the system browser, and every other
//! navigation, new window and download is refused. The page gets no IPC: there are no
//! capabilities and no commands, and the plugins are used from Rust only.

use tauri::webview::NewWindowResponse;
use tauri::{App, AppHandle, Manager as _, Url, WebviewUrl, WebviewWindowBuilder};

use crate::menu;
use crate::navigation::{self, Navigation};
use crate::serve::Serving;

/// The window's label.
pub const MAIN: &str = "main";

/// The app, with no window yet: the server binds once the app knows its data folder.
///
/// # Errors
///
/// [`tauri::Error`] when the app cannot be built.
pub fn app() -> tauri::Result<App> {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| focus(app)))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .menu(menu::bar)
        .on_menu_event(|app, event| menu::chosen(app, &event))
        .build(tauri::generate_context!())
}

/// Opens the window on `serving`'s launch URL, locked to its server.
///
/// # Errors
///
/// [`tauri::Error`] when the window cannot be made.
pub fn open(app: &App, serving: &Serving) -> tauri::Result<()> {
    let port = serving.port;
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::External(serving.launch.clone()))
        .title("Vibranium")
        .inner_size(1280.0, 820.0)
        .min_inner_size(760.0, 520.0)
        .on_navigation(move |url| allowed(url, port))
        .on_new_window(move |url, _| {
            // A window the page asks for is never opened here; an https link goes to the browser.
            let _ = allowed(&url, port);
            NewWindowResponse::Deny
        })
        .on_download(|_, _| false);
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(tauri::TitleBarStyle::Transparent).hidden_title(true);
    builder.build().map(drop)
}

/// Whether the window may show `url`; an `https:` link is opened in the system browser instead.
fn allowed(url: &Url, port: u16) -> bool {
    match navigation::decide(url, port) {
        Navigation::Allow => true,
        Navigation::OpenOutside => {
            drop(tauri_plugin_opener::open_url(url.as_str(), None::<&str>));
            false
        }
        Navigation::Refuse => false,
    }
}

/// Brings the window to the front, as a second launch does (D1594).
fn focus(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        drop(window.unminimize());
        drop(window.show());
        drop(window.set_focus());
    }
}
