//! The app's lifecycle (D1594, D1603): a pure state machine, `transition(state, input) ->
//! (state, commands)`. The shell carries out the commands and sends back what happened; nothing
//! here touches the window, the server or the disk, so every path is tested without a webview.

use std::path::PathBuf;

use crate::deep_link::View;
use crate::state::{self, Place};

/// Where a request to open a project came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The person chose it: a folder picker, Open Recent, the Scratch Pad, a file-open, a second
    /// launch or a button of the page (`RequestShell`, D1687).
    Chosen,
    /// A `vibranium://` link: a project the app has not opened asks first (D1602).
    Link,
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
    /// Show the window: the Dock icon, the tray, or a second launch with no folder.
    Show,
    /// Help › Check for Updates….
    CheckUpdates,
}

/// What the shell does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Build the engine for the place and bind on the same port, with new secrets.
    Bind(Place),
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
    /// Show how many runs are in flight.
    Runs(usize),
    /// Stop the server gracefully: streams end, runs are interrupted and their cleanups run.
    Stop,
    /// Ask GitHub for a newer release and say what it answered.
    CheckUpdates,
    /// Exit the app.
    Exit,
}

/// The state: the phase, the open project, the recent list and the runs in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lifecycle {
    /// What the app is doing.
    pub phase: Phase,
    project: Option<Place>,
    recent: Vec<PathBuf>,
    runs: usize,
    generation: u64,
    /// The view to show once the next page has loaded.
    view: Option<View>,
    /// A request that came while the app was busy; the newest wins.
    waiting: Option<Request>,
    /// Whether closing the window keeps the app in the Dock (macOS).
    dock: bool,
}

impl Lifecycle {
    /// The app as it starts, binding its first project, with `recent` from the state file.
    pub const fn new(recent: Vec<PathBuf>, dock: bool) -> Self {
        Self { phase: Phase::Starting, project: None, recent, runs: 0, generation: 0, view: None, waiting: None, dock }
    }

    fn open(&mut self, request: Request) -> Vec<Command> {
        match self.phase {
            Phase::Serving => self.serve(request),
            Phase::Quitting => Vec::new(),
            Phase::Starting | Phase::Asking(_) | Phase::Switching(_) => {
                self.waiting = Some(request);
                Vec::new()
            }
        }
    }

    /// Opens `request` while serving: the open project only shows the view; a link for a
    /// project not opened before asks; any other project switches.
    fn serve(&mut self, request: Request) -> Vec<Command> {
        if self.project.as_ref() == Some(&request.project) {
            return [Some(Command::Show), request.view.map(Command::Navigate)].into_iter().flatten().collect();
        }
        if let (Origin::Link, Place::Folder(folder)) = (request.origin, &request.project)
            && !self.recent.contains(folder)
        {
            let question = Question::OpenUnknown(folder.clone());
            self.phase = Phase::Asking(After::Open(Request { origin: Origin::Chosen, ..request }));
            return vec![Command::Show, Command::Ask(question)];
        }
        if self.runs > 0 {
            self.phase = Phase::Asking(After::Switch(request));
            return vec![Command::Show, Command::Ask(Question::StopRuns(self.runs))];
        }
        self.phase = Phase::Switching(request);
        vec![Command::Stop]
    }

    fn bound(&mut self, project: Place, generation: u64) -> Vec<Command> {
        let first = self.project.is_none();
        self.generation = generation;
        if let Place::Folder(folder) = &project {
            state::opened(&mut self.recent, folder);
        }
        self.project = Some(project);
        if self.phase == Phase::Quitting {
            return vec![Command::Stop];
        }
        self.phase = Phase::Serving;
        let load = (!first).then_some(Command::Load);
        let mut commands: Vec<Command> = load.into_iter().chain([Command::Remember(self.recent.clone())]).collect();
        commands.extend(self.next());
        commands
    }

    /// The place could not be served: serve the one before it again, without the view the
    /// request named, else exit.
    fn unbound(&mut self, project: &Place) -> Vec<Command> {
        self.view = None;
        match self.project.clone() {
            Some(previous) if previous != *project && self.phase != Phase::Quitting => vec![Command::Bind(previous)],
            _ => {
                self.phase = Phase::Quitting;
                vec![Command::Exit]
            }
        }
    }

