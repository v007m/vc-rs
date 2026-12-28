//! What the lifecycle takes and gives: the inputs, the commands and the requests, questions and
//! phases they name.

use std::path::{Path, PathBuf};

use crate::deep_link::View;
use crate::state::Place;

/// Where a request to open a project came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The person chose it: a folder picker, Open Recent, the Scratch Pad, a file-open, a second
    /// launch or a button of the page (`RequestShell`, D1687).
    Chosen,
    /// A `vibranium://` link: a project the app has not opened asks first (D1602).
    Link,
    /// A link for a project not opened before, which the person agreed to open: its schedules
    /// wait until they open it themselves (D1813).
    Confirmed,
}

/// Whether a server runs its project's schedules (D1813).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedules {
    /// The scheduler runs the project's schedules.
    Run,
    /// No schedule fires: the project came from a link, and the person has not opened it.
    Held,
}

/// Whether `path` is one of `roots` or a folder inside one, by its parts alone (D1831): a link
/// to a project's subfolder names the project the engine opens there.
pub fn inside(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| path.starts_with(root))
}

impl Schedules {
    /// The schedules of `place`: held while it is one of `held`, the projects a link opened and
    /// the person has not opened themselves since (D1813, D1819).
    pub fn at(place: &Place, held: &[PathBuf]) -> Self {
        match place {
            Place::Folder(folder) if inside(folder, held) => Self::Held,
            Place::Folder(_) | Place::Scratchpad => Self::Run,
        }
    }

    /// The schedules the app's first place starts with (D1839): run for a folder the person
    /// started it with, even inside a held project, as they opened it themselves; the first bind
    /// then takes the root served off `held`. Else as `held` says of the last place.
    pub fn starting(first: &Place, given: bool, held: &[PathBuf]) -> Self {
        if given { Self::Run } else { Self::at(first, held) }
    }

    /// The schedules `request` opens its place with: held for a link the person just confirmed
    /// or a link for a held project, run when the person opens it themselves.
    pub fn of(request: &Request, held: &[PathBuf]) -> Self {
        match request.origin {
            Origin::Confirmed => Self::Held,
            Origin::Link => Self::at(&request.project, held),
            Origin::Chosen => Self::Run,
        }
    }
}

/// What a bind may run (D1836). The engine opens the project whose config is nearest above the
/// folder asked for, which a link cannot know beforehand: a vendored project, a submodule, a
/// link's target or a folder above. So a link's bind names the roots it vouches for, and any
/// other root is served held and not remembered, until the person opens it themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    /// The schedules asked for.
    pub schedules: Schedules,
    /// The roots that may have them; `None` for any, as for a place the person chose.
    pub roots: Option<Vec<PathBuf>>,
}

impl Grant {
    /// `schedules`, whatever the root: a place the person chose, or one served before.
    pub const fn any(schedules: Schedules) -> Self {
        Self { schedules, roots: None }
    }

    /// The grant `request` binds with: a link vouches for the `recent` projects only, and a
    /// link the person confirmed for the folder they said yes to only.
    pub fn of(request: &Request, held: &[PathBuf], recent: &[PathBuf]) -> Self {
        let roots = match (request.origin, &request.project) {
            (Origin::Chosen, _) => None,
            (Origin::Link, _) => Some(recent.to_vec()),
            (Origin::Confirmed, Place::Folder(folder)) => Some(vec![folder.clone()]),
            (Origin::Confirmed, Place::Scratchpad) => Some(Vec::new()),
        };
        Self { schedules: Schedules::of(request, held), roots }
    }

    /// Whether the bind vouches for `root`, the place the engine opened. The Scratch Pad is the
    /// app's own, so always.
    pub fn vouches(&self, root: &Place) -> bool {
        match (&self.roots, root) {
            (Some(roots), Place::Folder(root)) => roots.contains(root),
            (None, _) | (_, Place::Scratchpad) => true,
        }
    }

    /// The place the next start opens once `root` is served, `last` being the one it would
    /// have opened: `root` when the bind vouches for it, else `last` as it was (D1838). A root
    /// served held without being remembered never becomes the last place, which would start
    /// with its schedules running, as it is in no held list.
    pub fn last(&self, root: Place, last: Option<Place>) -> Option<Place> {
        if self.vouches(&root) { Some(root) } else { last }
    }

