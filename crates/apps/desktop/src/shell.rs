//! The shell (D1594, D1595): one task that owns the server, the state file and the menus. It
//! feeds each input to the lifecycle and carries out the commands that come back. The window,
//! the menus, the tray and the plugins only send inputs, so nothing is shared between tasks and
//! nothing is locked.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{App, AppHandle, Manager as _};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::watch;
use vc_engine::{Engine, ListKind, ListRequest};
use vc_server::ShellRequest;

use crate::deep_link::View;
use crate::error::DesktopError;
use crate::lifecycle::{Command, Grant, Input, Lifecycle, Question, Schedules, transition};
use crate::login_env::LoginVars;
use crate::notify::{self, Counter};
use crate::prompts::{self, Prompt};
use crate::serve::{self, Binding, Serving};
use crate::state::{self, Place, State};
use crate::window::{self, MAIN, Wiring};
use crate::{links, menu, paths, requests, tray, unsaved};

/// This app's version, which Check for Updates… compares with the latest release.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the shell starts from.
pub struct Start {
    /// The folder the app was started with, served first; else the last place, else the
    /// Scratch Pad (D1684).
    pub folder: Option<PathBuf>,
    /// The login shell's variables, for every engine the shell builds (D1605).
    pub login: Option<LoginVars>,
    /// Where the window, the menus and the plugins send what happened.
    pub inputs: UnboundedSender<Input>,
}

/// The task that owns the server and carries out the lifecycle's commands.
pub struct Shell {
    app: AppHandle,
    runtime: Handle,
    inputs: UnboundedSender<Input>,
    serving: Option<Serving>,
    state: State,
    data: PathBuf,
    login: Option<LoginVars>,
    /// The number of the last bind, which its run notices carry.
    generation: u64,
    /// The bind whose page the window shows: an older one's page is dead, its server stopped.
    shown: u64,
    runs: usize,
    /// The port the window's navigation lock allows: the server's that serves now.
    port: watch::Sender<u16>,
    /// Where each server sends the page's requests of the shell (D1687).
    requests: mpsc::Sender<ShellRequest>,
}

impl Shell {
    /// Serves the first place (D1684) on the remembered port (else a free one), or the Scratch
    /// Pad when it cannot be served (D1822), opens the window, puts up the tray and listens for
    /// links and the page's requests; the lifecycle then starts from that first bind.
    ///
    /// # Errors
    ///
    /// [`DesktopError`] when neither place can be served or the window cannot open.
    pub fn start(app: &App, runtime: &Runtime, start: Start) -> Result<(Self, Lifecycle), DesktopError> {
        let data = app.path().app_data_dir()?;
        let mut state = state::load(&data);
        let given =
            start.folder.map(|folder| std::fs::canonicalize(&folder).map_or(folder, |real| paths::plain(&real)));
        state.held.retain(|held| Some(held) != given.as_ref());
        let first = state::first(given, state.last.clone());
        let schedules = Schedules::at(&first, &state.held);
        let (requests, asked) = mpsc::channel(requests::QUEUE);
        let (port, locked) = watch::channel(0);
        let (app, inputs, login) = (app, start.inputs, start.login);
        let held = state.held.clone();
        let parts = (app.handle().clone(), runtime.handle().clone(), inputs.clone());
        let mut shell = Self::new(parts, (state, data, login), (port, requests));
        let served = runtime.block_on(shell.first(&first, schedules))?;
        runtime.spawn(requests::forward(asked, inputs.clone()));
        let (launch, bound) =
            shell.serving.as_ref().map(|s| (s.launch.clone(), s.port)).ok_or(DesktopError::BadLaunch)?;
        shell.port.send_replace(bound);
        shell.shown = shell.generation;
        window::open(app.handle(), &launch, &Wiring { inputs: inputs.clone(), port: locked })?;
        if let Err(error) = tray::show(app.handle()) {
            eprintln!("vc-desktop: no tray icon: {error}");
        }
        links::listen(app, &inputs);
        let lifecycle = Lifecycle::new(shell.state.recent.clone(), cfg!(target_os = "macos")).holding(held, served);
        Ok((shell, lifecycle))
    }

    /// The shell, serving nothing yet.
    fn new(
        (app, runtime, inputs): (AppHandle, Handle, UnboundedSender<Input>),
        (state, data, login): (State, PathBuf, Option<LoginVars>),
        (port, requests): (watch::Sender<u16>, mpsc::Sender<ShellRequest>),
    ) -> Self {
        let (generation, shown, runs) = (0, 0, 0);
        Self { app, runtime, inputs, serving: None, state, data, login, generation, shown, runs, port, requests }
    }

