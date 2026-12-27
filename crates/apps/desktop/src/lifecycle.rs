//! The app's lifecycle (D1594, D1603): a pure state machine, `transition(state, input) ->
//! (state, commands)`. The shell carries out the commands and sends back what happened; nothing
//! here touches the window, the server or the disk, so every path is tested without a webview.

use std::path::PathBuf;

use crate::deep_link::View;
use crate::state::{self, Place};

#[path = "lifecycle_io.rs"]
mod io;

pub use io::{After, Command, Grant, Input, Origin, Phase, Question, Request, Schedules};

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
    /// Whether the window is loading a new server's launch page, which signs it in: a view
    /// waits for it, so the sign-in is never cut off (D1814).
    loading: bool,
    /// A quit that came while a question was up, carried out once it is answered (D1815).
    quit_after: bool,
    /// The schedules of the place served, and what the place being bound may run (D1836).
    schedules: (Schedules, Grant),
    /// The projects a link opened that the person has not opened themselves since: their
    /// schedules stay held, across starts too (D1819).
    held: Vec<PathBuf>,
    /// Which try the place being bound is (D1829).
    retry: Retry,
}

/// Which try a bind is: the place asked for, the one served before it again, or the Scratch Pad
/// as the last resort, after which the app exits (D1829).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retry {
    /// The place a request, a link or the start asked for.
    Asked,
    /// The place served before it, again.
    Again,
    /// The Scratch Pad, when neither could be served.
    LastResort,
}

impl Lifecycle {
    /// The app as it starts, binding its first project, with `recent` from the state file.
    pub const fn new(recent: Vec<PathBuf>, dock: bool) -> Self {
        Self {
            phase: Phase::Starting,
            project: None,
            recent,
            runs: 0,
            generation: 0,
            view: None,
            waiting: None,
            dock,
            loading: false,
            quit_after: false,
            schedules: (Schedules::Run, Grant::any(Schedules::Run)),
            held: Vec::new(),
            retry: Retry::Asked,
        }
    }

