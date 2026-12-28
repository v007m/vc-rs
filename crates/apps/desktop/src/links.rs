//! What the system asks the app to open (D1594, D1602): `vibranium://` links, a folder dropped
//! on the Dock icon, and a second launch. Each becomes a lifecycle input; a link that is refused,
//! or whose folder is gone, is dropped with a notice that never echoes the link.

use std::path::{Path, PathBuf};

use tauri::{App, AppHandle, Url};
use tauri_plugin_deep_link::DeepLinkExt as _;
use tokio::sync::mpsc::UnboundedSender;

use crate::deep_link::{self, Opened};
use crate::lifecycle::{Input, Origin, Request};
use crate::notify;
use crate::paths;
use crate::state::Place;

/// The notice's title for a link that is dropped.
const DROPPED: &str = "Link not opened";

/// Listens for links and file-opens, and takes the link the app was started with (Windows and
/// Linux pass it as an argument; macOS sends it as an event once the app runs).
pub fn listen(app: &App, inputs: &UnboundedSender<Input>) {
    let (handle, sender) = (app.handle().clone(), inputs.clone());
    app.deep_link().on_open_url(move |event| {
        for url in event.urls() {
            opened(&handle, &sender, &url);
        }
    });
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        for url in urls {
            opened(app.handle(), inputs, &url);
        }
    }
}

/// What a second launch with `args` in `cwd` asks: the first folder among them, as its real
/// path in the app's plain form, so it compares with the folder served (D1839); else the window.
/// A second launch is the person's own, so the disk is looked at.
pub fn second_launch(args: &[String], cwd: &str) -> Input {
    let real = |arg: &String| std::fs::canonicalize(Path::new(cwd).join(arg)).ok().filter(|path| path.is_dir());
    let folder = args.iter().skip(1).find_map(real).map(|path| paths::plain(&path));
    folder.map_or(Input::Show, |folder| Input::Open(Request::chosen(folder)))
}

fn opened(app: &AppHandle, inputs: &UnboundedSender<Input>, url: &Url) {
    let real =
        |path: &Path| std::fs::canonicalize(path).ok().filter(|path| path.is_dir()).map(|path| paths::plain(&path));
    match request(url, real) {
        Ok(Some(request)) => drop(inputs.send(Input::Open(request))),
        Ok(None) => {}
        Err(reason) => notify::note(app, DROPPED, &reason),
    }
}

/// The request `url` makes. A link's folder is taken as written and not looked at: the disk is
/// touched only once the person said yes, or for a folder they opened before (D1816). A `file:`
/// URL, a folder the person dropped on the app, goes through `folder`, which gives the real
/// folder it names, if it is one; `None` when it is not. `Err` holds why a link is dropped.
pub fn request(url: &Url, folder: impl Fn(&Path) -> Option<PathBuf>) -> Result<Option<Request>, String> {
    match deep_link::opened(url).map_err(|refusal| refusal.to_string())? {
        Opened::Link(link) => {
            let project = Place::Folder(paths::lexical(&link.project));
            Ok(Some(Request { project, view: link.view, origin: Origin::Link }))
        }
        Opened::Folder(path) => Ok(folder(&path).map(Request::chosen)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use tauri::Url;

    use super::{request, second_launch};
    use crate::deep_link::View;
    use crate::lifecycle::{Input, Origin, Request};
    use crate::state::Place;

    fn absolute(name: &str) -> PathBuf {
        PathBuf::from(if cfg!(windows) { format!(r"C:\work\{name}") } else { format!("/work/{name}") })
    }

    /// Every path is a folder, resolved to `/real/<name>`.
    fn real(path: &Path) -> Option<PathBuf> {
        path.file_name().map(|name| absolute(&format!("real-{}", name.to_string_lossy())))
    }

    #[test]
    fn a_link_asks_for_its_folder_as_written_without_touching_the_disk() {
        let mut url = Url::parse("vibranium://open").unwrap();
        url.query_pairs_mut()
            .append_pair("project", &absolute("shop").to_string_lossy())
            .append_pair("view", "/client");
        let project = Place::Folder(absolute("shop"));
        let expected = Request { project, view: Some(View::Client), origin: Origin::Link };
        let looked = std::cell::Cell::new(false);
        let folder = |path: &Path| {
            looked.set(true);
            real(path)
        };
        assert_eq!(request(&url, folder), Ok(Some(expected)));
        assert!(!looked.get(), "the folder is looked at only once the person said yes (D1816)");
    }

    #[test]
    fn a_refused_link_says_why_and_a_file_that_is_no_folder_is_ignored() {
        let url = Url::parse("vibranium://open?project=relative").unwrap();
        assert_eq!(request(&url, real), Err("the project must be an absolute path with no ..".to_owned()));
        let file = Url::from_file_path(absolute("notes.txt")).unwrap();
        assert_eq!(request(&file, |_| None), Ok(None));
        assert_eq!(request(&file, real), Ok(Some(Request::chosen(absolute("real-notes.txt")))));
    }

    #[test]
    fn a_link_s_path_is_written_as_the_app_writes_its_folders() {
        let written = if cfg!(windows) { r"c:\work\.\shop\" } else { "/work/./shop/" };
        let mut url = Url::parse("vibranium://open").unwrap();
        url.query_pairs_mut().append_pair("project", written);
        let opened = request(&url, |_| None).unwrap().unwrap();
        assert_eq!(opened.project, Place::Folder(absolute("shop")));
    }

    #[test]
    fn a_second_launch_opens_its_first_folder_or_shows_the_window() {
        let folder = tempfile::tempdir().unwrap();
        let cwd = folder.path().to_string_lossy().into_owned();
        std::fs::create_dir(folder.path().join("api")).unwrap();
        let args = ["vc-desktop".to_owned(), "missing".to_owned(), "api".to_owned()];
        let api = crate::paths::plain(&std::fs::canonicalize(folder.path().join("api")).unwrap());
        assert_eq!(second_launch(&args, &cwd), Input::Open(Request::chosen(api.clone())));
        let around = ["vc-desktop".to_owned(), "api/../api/.".to_owned()];
        assert_eq!(second_launch(&around, &cwd), Input::Open(Request::chosen(api)), "as its real path");
        assert_eq!(second_launch(&args[..2], &cwd), Input::Show);
        assert_eq!(second_launch(&["vc-desktop".to_owned(), "vibranium://open".to_owned()], &cwd), Input::Show);
    }
}
