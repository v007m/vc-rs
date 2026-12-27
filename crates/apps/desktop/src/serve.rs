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
use vc_server::{EmbeddedUi, EngineApi, RecentProject, RunNotice, ServerBuilder, ServerError, ShellRequest};

use crate::error::DesktopError;
use crate::login_env::LoginVars;
use crate::state::Place;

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

/// The engine for `place`: the Scratch Pad in the app data folder `data` (D1681, D1682), made
/// when missing; else the project at or above the folder, else the folder itself, where the
/// onboarding writes one (D716). The login shell's variables `login` go over the process's
/// (D1605), and plugins on Linux are confined through this program (D1606).
///
/// # Errors
///
/// [`EngineError`] when the folder or the Scratch Pad cannot be opened.
pub fn engine(place: &Place, data: &Path, login: Option<LoginVars>) -> Result<Engine, EngineError> {
    let builder = match place {
        Place::Scratchpad => EngineBuilder::scratchpad_at(data)?,
        Place::Folder(folder) => {
            EngineBuilder::for_project(folder).unwrap_or_else(|_| EngineBuilder::new(folder.clone()))
        }
    };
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

/// The place `engine` serves: the Scratch Pad, or its root.
pub fn placed(engine: &Engine) -> Place {
    if engine.is_scratchpad() { Place::Scratchpad } else { Place::Folder(engine.root().to_path_buf()) }
}

/// What a server is bound with besides its engine.
pub struct Binding {
    /// The port to listen on, 0 for any free one.
    pub port: u16,
    /// Where `RequestShell` sends the page's requests (D1687).
    pub requests: mpsc::Sender<ShellRequest>,
    /// The recent projects `GetProject` lists, in Open Recent's order, so an index names the
    /// same project in both.
    pub recent: Vec<RecentProject>,
}

/// `preferred` when it is free on loopback, else 0, for any free port (D1595).
pub fn free(preferred: Option<u16>) -> u16 {
    preferred.filter(|port| TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).is_ok()).unwrap_or(0)
}

/// How many run notices may wait for the notifier before the newest are dropped (D1600).
const NOTICES: usize = 64;

/// Serves `engine` on `127.0.0.1` at `binding`'s port (a free port when 0) with tasks on
/// `runtime`, wired to the shell as `binding` says, and the notices of the runs it starts.
///
/// # Errors
///
/// [`DesktopError::NoUi`] when the web UI was not built in, [`DesktopError::Server`] when the
/// port cannot be listened on, [`DesktopError::BadLaunch`] when the page cannot load.
pub async fn start(
    runtime: &Handle,
    engine: Engine,
    binding: Binding,
) -> Result<(Serving, mpsc::Receiver<RunNotice>), DesktopError> {
    let ui = EmbeddedUi::default();
    if ui.is_empty() {
        return Err(DesktopError::NoUi);
    }
    let mcp = VcServer::new(engine, Vec::new(), Vec::new());
    let (sender, receiver) = mpsc::channel(NOTICES);
    let engine = mcp.engine();
    let api = EngineApi::new(Arc::clone(&engine), runtime)
        .run_notices(sender)
        .shell_requests(binding.requests)
        .recent(binding.recent)
        .into_scheduled_service();
    let (service, stop_mcp) = mcp.into_http();
    let builder = ServerBuilder::new(binding.port).service(api).mcp(service).files(Arc::new(ui));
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

    use super::{engine, free, placed};
    use crate::state::Place;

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
        let built = engine(&Place::Folder(folder.path().to_path_buf()), folder.path(), None).unwrap();
        assert_eq!(built.root(), folder.path());
        assert_eq!(placed(&built), Place::Folder(folder.path().to_path_buf()));
    }

    #[test]
    fn the_scratch_pad_is_made_in_the_app_data_folder() {
        let data = tempfile::tempdir().unwrap();
        let built = engine(&Place::Scratchpad, data.path(), None).unwrap();
        assert!(built.is_scratchpad());
        assert_eq!(built.root(), data.path().join("scratchpad"));
        assert!(data.path().join("scratchpad/vibranium.config.yaml").is_file());
        assert_eq!(placed(&built), Place::Scratchpad);
    }

    #[test]
    fn a_folder_inside_a_project_opens_the_project() {
        let project = tempfile::tempdir().unwrap();
        fs::write(project.path().join("vibranium.config.yaml"), "syntaxVersion: 2\n").unwrap();
        fs::create_dir_all(project.path().join("services/users")).unwrap();
        let folder = Place::Folder(project.path().join("services/users"));
        let built = engine(&folder, project.path(), None).unwrap();
        assert_eq!(built.root(), project.path().canonicalize().unwrap());
        assert_eq!(placed(&built), Place::Folder(project.path().canonicalize().unwrap()));
    }
}