    /// The schedules a server for `root` runs: the ones asked for when the bind vouches for it,
    /// else held.
    pub fn at(&self, root: &Place) -> Schedules {
        if self.vouches(root) { self.schedules } else { Schedules::Held }
    }
}

/// A request to show a place, and maybe a view in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The Scratch Pad or the project folder.
    pub project: Place,
    /// The view to show once it is open.
    pub view: Option<View>,
    /// Where the request came from.
    pub origin: Origin,
}

impl Request {
    /// A request the person made for `project`, with no view.
    pub const fn chosen(project: PathBuf) -> Self {
        Self { project: Place::Folder(project), view: None, origin: Origin::Chosen }
    }

    /// A request the person made for the Scratch Pad, then `view` in it.
    pub const fn scratchpad(view: Option<View>) -> Self {
        Self { project: Place::Scratchpad, view, origin: Origin::Chosen }
    }
}

/// What the app is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// The server is binding: the first project, or the next one.
    Starting,
    /// The server is serving the project.
    Serving,
    /// A question is up, and a yes goes on to [`After`].
    Asking(After),
    /// The server is stopping, to serve the request's project next.
    Switching(Request),
    /// The server is stopping, or binding, and then the app exits.
    Quitting,
}

/// What a yes to the question goes on to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    /// Open the request, as if the person had chosen it.
    Open(Request),
    /// Stop the runs and switch to the request's project.
    Switch(Request),
    /// Stop the runs and quit.
    Quit,
}

/// A question the shell asks before it acts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// This many runs are in flight: stop them, running their cleanups?
    StopRuns(usize),
    /// A link asks for a project the app has not opened.
    OpenUnknown(PathBuf),
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Open a project: a picker, a link, a file-open or a second launch.
    Open(Request),
    /// Open Recent's project at this index, then the view the page asked for, if any.
    Recent {
        /// The index in the recent list.
        index: usize,
        /// The view to show once it is open.
        view: Option<View>,
    },
    /// The server serves `project` (the Scratch Pad, or the engine's root); its notices carry
    /// `generation`.
    Bound {
        /// The place it serves.
        project: Place,
        /// The number of this bind; notices of older servers are not counted.
        generation: u64,
    },
    /// The place could not be served.
    Unbound(Place),
    /// The window finished loading a page.
    PageLoaded,
    /// A run of the server with this generation started.
    RunStarted(u64),
    /// A run of the server with this generation ended.
    RunEnded(u64),
    /// The window's close button, or Close Window; `schedules` when the project has some that fire.
    CloseRequested {
        /// Whether the project has schedules that fire.
        schedules: bool,
    },
    /// Quit, from the menu, the tray or the system.
    QuitRequested,
    /// The answer to the question that is up.
    Answered(bool),
    /// The server stopped.
    Stopped,
    /// The person kept the page's unsaved edits, so the stop it asked about is called off (D1823).
    Kept,
    /// Show the window: the Dock icon, the tray, or a second launch with no folder.
    Show,
    /// Help › Check for Updates….
    CheckUpdates,
}

/// What the shell does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Build the engine for the place and bind on the same port, with new secrets, running or
    /// holding its schedules as the grant says for the root the engine opened.
    Bind(Place, Grant),
    /// Show the window on the new server's launch URL.
    Load,
    /// Show a view of the open project.
    Navigate(View),
    /// Ask; the answer comes back as [`Input::Answered`].
    Ask(Question),
    /// Show and focus the window.
    Show,
    /// Hide the window; the app keeps running in the tray or the Dock.
    Hide,
    /// Save the recent projects (and the port) and show them in the menus.
    Remember(Vec<PathBuf>),
    /// Save the projects whose schedules are held (D1819).
    Hold(Vec<PathBuf>),
    /// Show how many runs are in flight.
    Runs(usize),
    /// Stop the server gracefully: streams end, runs are interrupted and their cleanups run.
    Stop,
    /// Ask GitHub for a newer release and say what it answered.
    CheckUpdates,
    /// Exit the app.
    Exit,
}
