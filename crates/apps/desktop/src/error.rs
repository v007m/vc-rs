//! What can stop the app from starting. It never holds the launch URL or a token.

use std::io;

/// Why the app could not start.
#[derive(Debug, thiserror::Error)]
pub enum DesktopError {
    /// The async runtime could not start.
    #[error("cannot start the runtime: {0}")]
    Runtime(#[source] io::Error),
    /// The engine could not be built for the folder.
    #[error("cannot open the project: {0}")]
    Engine(#[from] vc_engine::EngineError),
    /// The project folder is not there, or is not a folder.
    #[error("the project folder does not exist")]
    NoFolder,
    /// The server could not listen on loopback.
    #[error("cannot serve the project: {0}")]
    Server(#[from] vc_server::ServerError),
    /// The server's page or its launch URL cannot be loaded.
    #[error("the server's page cannot load; rebuild the web UI with `pnpm -C web build`")]
    BadLaunch,
    /// The web UI was not built into this binary.
    #[error("this vc-desktop was built without the web UI; run `pnpm -C web build`, then build it again")]
    NoUi,
    /// The window or the event loop failed.
    #[error("the window failed: {0}")]
    Window(#[from] tauri::Error),
}
