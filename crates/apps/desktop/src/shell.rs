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
use crate::lifecycle::{Command, Input, Lifecycle, Question, Schedules, transition};
use crate::login_env::LoginVars;
use crate::notify::{self, Counter};
use crate::prompts::{self, Prompt};
use crate::serve::{self, Binding, Serving};
use crate::state::{self, Place, State};
use crate::window::{self, MAIN, Wiring};
use crate::{links, menu, requests, tray};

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
    runs: usize,
    /// The port the window's navigation lock allows: the server's that serves now.
    port: watch::Sender<u16>,
    /// Where each server sends the page's requests of the shell (D1687).
    requests: mpsc::Sender<ShellRequest>,
}

impl Shell {
    /// Serves the first place (D1684) on the remembered port (else a free one), opens the window,
    /// puts up the tray and listens for links and the page's requests; the lifecycle then starts
    /// from that first bind.
    ///
    /// # Errors
    ///
    /// [`DesktopError`] when the place cannot be served or the window cannot open.
    pub fn start(app: &App, runtime: &Runtime, start: Start) -> Result<(Self, Lifecycle), DesktopError> {
        let data = app.path().app_data_dir()?;
        let mut state = state::load(&data);
        let engine = serve::engine(&state::first(start.folder, state.last.clone()), &data, start.login.clone())?;
        let place = serve::placed(&engine);
        let (requests, asked) = mpsc::channel(requests::QUEUE);
        let binding = binding(&state, &place, requests.clone());
        let (serving, notices) = runtime.block_on(serve::start(runtime.handle(), engine, binding))?;
        runtime.spawn(requests::forward(asked, start.inputs.clone()));
        // Bound goes first, before the window's page loads and before any run notice (D1812, D1814).
        let counter = Counter { inputs: start.inputs.clone(), generation: 1 };
        drop(start.inputs.send(counter.bound(place.clone())));
        let (port, locked) = watch::channel(serving.port);
        window::open(app.handle(), &serving.launch, &Wiring { inputs: start.inputs.clone(), port: locked })?;
        if let Err(error) = tray::show(app.handle()) {
            eprintln!("vc-desktop: no tray icon: {error}");
        }
        links::listen(app, &start.inputs);
        notify::post(app.handle().clone(), notices, counter);
        let lifecycle = Lifecycle::new(state.recent.clone(), cfg!(target_os = "macos"));
        (state.port, state.last) = (Some(serving.port), Some(place));
        let (app, runtime, inputs, login) = (app.handle().clone(), runtime.handle().clone(), start.inputs, start.login);
        let serving = Some(serving);
        let shell = Self { app, runtime, inputs, serving, state, data, login, generation: 1, runs: 0, port, requests };
        Ok((shell, lifecycle))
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
            return Input::CloseRequested { schedules: self.serving.as_ref().is_some_and(|s| fires(&s.engine)) };
        }
        input
    }

    async fn carry_out(&mut self, command: Command) {
        match command {
            Command::Bind(place, schedules) => self.bind(place, schedules).await,
            Command::Load => self.load(),
            Command::Navigate(view) => self.navigate(view).await,
            Command::Ask(question) => self.ask(&question),
            Command::Show => window::focus(&self.app),
            Command::Hide => window::hide(&self.app),
            Command::Remember(recent) => self.remember(recent),
            Command::Runs(runs) => {
                self.runs = runs;
                drop(tray::update(&self.app, &self.state.recent, runs));
            }
            Command::Stop => self.stop().await,
            Command::CheckUpdates => self.check_updates(),
            Command::Exit => self.app.exit(0),
        }
    }

    /// Serves `place`, with new secrets, on the port it used (else a free one), running or
    /// holding its schedules.
    async fn bind(&mut self, place: Place, schedules: Schedules) {
        if let Err(error) = self.serve(&place, schedules).await {
            notify::note(&self.app, "Cannot open the project", &error.to_string());
            drop(self.inputs.send(Input::Unbound(place)));
        }
    }

    /// Serves `place` and says so before its run notices are posted, so none is counted as an
    /// older server's (D1812).
    async fn serve(&mut self, place: &Place, schedules: Schedules) -> Result<(), DesktopError> {
        let engine = serve::engine(place, &self.data, self.login.clone())?;
        let served = serve::placed(&engine);
        let binding = Binding { schedules, ..binding(&self.state, &served, self.requests.clone()) };
        let (serving, notices) = serve::start(&self.runtime, engine, binding).await?;
        self.generation += 1;
        let counter = Counter { inputs: self.inputs.clone(), generation: self.generation };
        drop(self.inputs.send(counter.bound(served.clone())));
        notify::post(self.app.clone(), notices, counter);
        (self.state.port, self.state.last) = (Some(serving.port), Some(served));
        self.serving = Some(serving);
        Ok(())
    }

    /// Shows the new server's launch URL, once the window's lock allows its port.
    fn load(&self) {
        let Some(serving) = &self.serving else { return };
        self.port.send_replace(serving.port);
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
        if let Err(error) = state::save(&self.data, &self.state) {
            eprintln!("vc-desktop: cannot save the recent projects: {error}");
        }
        drop(menu::bar(&self.app, &self.state.recent).and_then(|bar| self.app.set_menu(bar)));
        drop(tray::update(&self.app, &self.state.recent, self.runs));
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

/// How a server for `place` is bound: on the remembered port, else a free one, sending the page's
/// requests to `requests`, and listing the recent projects as they will be once `place` is open.
fn binding(state: &State, place: &Place, requests: mpsc::Sender<ShellRequest>) -> Binding {
    let mut recent = state.recent.clone();
    if let Place::Folder(root) = place {
        state::opened(&mut recent, root);
    }
    let recent = requests::listed(&recent, std::env::home_dir().as_deref());
    Binding { port: serve::free(state.port), requests, recent, schedules: Schedules::Run }
}

/// Whether the project has a schedule that fires, so closing the window must not stop it.
fn fires(engine: &Engine) -> bool {
    engine.schedules().is_ok_and(|schedules| schedules.iter().any(|schedule| schedule.next_ms.is_some()))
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