    /// The request that waited, now that the app is serving.
    fn next(&mut self) -> Vec<Command> {
        self.waiting.take().map_or_else(Vec::new, |request| self.serve(request))
    }

    fn counted(&mut self, generation: u64, started: bool) -> Vec<Command> {
        if generation != self.generation {
            return Vec::new();
        }
        self.runs = if started { self.runs + 1 } else { self.runs.saturating_sub(1) };
        vec![Command::Runs(self.runs)]
    }

    /// Closing hides the window while it would stop something (D1603), or always on macOS;
    /// otherwise it quits.
    fn close(&mut self, schedules: bool) -> Vec<Command> {
        if self.dock || schedules || self.runs > 0 || self.phase != Phase::Serving {
            vec![Command::Hide]
        } else {
            self.quit()
        }
    }

    fn quit(&mut self) -> Vec<Command> {
        match self.phase {
            Phase::Quitting | Phase::Asking(_) => Vec::new(),
            Phase::Starting | Phase::Switching(_) => {
                // A bind under way stops once it is done; a stop under way exits.
                self.phase = Phase::Quitting;
                Vec::new()
            }
            Phase::Serving if self.runs > 0 => {
                self.phase = Phase::Asking(After::Quit);
                vec![Command::Show, Command::Ask(Question::StopRuns(self.runs))]
            }
            Phase::Serving => {
                self.phase = Phase::Quitting;
                vec![Command::Stop]
            }
        }
    }

    fn answered(&mut self, yes: bool) -> Vec<Command> {
        let phase = std::mem::replace(&mut self.phase, Phase::Serving);
        let Phase::Asking(after) = phase else {
            self.phase = phase;
            return Vec::new();
        };
        if !yes {
            return self.next();
        }
        match after {
            After::Open(request) => self.serve(request),
            After::Switch(request) => {
                self.phase = Phase::Switching(request);
                vec![Command::Stop]
            }
            After::Quit => {
                self.phase = Phase::Quitting;
                vec![Command::Stop]
            }
        }
    }

    fn stopped(&mut self) -> Vec<Command> {
        self.runs = 0;
        match std::mem::replace(&mut self.phase, Phase::Starting) {
            Phase::Switching(request) => {
                self.view = request.view;
                vec![Command::Runs(0), Command::Bind(request.project)]
            }
            Phase::Quitting => {
                self.phase = Phase::Quitting;
                vec![Command::Exit]
            }
            other => {
                self.phase = other;
                Vec::new()
            }
        }
    }

    /// The view that waited for the page, once the app is serving.
    fn loaded(&mut self) -> Vec<Command> {
        if self.phase == Phase::Serving {
            self.view.take().map(Command::Navigate).into_iter().collect()
        } else {
            Vec::new()
        }
    }
}

/// The next state for `input`, and the commands that carry it out.
pub fn transition(mut state: Lifecycle, input: Input) -> (Lifecycle, Vec<Command>) {
    let commands = match input {
        Input::Open(request) => state.open(request),
        Input::Recent { index, view } => state
            .recent
            .get(index)
            .cloned()
            .map_or_else(Vec::new, |project| state.open(Request { view, ..Request::chosen(project) })),
        Input::Bound { project, generation } => state.bound(project, generation),
        Input::Unbound(project) => state.unbound(&project),
        Input::PageLoaded => state.loaded(),
        Input::RunStarted(generation) => state.counted(generation, true),
        Input::RunEnded(generation) => state.counted(generation, false),
        Input::CloseRequested { schedules } => state.close(schedules),
        Input::QuitRequested => state.quit(),
        Input::Answered(yes) => state.answered(yes),
        Input::Stopped => state.stopped(),
        Input::Show => vec![Command::Show],
        Input::CheckUpdates if state.phase == Phase::Serving => vec![Command::CheckUpdates],
        Input::CheckUpdates => Vec::new(),
    };
    (state, commands)
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
