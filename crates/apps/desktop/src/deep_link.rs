//! `vibranium://` links (D1602), read strictly. A link names a project to open and, at most, a
//! view to show in it: it never runs, writes or sends anything. Anything the parser does not know
//! is refused with the reason the notice shows. Pure, so every form is tested without a webview.

use std::path::{Component, Path, PathBuf, Prefix};

use tauri::Url;

use crate::paths;

/// The scheme the app registers; `vc` is short enough to collide with another app.
pub const SCHEME: &str = "vibranium";

/// The longest link read, in bytes.
const LONGEST: usize = 2048;

/// The longest file ID a `/tests/` view takes.
const LONGEST_FILE_ID: usize = 200;

/// What a `vibranium://open` link asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The project folder, an absolute path with no `..`.
    pub project: PathBuf,
    /// The view to show once the project is open.
    pub view: Option<View>,
}

/// A view a link may name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    /// `/runs/<number>`: one run of the history.
    Run(u64),
    /// `/tests/<fileId>`: a test file, in the editor.
    Tests(String),
    /// `/client`: the Client.
    Client,
    /// A page of a space with its query, as a button of the page asked through `RequestShell`'s
    /// `then_view`, which the server has checked (D1705), such as `/client?import=scratchpad`.
    /// No link names one.
    Page(String),
}

impl View {
    /// The page that shows this view on the server `base` belongs to. `file` is the path of a
    /// [`View::Tests`] file when the project has it; else the Tests space shows. `base`'s query,
    /// the launch token, and its fragment are never kept.
    pub fn page(&self, base: &Url, file: Option<&str>) -> Url {
        let mut url = base.clone();
        url.set_query(None);
        url.set_fragment(None);
        match (self, file) {
            (Self::Run(number), _) => url.set_path(&format!("/runs/{number}")),
            (Self::Tests(_), Some(file)) => {
                url.set_path("/tests/editor");
                url.query_pairs_mut().append_pair("file", file);
            }
            (Self::Tests(_), None) => url.set_path("/tests"),
            (Self::Client, _) => url.set_path("/client"),
            (Self::Page(page), _) => return url.join(page).unwrap_or(url),
        }
        url
    }
}

/// What the system asked the app to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// A `vibranium://` link.
    Link(Link),
    /// A `file:` URL, such as a folder dropped on the Dock icon, checked as a link's project is
    /// (D1840). Only the system's open of a file sends one, as the app registers no `file:`
    /// handler, so it is the person's own act.
    Folder(PathBuf),
}

/// Why a link was dropped; the text is the notice's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// Longer than [`LONGEST`].
    #[error("the link is too long")]
    TooLong,
    /// Not `vibranium://open`, or with a user, a port or a fragment.
    #[error("only vibranium://open links are understood")]
    NotOpen,
    /// No `project` key.
    #[error("the link names no project")]
    NoProject,
    /// A relative path, or one with `..`, a device or verbatim prefix, or a character a dialog
    /// would not show as it is (D1817).
    #[error("the project must be an absolute path with no ..")]
    BadProject,
    /// A network share (`\\host\share`, `//host/share`, `/net/host`) or a file URL with a host.
    #[error("the project must be a folder on this computer")]
    Remote,
    /// A view the registry does not have.
    #[error("the link names a view the app does not have")]
    BadView,
    /// A key other than `project` and `view`, or one of them twice.
    #[error("the link has a key the app does not know, or one twice")]
    BadKey,
}

/// The `project` and `view` keys of a link, as written.
type Keys = (Option<String>, Option<String>);

/// Reads a view's text after its prefix.
type ViewParser = fn(&str) -> Option<View>;

/// The views a link may name, by path prefix: a registry, not a string `match`.
const VIEWS: [(&str, ViewParser); 3] = [("/runs/", run), ("/tests/", tests), ("/client", client)];

/// What `url` asks the app to open: a link, or a folder for a `file:` URL.
///
/// # Errors
///
/// The [`Refusal`] that says why the URL is dropped.
pub fn opened(url: &Url) -> Result<Opened, Refusal> {
    if url.scheme() == "file" && url.host().is_some() {
        return Err(Refusal::Remote);
    }
    if url.scheme() == "file" {
        let path = url.to_file_path().map_err(|()| Refusal::NotOpen)?;
        return path.to_str().ok_or(Refusal::BadProject).and_then(absolute).map(Opened::Folder);
    }
    parse(url).map(Opened::Link)
}