    /// Serves `first` with `schedules`, else the Scratch Pad, saying why `first` could not be
    /// served; the schedules it serves with (D1822).
    async fn first(&mut self, first: &Place, schedules: Schedules) -> Result<Schedules, DesktopError> {
        let Err(error) = self.serve(first, &Grant::any(schedules)).await else { return Ok(schedules) };
        let Some(instead) = state::fallback(first) else { return Err(error) };
        notify::note(&self.app, "Cannot open the project", &format!("{error}. The Scratch Pad is open instead."));
        self.serve(&instead, &Grant::any(Schedules::Run)).await.map(|()| Schedules::Run)
    }

    /// Feeds every input to the lifecycle and carries out its commands, until the app exits.
    pub async fn run(mut self, mut lifecycle: Lifecycle, mut inputs: UnboundedReceiver<Input>) {
        while let Some(input) = inputs.recv().await {
            let (next, commands) = transition(lifecycle, self.enriched(input));
            lifecycle = next;
            for command in commands {
                self.carry_out(command).await;
            }
        }
    }

    /// `input`, with what only the server knows: whether the project has schedules that fire.
    fn enriched(&self, input: Input) -> Input {
        if matches!(input, Input::CloseRequested { .. }) {
            return Input::CloseRequested { schedules: self.serving.as_ref().is_some_and(Serving::fires) };
        }
        input
    }

    async fn carry_out(&mut self, command: Command) {
        match command {
            Command::Bind(place, grant) => self.bind(place, &grant).await,
            Command::Load => self.load(),
            Command::Navigate(view) => self.navigate_unless_kept(view).await,
            Command::Ask(question) => self.ask(&question),
            Command::Show => window::focus(&self.app),
            Command::Hide => window::hide(&self.app),
            Command::Remember(recent) => self.remember(recent),
            Command::Hold(held) => {
                self.state.held = held;
                self.save();
            }
            Command::Runs(runs) => {
                self.runs = runs;
                drop(tray::update(&self.app, &self.state.recent, runs));
            }
            Command::Stop => self.stop_unless_kept().await,
            Command::CheckUpdates => self.check_updates(),
            Command::Exit => self.app.exit(0),
        }
    }

    /// Serves `place`, with new secrets, on the port it used (else a free one), running or
    /// holding its schedules as `grant` says.
    async fn bind(&mut self, place: Place, grant: &Grant) {
        if let Err(error) = self.serve(&place, grant).await {
            notify::note(&self.app, "Cannot open the project", &error.to_string());
            drop(self.inputs.send(Input::Unbound(place)));
        }
    }

    /// Serves `place` and says so before its run notices are posted, so none is counted as an
    /// older server's (D1812). Its schedules are settled from the root the engine opened before
    /// the scheduler starts, so a root `grant` does not vouch for never runs one (D1836).
    async fn serve(&mut self, place: &Place, grant: &Grant) -> Result<(), DesktopError> {
        let engine = serve::engine(place, &self.data, self.login.clone())?;
        let served = serve::placed(&engine);
        let listed = grant.vouches(&served).then_some(&served);
        let binding = Binding { schedules: grant.at(&served), ..binding(&self.state, listed, self.requests.clone()) };
        let (serving, notices) = serve::start(&self.runtime, engine, binding).await?;
        self.generation += 1;
        let counter = Counter { inputs: self.inputs.clone(), generation: self.generation };
        drop(self.inputs.send(counter.bound(served.clone())));
        notify::post(self.app.clone(), notices, counter);
        self.state.port = Some(serving.port);
        self.state.last = grant.last(served, self.state.last.take());
        self.serving = Some(serving);
        Ok(())
    }

    /// Shows the new server's launch URL, once the window's lock allows its port.
    fn load(&mut self) {
        let Some(serving) = &self.serving else { return };
        self.port.send_replace(serving.port);
        self.shown = self.generation;
        if let Some(window) = self.app.get_webview_window(MAIN) {
            drop(window.navigate(serving.launch.clone()));
        }
        window::focus(&self.app);
    }

    async fn navigate(&self, view: View) {
        let Some(serving) = &self.serving else { return };
        let file = match &view {
            View::Tests(id) => test_file(Arc::clone(&serving.engine), id.clone()).await,
            View::Run(_) | View::Client | View::Page(_) => None,
        };
        if let Some(window) = self.app.get_webview_window(MAIN) {
            drop(window.navigate(view.page(&serving.launch, file.as_deref())));
        }
    }

    /// Asks `question` without holding the shell up; the answer comes back as an input.
    fn ask(&self, question: &Question) {
        let prompt = prompts::question(question);
        let inputs = self.inputs.clone();
        tauri::async_runtime::spawn(async move {
            let yes = dialog(&prompt).await;
            drop(inputs.send(Input::Answered(yes)));
        });
    }

