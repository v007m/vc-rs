//! The project's engine and server, in this process (D1591): the engine service with the
//! scheduler, MCP over HTTP and the web UI, on `127.0.0.1` only, as `vc ui` serves them. The
//! launch URL stays in this process: it is handed to the window and never printed or logged
//! (D1593).

use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::sync::Arc;

use tauri::Url;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use vc_engine::{Engine, EngineBuilder, EngineError};
use vc_mcp::VcServer;
use vc_server::{EmbeddedUi, EngineApi, RunNotice, ServerBuilder, ServerError};

use crate::error::DesktopError;
use crate::login_env::LoginVars;

/// The server, serving until it is stopped. It has no `Debug`: the launch URL holds the token.
pub struct Serving {
    /// The URL that signs the window in, once.
    pub launch: Url,
    /// The port it listens on.
    pub port: u16,
    /// The engine it serves, for what the shell asks of the project itself.
    pub engine: Arc<Engine>,
    stop: oneshot::Sender<()>,
    served: JoinHandle<Result<(), ServerError>>,
}

impl Serving {
    /// Stops the server and waits for it: open streams end, runs are interrupted so their
    /// cleanups run, and the requests in flight get the server's grace (D485, D551).
    pub async fn stop(self) {
        let _ = self.stop.send(());
        drop(self.served.await);
    }
}

/// The engine for the project at or above `folder`, else for `folder` itself, where the
/// onboarding writes one (D716), with the login shell's variables `login` over the process's
/// (D1605). Plugins on Linux are confined through this program (D1606).
///
/// # Errors
///
/// [`EngineError`] when the folder cannot be opened.
pub fn engine(folder: &Path, login: Option<LoginVars>) -> Result<Engine, EngineError> {
    let builder = EngineBuilder::for_project(folder).unwrap_or_else(|_| EngineBuilder::new(folder.to_path_buf()));
    let builder = match login {
        Some(vars) => builder.login_environment(vars),
        None => builder,
    };
    let builder = match std::env::current_exe() {
        Ok(program) => builder.plugin_launcher(program),
        Err(_) => builder,
    };
    builder.build()
}

/// `preferred` when it is free on loopback, else 0, for any free port (D1595).
pub fn free(preferred: Option<u16>) -> u16 {
    preferred.filter(|port| TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).is_ok()).unwrap_or(0)
}

/// How many run notices may wait for the notifier before the newest are dropped (D1600).
const NOTICES: usize = 64;

/// Serves `engine` on `127.0.0.1:port` (a free port when 0) with tasks on `runtime`, and the
/// notices of the runs it starts.
///
/// # Errors
///
/// [`DesktopError::NoUi`] when the web UI was not built in, [`DesktopError::Server`] when the
/// port cannot be listened on, [`DesktopError::BadLaunch`] when the page cannot load.
pub async fn start(
    runtime: &Handle,
    engine: Engine,
    port: u16,
) -> Result<(Serving, mpsc::Receiver<RunNotice>), DesktopError> {
    let ui = EmbeddedUi::default();
    if ui.is_empty() {
        return Err(DesktopError::NoUi);
    }
    let mcp = VcServer::new(engine, Vec::new(), Vec::new());
    let (sender, receiver) = mpsc::channel(NOTICES);
    let engine = mcp.engine();
    let api = EngineApi::new(Arc::clone(&engine), runtime).run_notices(sender).into_scheduled_service();
    let (service, stop_mcp) = mcp.into_http();
    let builder = ServerBuilder::new(port).service(api).mcp(service).files(Arc::new(ui));
    let bound = builder.bind().await?;
    if bound.csp_problem().is_some() {
        return Err(DesktopError::BadLaunch);
    }
    let launch = Url::parse(bound.launch_url().expose()).map_err(|_| DesktopError::BadLaunch)?;
    let port = launch.port().ok_or(DesktopError::BadLaunch)?;
    let (stop, stopped) = oneshot::channel::<()>();
    let served = runtime.spawn(bound.serve(async move {
        drop(stopped.await);
        stop_mcp();
    }));
    Ok((Serving { launch, port, engine, stop, served }, receiver))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::{Ipv4Addr, TcpListener};

    use super::{engine, free};

    #[test]
    fn the_remembered_port_is_used_only_while_it_is_free() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        assert_eq!(free(Some(port)), 0);
        drop(taken);
        assert_eq!(free(Some(port)), port);
        assert_eq!(free(None), 0);
    }

    #[test]
    fn a_folder_with_no_project_is_served_as_it_is_for_the_onboarding() {
        let folder = tempfile::tempdir().unwrap();
        let built = engine(folder.path(), None).unwrap();
        assert_eq!(built.root(), folder.path());
    }

    #[test]
    fn a_folder_inside_a_project_opens_the_project() {
        let project = tempfile::tempdir().unwrap();
        fs::write(project.path().join("vibranium.config.yaml"), "syntaxVersion: 2\n").unwrap();
        fs::create_dir_all(project.path().join("services/users")).unwrap();
        let built = engine(&project.path().join("services/users"), None).unwrap();
        assert_eq!(built.root(), project.path().canonicalize().unwrap());
    }
}
