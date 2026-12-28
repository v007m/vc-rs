//! The desktop's own state (D1595, D1684): the recent projects, the last place opened, the last
//! port and the window frame, in `<app data dir>/state.json`. It is not part of the user config. Reading is tolerant: a file
//! that does not parse, or a field of the wrong shape, gives that field's default.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::paths;

/// The file's name in the app data folder.
const FILE: &str = "state.json";

/// How many recent projects are kept.
pub const RECENT: usize = 10;

/// How `state.json` names the Scratch Pad as the last place.
const SCRATCHPAD: &str = "scratchpad";

/// Where the app serves from: the Scratch Pad in the app data folder (D1681), or a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The Scratch Pad, the Client's place when no project is open.
    Scratchpad,
    /// A project folder, or a folder with no config yet.
    Folder(PathBuf),
}

/// The window's position and size, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

/// What the app remembers between launches.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// Absolute project folders, newest first, at most [`RECENT`].
    pub recent: Vec<PathBuf>,
    /// The place served last, opened first next time (D1684).
    pub last: Option<Place>,
    /// The port the server last listened on, tried first next time.
    pub port: Option<u16>,
    /// The window's last frame.
    pub frame: Option<Frame>,
    /// The recent projects a link opened and the person has not opened since, whose schedules
    /// stay held (D1819).
    pub held: Vec<PathBuf>,
}

impl State {
    /// The state in `text`; the defaults for whatever is missing or malformed.
    pub fn parse(text: &str) -> Self {
        let Ok(value) = serde_json::from_str::<Value>(text) else { return Self::default() };
        let held = value["held"].as_array().map_or_else(Vec::new, |list| recent(list));
        let recent = value["recent"].as_array().map_or_else(Vec::new, |list| recent(list));
        let port = value["port"].as_u64().and_then(|port| u16::try_from(port).ok()).filter(|port| *port != 0);
        Self { recent, last: last(&value["last"]), port, frame: frame(&value["frame"]), held }
    }

    /// The state as `state.json` holds it.
    pub fn to_json(&self) -> String {
        let texts =
            |paths: &[PathBuf]| paths.iter().map(|path| path.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let (recent, held) = (texts(&self.recent), texts(&self.held));
        let frame = self.frame.map(|f| json!({"x": f.x, "y": f.y, "width": f.width, "height": f.height}));
        let last = self.last.as_ref().map(|place| match place {
            Place::Scratchpad => SCRATCHPAD.to_owned(),
            Place::Folder(path) => path.to_string_lossy().into_owned(),
        });
        let value = json!({"recent": recent, "last": last, "port": self.port, "frame": frame, "held": held});
        serde_json::to_string_pretty(&value).unwrap_or_default()
    }

    /// The recent list, and the last place, without the folders `exists` says are gone; the held
    /// list keeps only the projects still in the recent list.
    pub fn pruned(&mut self, exists: impl Fn(&Path) -> bool) {
        self.recent.retain(|path| exists(path));
        self.held.retain(|path| self.recent.contains(path));
        if let Some(Place::Folder(path)) = &self.last
            && !exists(path)
        {
            self.last = None;
        }
    }
}

/// `project` first in `recent`, once, keeping at most [`RECENT`].
pub fn opened(recent: &mut Vec<PathBuf>, project: &Path) {
    recent.retain(|path| path != project);
    recent.insert(0, project.to_path_buf());
    recent.truncate(RECENT);
}

/// The state saved in `folder`, with the projects that are gone pruned; the defaults when there
/// is none or it cannot be read.
pub fn load(folder: &Path) -> State {
    let mut state =
        std::fs::read_to_string(folder.join(FILE)).map_or_else(|_| State::default(), |text| State::parse(&text));
    state.pruned(Path::is_dir);
    state
}

/// Saves `state` in `folder`, through a temporary file so a crash never leaves half a file.
///
/// # Errors
///
/// The [`io::Error`] that stopped the folder or the file being written.
pub fn save(folder: &Path, state: &State) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let temporary = folder.join(format!("{FILE}.tmp"));
    std::fs::write(&temporary, state.to_json())?;
    std::fs::rename(temporary, folder.join(FILE))
}

/// The place the app opens first (D1684): the folder it was given, else the last place, else
/// the Scratch Pad.
pub fn first(given: Option<PathBuf>, last: Option<Place>) -> Place {
    given.map(Place::Folder).or(last).unwrap_or(Place::Scratchpad)
}

/// Where the app opens when `first` cannot be served at start: the Scratch Pad, unless that is
/// what failed (D1822).
pub fn fallback(first: &Place) -> Option<Place> {
    (*first != Place::Scratchpad).then_some(Place::Scratchpad)
}

/// The last place in `value`: the Scratch Pad's name or an absolute folder.
fn last(value: &Value) -> Option<Place> {
    match value.as_str()? {
        SCRATCHPAD => Some(Place::Scratchpad),
        path if Path::new(path).is_absolute() => Some(Place::Folder(paths::plain(Path::new(path)))),
        _ => None,
    }
}

/// The absolute paths in `list`, deduplicated, at most [`RECENT`].
fn recent(list: &[Value]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let read = list.iter().filter_map(Value::as_str).map(|path| paths::plain(Path::new(path)));
    for path in read.filter(|path| path.is_absolute()) {
        if !paths.contains(&path) && paths.len() < RECENT {
            paths.push(path);
        }
    }
    paths
}

/// The frame in `value` when it has four finite numbers and a positive size.
fn frame(value: &Value) -> Option<Frame> {
    let number = |key: &str| value[key].as_f64().filter(|n| n.is_finite());
    let frame = Frame { x: number("x")?, y: number("y")?, width: number("width")?, height: number("height")? };
    (frame.width > 0.0 && frame.height > 0.0).then_some(frame)
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
