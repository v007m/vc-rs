//! The page's requests of the shell (D1687): `RequestShell` hands each checked request to this
//! app over a channel, and each becomes a lifecycle input, after the native folder picker for
//! Open and New Project. The page never sends a path: a recent project is an index into the list
//! `GetProject` showed, which is Open Recent's.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use tokio::sync::mpsc::{Receiver, UnboundedSender};
use vc_server::{RecentProject, ShellAction, ShellRequest};

use crate::deep_link::View;
use crate::lifecycle::{Input, Request};
use crate::menu::{self, Pick};

/// How many requests may wait for the shell; past that `RequestShell` answers that it is busy.
pub const QUEUE: usize = 4;

/// What a request asks of the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// An input for the lifecycle.
    Input(Input),
    /// A folder picker, then the folder chosen and the view.
    Pick(Pick, Option<View>),
}

/// What `action` asks, with `then_view`, the page the server checked, shown once it is open.
/// `None` for an action this app does not know.
pub fn next(action: ShellAction, then_view: Option<String>) -> Option<Next> {
    let view = then_view.map(View::Page);
    match action {
        ShellAction::OpenProject => Some(Next::Pick(Pick::Open, view)),
        ShellAction::NewProject => Some(Next::Pick(Pick::New, view)),
        ShellAction::OpenScratchpad => Some(Next::Input(Input::Open(Request::scratchpad(view)))),
        ShellAction::OpenRecent(index) => Some(Next::Input(Input::Recent { index, view })),
        _ => None,
    }
}

/// Carries out each request from `requests` until the server side closes, sending what it asks
/// to `inputs`.
pub async fn forward(mut requests: Receiver<ShellRequest>, inputs: UnboundedSender<Input>) {
    while let Some(request) = requests.recv().await {
        match next(request.action, request.then_view) {
            Some(Next::Input(input)) => drop(inputs.send(input)),
            Some(Next::Pick(pick, view)) => menu::picked(inputs.clone(), pick, view),
            None => {}
        }
    }
}

/// `recent` as `GetProject` lists it: each folder's name, and the folder with `home` shown as
/// `~`.
pub fn listed(recent: &[PathBuf], home: Option<&Path>) -> Vec<RecentProject> {
    recent.iter().map(|path| RecentProject::new(name(path), shown(path, home))).collect()
}

fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

fn shown(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{MAIN_SEPARATOR, Path, PathBuf};

    use vc_server::{RecentProject, ShellAction};

    use super::{Next, listed, next};
    use crate::deep_link::View;
    use crate::lifecycle::{Input, Request};
    use crate::menu::Pick;

    fn absolute(parts: &[&str]) -> PathBuf {
        let root = if cfg!(windows) { PathBuf::from(r"C:\") } else { PathBuf::from("/") };
        parts.iter().fold(root, |path, part| path.join(part))
    }

    #[test]
    fn each_action_becomes_a_picker_or_an_input_with_the_page_it_asked_for() {
        let page = || Some("/client?import=scratchpad".to_owned());
        let view = || Some(View::Page("/client?import=scratchpad".to_owned()));
        assert_eq!(next(ShellAction::OpenProject, page()), Some(Next::Pick(Pick::Open, view())));
        assert_eq!(next(ShellAction::NewProject, None), Some(Next::Pick(Pick::New, None)));
        let scratchpad = Next::Input(Input::Open(Request::scratchpad(view())));
        assert_eq!(next(ShellAction::OpenScratchpad, page()), Some(scratchpad));
        let recent = Next::Input(Input::Recent { index: 2, view: None });
        assert_eq!(next(ShellAction::OpenRecent(2), None), Some(recent));
    }

    #[test]
    fn a_recent_project_shows_its_name_and_its_folder_under_home_as_tilde() {
        let home = absolute(&["home", "me"]);
        let recent = [absolute(&["home", "me", "work", "shop"]), absolute(&["srv", "api"]), home.clone()];
        let under = format!("~{MAIN_SEPARATOR}{}", Path::new("work").join("shop").display());
        let listed = listed(&recent, Some(&home));
        assert_eq!(listed[0], RecentProject::new("shop".to_owned(), under));
        assert_eq!(listed[1], RecentProject::new("api".to_owned(), recent[1].display().to_string()));
        assert_eq!(listed[2], RecentProject::new("me".to_owned(), "~".to_owned()));
        let elsewhere = super::listed(&recent[..1], None);
        assert_eq!(elsewhere, [RecentProject::new("shop".to_owned(), recent[0].display().to_string())]);
    }

    #[test]
    fn a_root_folder_is_named_by_its_path() {
        let root = absolute(&[]);
        let listed = listed(std::slice::from_ref(&root), None);
        assert_eq!(listed, [RecentProject::new(root.display().to_string(), root.display().to_string())]);
    }
}