/// The link `url` is, read strictly.
///
/// # Errors
///
/// The [`Refusal`] that says why the link is dropped.
pub fn parse(url: &Url) -> Result<Link, Refusal> {
    if url.as_str().len() > LONGEST {
        return Err(Refusal::TooLong);
    }
    if !is_open(url) {
        return Err(Refusal::NotOpen);
    }
    let (project, view) = keys(url)?;
    let project = absolute(&project.ok_or(Refusal::NoProject)?)?;
    let view = view.map(|text| self::view(&text).ok_or(Refusal::BadView)).transpose()?;
    Ok(Link { project, view })
}

/// The view `text` names, when the registry has it.
pub fn view(text: &str) -> Option<View> {
    VIEWS.iter().find_map(|(prefix, read)| text.strip_prefix(prefix).and_then(read))
}

/// Whether `url` is `vibranium://open`, bare: no user, password, port or fragment.
fn is_open(url: &Url) -> bool {
    let bare = url.username().is_empty() && url.password().is_none() && url.port().is_none();
    let path = url.path().is_empty() || url.path() == "/";
    url.scheme() == SCHEME && url.host_str() == Some("open") && path && bare && url.fragment().is_none()
}

/// The `project` and `view` keys, each at most once, and no other.
fn keys(url: &Url) -> Result<Keys, Refusal> {
    let (mut project, mut view) = (None, None);
    for (key, value) in url.query_pairs() {
        let slot = if key == "project" {
            &mut project
        } else if key == "view" {
            &mut view
        } else {
            return Err(Refusal::BadKey);
        };
        if slot.replace(value.into_owned()).is_some() {
            return Err(Refusal::BadKey);
        }
    }
    Ok((project, view))
}

/// `text` as a path, when it is a plain absolute path on this computer: no `..`, no prefix but
/// a drive letter, no control or bidi formatting character, and no network share (D1817).
fn absolute(text: &str) -> Result<PathBuf, Refusal> {
    let path = Path::new(text);
    if remote(text) {
        return Err(Refusal::Remote);
    }
    if path.is_absolute() && path.components().all(plain) && !text.chars().any(hidden) {
        Ok(path.to_path_buf())
    } else {
        Err(Refusal::BadProject)
    }
}

/// Whether `part` may be in a project path: not `..`, and no prefix but a drive letter.
fn plain(part: Component<'_>) -> bool {
    match part {
        Component::Prefix(prefix) => matches!(prefix.kind(), Prefix::Disk(_)),
        Component::ParentDir => false,
        Component::RootDir | Component::CurDir | Component::Normal(_) => true,
    }
}

/// Whether `text` names a network share on some platform: two leading separators (UNC, and
/// the verbatim and device forms), or macOS's automounted `/net` however it is written
/// (`/./net`, `/net/`), and in any case on macOS, whose disks ignore case (D1833).
fn remote(text: &str) -> bool {
    let separator = |c: char| c == '/' || c == '\\';
    let mut start = text.chars();
    let shared = start.next().is_some_and(separator) && start.next().is_some_and(separator);
    shared || automounted(&paths::lexical(Path::new(text)))
}

/// Whether `path`, written lexically, is `/net` or inside it.
fn automounted(path: &Path) -> bool {
    let mut parts = path.components();
    let first = parts.next() == Some(Component::RootDir);
    let net = |name: &str| if cfg!(target_os = "macos") { name.eq_ignore_ascii_case("net") } else { name == "net" };
    first && matches!(parts.next(), Some(Component::Normal(name)) if name.to_str().is_some_and(net))
}

/// Whether a dialog would not show `c` as it is: a control character (NUL among them), a line
/// or paragraph separator, or a bidi formatting mark that can reorder a path's text.
const fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// A run's number, as the page's route takes it: from 1, no leading zero, at most 15 digits.
fn run(rest: &str) -> Option<View> {
    let digits = (1..=15).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_digit());
    if digits && !rest.starts_with('0') { rest.parse().ok().map(View::Run) } else { None }
}

/// A file ID: dotted words of letters, digits, `-` and `_`.
fn tests(rest: &str) -> Option<View> {
    let word =
        |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (rest.len() <= LONGEST_FILE_ID && rest.split('.').all(word)).then(|| View::Tests(rest.to_owned()))
}

/// The Client, with nothing after `/client`.
fn client(rest: &str) -> Option<View> {
    rest.is_empty().then_some(View::Client)
}

#[cfg(test)]
#[path = "deep_link_tests.rs"]
mod tests;