    fn remember(&mut self, recent: Vec<PathBuf>) {
        self.state.recent = recent;
        self.save();
        drop(menu::bar(&self.app, &self.state.recent).and_then(|bar| self.app.set_menu(bar)));
        drop(tray::update(&self.app, &self.state.recent, self.runs));
    }

    fn save(&self) {
        if let Err(error) = state::save(&self.data, &self.state) {
            eprintln!("vc-desktop: cannot save the app's state: {error}");
        }
    }

    /// Shows `view`, unless the page holds unsaved edits the person keeps (D1823).
    async fn navigate_unless_kept(&self, view: View) {
        if !self.keeps_edits().await {
            self.navigate(view).await;
        }
    }

    /// Stops the server, unless the page holds unsaved edits the person keeps: the lifecycle is
    /// then told the stop is off (D1823).
    async fn stop_unless_kept(&mut self) {
        if self.keeps_edits().await {
            drop(self.inputs.send(Input::Kept));
        } else {
            self.stop().await;
        }
    }

    /// Whether the page holds unsaved edits and the person keeps them; when they discard them,
    /// the page is told, so it does not ask again as it unloads.
    async fn keeps_edits(&self) -> bool {
        // The page of a server that has stopped cannot save its edits, so it is not asked (D1832).
        if !unsaved::live(self.shown, self.generation, self.serving.is_some()) {
            return false;
        }
        let Some(window) = self.app.get_webview_window(MAIN) else { return false };
        let (sender, mut reply) = mpsc::unbounded_channel();
        if window.eval_with_callback(unsaved::ASK, move |answer| drop(sender.send(answer))).is_err() {
            return false;
        }
        let answer = tokio::time::timeout(unsaved::WAIT, reply.recv()).await;
        if !answer.is_ok_and(|answer| answer.is_some_and(|answer| unsaved::unsaved(&answer))) {
            return false;
        }
        let discard = dialog(&prompts::discard()).await;
        if discard {
            drop(window.eval(unsaved::DISCARDED));
        }
        !discard
    }

    /// Stops the server and waits for its cleanups, then says so.
    async fn stop(&mut self) {
        if let Some(serving) = self.serving.take() {
            serving.stop().await;
        }
        drop(self.inputs.send(Input::Stopped));
    }

    /// Asks GitHub for a newer release on demand (D1604, D1021), and offers its page.
    fn check_updates(&self) {
        let Some(serving) = &self.serving else { return };
        let engine = Arc::clone(&serving.engine);
        tauri::async_runtime::spawn(async move {
            let newer = engine.newer_release(VERSION).await.map_err(|error| error.to_string());
            let open = dialog(&prompts::updates(&newer, VERSION)).await;
            if let (true, Ok(Some(version))) = (open, &newer) {
                drop(tauri_plugin_opener::open_url(prompts::release_page(version), None::<&str>));
            }
        });
    }
}

/// How a server is bound: on the remembered port, else a free one, sending the page's requests
/// to `requests`, and listing the recent projects as they will be once `listed` is open, the
/// place served when it is remembered (D1836).
fn binding(state: &State, listed: Option<&Place>, requests: mpsc::Sender<ShellRequest>) -> Binding {
    let mut recent = state.recent.clone();
    if let Some(Place::Folder(root)) = listed {
        state::opened(&mut recent, root);
    }
    let recent = requests::listed(&recent, std::env::home_dir().as_deref());
    Binding { port: serve::free(state.port), requests, recent, schedules: Schedules::Run }
}

/// The path of the test file with ID `id`, when the project compiles and has it.
async fn test_file(engine: Arc<Engine>, id: String) -> Option<String> {
    let request = ListRequest { kind: ListKind::Files, ..ListRequest::default() };
    let listed = tokio::task::spawn_blocking(move || engine.list(&request)).await.ok()?.ok()?;
    listed.items.into_iter().find(|item| item.id == id).map(|item| item.path)
}

/// Shows `prompt` as a native dialog; whether its yes button was pressed.
async fn dialog(prompt: &Prompt) -> bool {
    let yes = prompt.yes.to_owned();
    let buttons = prompt.no.map_or_else(
        || rfd::MessageButtons::OkCustom(yes.clone()),
        |no| rfd::MessageButtons::OkCancelCustom(yes.clone(), no.to_owned()),
    );
    let answer = rfd::AsyncMessageDialog::new()
        .set_title(&prompt.title)
        .set_description(&prompt.description)
        .set_buttons(buttons)
        .show()
        .await;
    prompts::accepted(&answer, prompt.yes)
}
