//! `RequestShell` (D1687, D1705): the page asks the desktop shell to show Open Project, New
//! Project, the Scratch Pad or a recent project. The request goes one way to the launcher's
//! channel; the shell shows its own native UI before it acts, and the page never sends a path.

use std::sync::Arc;

use tokio::sync::mpsc::{self, error::TrySendError};
use vc_contracts::engine::v1 as wire;

use crate::engine_api::{EngineApi, Rpcs};
use crate::{Code, ConnectError};

/// The longest `then_view` the server forwards.
const VIEW_LIMIT: usize = 512;

/// The spaces a `then_view` may open (D1705), until the desktop's deep-link registry lands.
const SPACES: [&str; 5] = ["client", "tests", "runs", "agents", "settings"];

/// What the page asked the shell to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShellAction {
    OpenProject,
    NewProject,
    OpenScratchpad,
    /// The recent project at this index of [`RecentProject`]s the launcher gave.
    OpenRecent(usize),
}

/// One request for the shell, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ShellRequest {
    pub action: ShellAction,
    /// The view to open once the shell has switched (D1696).
    pub then_view: Option<String>,
}

/// A recent project as `GetProject` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecentProject {
    pub name: String,
    /// The folder, shown with `~`; for display only.
    pub path: String,
}

impl RecentProject {
    #[must_use]
    pub const fn new(name: String, path: String) -> Self {
        Self { name, path }
    }
}

/// What the launcher told the server about its shell: none for `vc ui` and `vc sdk serve`.
#[derive(Clone, Debug, Default)]
pub struct DesktopShell {
    pub(crate) requests: Option<mpsc::Sender<ShellRequest>>,
    pub(crate) recent: Vec<RecentProject>,
}

impl DesktopShell {
    /// The shell the page runs in.
    pub(crate) const fn kind(&self) -> wire::Shell {
        if self.requests.is_some() { wire::Shell::Desktop } else { wire::Shell::Browser }
    }

    pub(crate) fn recent(&self) -> Vec<wire::RecentProject> {
        let wired =
            |recent: &RecentProject| wire::RecentProject { name: recent.name.clone(), path: recent.path.clone() };
        self.recent.iter().map(wired).collect()
    }
}

/// Adds `RequestShell`.
pub fn register(rpcs: Rpcs) -> Rpcs {
    rpcs.unary("RequestShell", request_shell)
}

async fn request_shell(
    api: Arc<EngineApi>,
    request: wire::RequestShellRequest,
) -> Result<wire::RequestShellResponse, ConnectError> {
    let shell = api.shell();
    let Some(requests) = &shell.requests else {
        return Err(ConnectError::new(Code::Unimplemented, "no desktop shell listens here; use the commands shown"));
    };
    let checked = checked(&request, shell.recent.len())?;
    requests.try_send(checked).map_err(|error| match error {
        TrySendError::Full(_) => ConnectError::new(Code::ResourceExhausted, "the shell is busy; try again"),
        TrySendError::Closed(_) => ConnectError::new(Code::Unavailable, "the shell has stopped"),
    })?;
    Ok(wire::RequestShellResponse {})
}

fn checked(request: &wire::RequestShellRequest, recent: usize) -> Result<ShellRequest, ConnectError> {
    let action = match (request.action(), request.recent) {
        (wire::ShellAction::OpenRecent, Some(index)) => recent_index(index, recent)?,
        (wire::ShellAction::OpenRecent, None) => return Err(invalid("OPEN_RECENT needs `recent`")),
        (_, Some(_)) => return Err(invalid("`recent` is only for OPEN_RECENT")),
        (wire::ShellAction::OpenProject, None) => ShellAction::OpenProject,
        (wire::ShellAction::NewProject, None) => ShellAction::NewProject,
        (wire::ShellAction::OpenScratchpad, None) => ShellAction::OpenScratchpad,
        (wire::ShellAction::Unspecified, None) => return Err(invalid("name an action")),
    };
    let then_view = request.then_view.clone();
    if let Some(view) = &then_view
        && !view_allowed(view)
    {
        return Err(invalid("`then_view` is not a view the shell opens"));
    }
    Ok(ShellRequest { action, then_view })
}

fn recent_index(index: u32, recent: usize) -> Result<ShellAction, ConnectError> {
    usize::try_from(index)
        .ok()
        .filter(|index| *index < recent)
        .map(ShellAction::OpenRecent)
        .ok_or_else(|| invalid("`recent` is past the end of the recent projects"))
}

/// A path inside one of the UI's spaces, with an optional query (D1705). The path holds no `%`,
/// so an escaped dot segment or slash (`%2e%2e`, `%2F`) cannot reach past the checks.
pub fn view_allowed(view: &str) -> bool {
    let printable = view.bytes().all(|byte| (0x21..0x7f).contains(&byte));
    let Some(rest) = view.strip_prefix('/') else { return false };
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    let space = path.split('/').next().unwrap_or_default();
    printable
        && view.len() <= VIEW_LIMIT
        && SPACES.contains(&space)
        && !view.contains("//")
        && !view.contains("..")
        && !view.contains('\\')
        && !path.contains([':', '%'])
}

fn invalid(message: &str) -> ConnectError {
    ConnectError::new(Code::InvalidArgument, message)
}

#[cfg(test)]
#[path = "shell_rpcs_tests.rs"]
mod tests;