    /// The same app, with `held` from the state file, the projects whose schedules are held,
    /// and the schedules its first place is served with.
    #[must_use]
    pub fn holding(self, held: Vec<PathBuf>, first: Schedules) -> Self {
        Self { held, schedules: (first, Grant::any(first)), ..self }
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

    /// Opens `request` while serving: the open project only shows the view, unless the person
    /// opens a project whose schedules are held, which serves it again with them (D1813); a link
    /// for a project not opened before asks; any other project switches.
    fn serve(&mut self, request: Request) -> Vec<Command> {
        let releases = self.schedules.0 == Schedules::Held && request.origin == Origin::Chosen;
        if self.serves(&request.project) && !releases {
            return self.show(request.view);
        }
        if let (Origin::Link, Place::Folder(folder)) = (request.origin, &request.project)
            && !io::inside(folder, &self.recent)
        {
            let question = Question::OpenUnknown(folder.clone());
            self.phase = Phase::Asking(After::Open(Request { origin: Origin::Confirmed, ..request }));
            return vec![Command::Show, Command::Ask(question)];
        }
        if self.runs > 0 {
            self.phase = Phase::Asking(After::Switch(request));
            return vec![Command::Show, Command::Ask(Question::StopRuns(self.runs))];
        }
        self.phase = Phase::Switching(request);
        vec![Command::Stop]
    }

    /// Whether `place` is the open project. A folder inside it may be another project, nested in
    /// it, so a link to one is bound like any other, and the root it opens decides (D1836).
    fn serves(&self, place: &Place) -> bool {
        self.project.as_ref() == Some(place)
    }

    /// Shows the window and `view`; while the launch page loads, the view waits for it.
    fn show(&mut self, view: Option<View>) -> Vec<Command> {
        if self.loading {
            if view.is_some() {
                self.view = view;
            }
            return vec![Command::Show];
        }
        [Some(Command::Show), view.map(Command::Navigate)].into_iter().flatten().collect()
    }

    fn bound(&mut self, project: Place, generation: u64) -> Vec<Command> {
        let first = self.project.is_none();
        self.generation = generation;
        self.loading = true;
        self.retry = Retry::Asked;
        self.schedules.0 = self.schedules.1.at(&project);
        let hold = self.held_with(&project);
        self.project = Some(project);
        if self.phase == Phase::Quitting {
            return vec![Command::Stop];
        }
        self.phase = Phase::Serving;
        let load = (!first).then_some(Command::Load);
        let mut commands: Vec<Command> =
            load.into_iter().chain([Command::Remember(self.recent.clone())]).chain(hold).collect();
        commands.extend(self.next());
        commands
    }

    /// Puts `project` first in the recent list and holds its schedules or not, as it is bound;
    /// the held list, when that changed it. A held project that left the recent list is held no
    /// more, as a link for it asks again (D1819).
    /// A project already in the recent list and not held is never held: its schedules wait for
    /// this one server only (D1831). A root the bind did not vouch for is neither (D1836).
    fn held_with(&mut self, project: &Place) -> Option<Command> {
        let Place::Folder(folder) = project else { return None };
        if !self.schedules.1.vouches(project) {
            return None;
        }
        let holds = self.held.contains(folder) || !self.recent.contains(folder);
        state::opened(&mut self.recent, folder);
        let before = self.held.clone();
        self.held.retain(|held| held != folder && self.recent.contains(held));
        if self.schedules.0 == Schedules::Held && holds {
            self.held.insert(0, folder.clone());
        }
        (self.held != before).then(|| Command::Hold(self.held.clone()))
    }

    /// The place could not be served (D1829): serve the one before it again, with the schedules
    /// it had and without the view the request named. That is the same project when only its
    /// schedules were to change, as when a held project's are released. When that cannot be
    /// served either, or there is none, serve the Scratch Pad; exit only when it fails too.
    fn unbound(&mut self, project: &Place) -> Vec<Command> {
        self.view = None;
        let next = match (self.retry, self.project.clone()) {
            _ if self.phase == Phase::Quitting => None,
            (Retry::Asked, Some(previous)) => Some((previous, Grant::any(self.schedules.0), Retry::Again)),
            (Retry::Asked | Retry::Again, _) if *project != Place::Scratchpad => {
                Some((Place::Scratchpad, Grant::any(Schedules::Run), Retry::LastResort))
            }
            _ => None,
        };
        let Some((place, grant, retry)) = next else {
            self.phase = Phase::Quitting;
            return vec![Command::Exit];
        };
        self.retry = retry;
        self.schedules.1 = grant.clone();
        vec![Command::Bind(place, grant)]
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
            Phase::Quitting | Phase::Asking(After::Quit) => Vec::new(),
            Phase::Asking(_) => {
                self.quit_after = true;
                Vec::new()
            }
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
        if std::mem::take(&mut self.quit_after) {
            return self.quit_answered(yes, &after);
        }
        // A view asked for before the question never shows after it (D1832).
        self.view = None;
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

    /// The answer to a question a quit came during: the app quits, and a yes to stopping the
    /// runs counts for the quit, so it is not asked again (D1815).
    fn quit_answered(&mut self, yes: bool, after: &After) -> Vec<Command> {
        self.waiting = None;
        if yes && matches!(after, After::Switch(_)) {
            self.phase = Phase::Quitting;
            return vec![Command::Stop];
        }
        self.quit()
    }

    fn stopped(&mut self) -> Vec<Command> {
        self.runs = 0;
        match std::mem::replace(&mut self.phase, Phase::Starting) {
            Phase::Switching(request) => {
                self.schedules.1 = Grant::of(&request, &self.held, &self.recent);
                self.view = request.view;
                vec![Command::Runs(0), Command::Bind(request.project, self.schedules.1.clone())]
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

    /// The person kept the page's unsaved edits: a switch or a quit waiting for the stop is
    /// called off, and the app goes on serving (D1823). A server bound while a quit waited has
    /// not shown its page yet, so it is loaded now (D1832).
    fn kept(&mut self) -> Vec<Command> {
        if !matches!(self.phase, Phase::Switching(_) | Phase::Quitting) || self.project.is_none() {
            return Vec::new();
        }
        self.phase = Phase::Serving;
        self.waiting = None;
        if self.loading { vec![Command::Load] } else { Vec::new() }
    }

    /// The view that waited for the page, shown once the app is serving. A page that loads while
    /// a question is up drops it, so it never shows after the answer (D1832); while the next
    /// server is bound, the view is the next page's and waits for it.
    fn loaded(&mut self) -> Vec<Command> {
        self.loading = false;
        match self.phase {
            Phase::Serving => self.view.take().map(Command::Navigate).into_iter().collect(),
            Phase::Asking(_) => {
                self.view = None;
                Vec::new()
            }
            Phase::Starting | Phase::Switching(_) | Phase::Quitting => Vec::new(),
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
        Input::Kept => state.kept(),
        Input::Show => vec![Command::Show],
        Input::CheckUpdates if state.phase == Phase::Serving => vec![Command::CheckUpdates],
        Input::CheckUpdates => Vec::new(),
    };
    (state, commands)
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
