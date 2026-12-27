//! The app and its one window (D1594, D1596). The window loads the launch URL and may go only
//! to the server this app bound: an `https:` link opens in the system browser, and every other
//! navigation, new window and download is refused. The page gets no IPC: there are no
//! capabilities and no commands, and the plugins are used from Rust only. What the window, the
//! menus and the system do becomes a lifecycle input.

use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{App, AppHandle, Manager as _, RunEvent, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;

use crate::lifecycle::Input;
use crate::navigation::{self, Navigation};
use crate::{links, menu};

/// The window's label.
pub const MAIN: &str = "main";

/// The app, with no window yet: the server binds once the app knows its data folder. A second
/// launch and the menus send `inputs`.
///
/// # Errors
///
/// [`tauri::Error`] when the app cannot be built.
pub fn app(inputs: &UnboundedSender<Input>) -> tauri::Result<App> {
    let (launched, chosen) = (inputs.clone(), inputs.clone());
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |_, args, cwd| {
            drop(launched.send(links::second_launch(&args, &cwd)));
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .menu(|app| menu::bar(app, &[]))
        .on_menu_event(move |app, event| menu::chosen(app, &event, &chosen))
        .build(tauri::generate_context!())
}

/// What the window is wired to.
pub struct Wiring {
    /// Where its page loads and its close button go: closing hides or quits as the lifecycle
    /// decides.
    pub inputs: UnboundedSender<Input>,
    /// The port of the server the app serves now, the only one the window may show. The shell
    /// sends a new bind's port before it loads that server's page (D1735).
    pub port: watch::Receiver<u16>,
}

/// Opens the window on `launch`, locked to the server `wiring` names. The window is never made
/// again: closing it is held, and a new server's port reaches its lock over `wiring.port`, so
/// the app never drops to no window, which the event loop would take for a quit.
///
/// # Errors
///
/// [`tauri::Error`] when the window cannot be made.
pub fn open(app: &AppHandle, launch: &Url, wiring: &Wiring) -> tauri::Result<()> {
    let (loaded, closing) = (wiring.inputs.clone(), wiring.inputs.clone());
    let (navigating, opening) = (wiring.port.clone(), wiring.port.clone());
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::External(launch.clone()))
        .title("Vibranium")
        .inner_size(1280.0, 820.0)
        .min_inner_size(760.0, 520.0)
        .on_navigation(move |url| allowed(url, *navigating.borrow()))
        .on_new_window(move |url, _| {
            // A window the page asks for is never opened here; an https link goes to the browser.
            let _ = allowed(&url, *opening.borrow());
            NewWindowResponse::Deny
        })
        .on_download(|_, _| false)
        .on_page_load(move |_, payload| {
            if payload.event() == PageLoadEvent::Finished {
                drop(loaded.send(Input::PageLoaded));
            }
        });
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(tauri::TitleBarStyle::Transparent).hidden_title(true);
    let window = builder.build()?;
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            drop(closing.send(Input::CloseRequested { schedules: false }));
        }
    });
    Ok(())
}

/// What the event loop's `event` asks of the lifecycle: a quit the system asked for goes
/// through the lifecycle, which stops the server first; the Dock icon shows the window.
pub fn on_event(event: &RunEvent, inputs: &UnboundedSender<Input>) {
    match event {
        RunEvent::ExitRequested { code: None, api, .. } => {
            api.prevent_exit();
            drop(inputs.send(Input::QuitRequested));
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => drop(inputs.send(Input::Show)),
        _ => {}
    }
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

/// Brings the window to the front, as a second launch, the tray and the Dock icon do (D1594).
pub fn focus(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        drop(window.unminimize());
        drop(window.show());
        drop(window.set_focus());
    }
}

/// Hides the window; the app runs on in the tray or the Dock (D1603).
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        drop(window.hide());
    }
}
