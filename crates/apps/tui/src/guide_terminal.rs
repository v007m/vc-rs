//! The guide's terminal loop (`vc guide`, D985): it draws the [`Tutor`], hands it keys and
//! carries out what they ask. It looks at the project again after each save the engine's
//! watch reports, each command, each editor session and each run that lands in the history.
//! After each draw it links the file name in the right pane's title (D985, `guide_link`).

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind};
use tokio::sync::mpsc::{self, Receiver, Sender};
use tokio::time::{Interval, MissedTickBehavior};
use vc_engine::Engine;

use crate::guide_command::editor;
use crate::guide_files::{Progress, begin_step, replace_files};
use crate::guide_lesson::lessons;
use crate::guide_link::{self, Linker};
use crate::guide_look::{latest, look};
use crate::guide_screen::{GuideAsk, GuideUpdate, Tutor};
use crate::terminal::{POLL, QUEUE, Raw};
use crate::{Quit, TuiError, guide_view};

/// How often the guide reads the history for a run started outside it.
const HISTORY: Duration = Duration::from_secs(1);

/// Runs the guide over `engine`'s project, from `progress`, until a key quits it, and says
/// whether a command was still running. Call it from within a Tokio runtime.
///
/// # Errors
///
/// [`TuiError::Terminal`] when the terminal cannot be set up or drawn on,
/// [`TuiError::Input`] when the keyboard cannot be read, and [`TuiError::Guide`] when a
/// lesson cannot be read.
pub async fn guide(engine: Engine, progress: Progress) -> Result<Quit, TuiError> {
    let tutor = Tutor::new(lessons()?, &progress);
    let mut raw = Raw::open()?;
    let paused = Arc::new(AtomicBool::new(false));
    let (sender, keys) = mpsc::channel(QUEUE);
    let reading = Arc::clone(&paused);
    let reader = tokio::task::spawn_blocking(move || read_keys(&sender, &reading));
    let (updates_sender, updates) = mpsc::channel(QUEUE);
    let saves = watch_saves(&engine);
    let since_ms = engine.now_ms();
    let mut ticks = tokio::time::interval(HISTORY);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let wires = Wires { keys, paused, updates, sender: updates_sender, saves, ticks };
    let links = guide_link::wanted_here().then(|| Linker::new(engine.root().to_path_buf()));
    let mut session = Session { tutor, engine: Arc::new(engine), since_ms, latest: None, wires, links };
    session.look().await;
    let drawn = loop {
        if let Err(error) = session.draw(&mut raw) {
            break Err(TuiError::Terminal(error));
        }
        if !session.next(&mut raw).await {
            break Ok(());
        }
    };
    let quit = if session.tutor.running() { Quit::Interrupted } else { Quit::Idle };
    drop(session);
    let read = reader.await.map_err(|error| TuiError::Input { reason: error.to_string() })?;
    drawn.and_then(|()| read.map_err(|error| TuiError::Input { reason: error.to_string() })).map(|()| quit)
}

/// Where the guide's keys, updates, saves and history ticks come from.
struct Wires {
    keys: Receiver<Event>,
    /// Set while an editor has the terminal, so the key reader leaves its keys alone.
    paused: Arc<AtomicBool>,
    updates: Receiver<GuideUpdate>,
    sender: Sender<GuideUpdate>,
    saves: Receiver<()>,
    ticks: Interval,
}

/// What woke the guide's loop.
enum Woke {
    /// A terminal event, or `None` once the key reader stopped.
    Key(Option<Event>),
    Update(GuideUpdate),
    Saved,
    Tick,
}

/// The tutor, the engine and what the guide knows of the step it is on.
struct Session {
    tutor: Tutor,
    engine: Arc<Engine>,
    /// When the step began: only runs started since count for it.
    since_ms: u64,
    /// The newest run in the history when the guide last looked.
    latest: Option<String>,
    wires: Wires,
    /// Links the file name in the right pane's title, when links are on.
    links: Option<Linker>,
}

impl Session {
    /// Draws the tutor, then writes the file link over the title it drew.
    fn draw(&mut self, raw: &mut Raw) -> io::Result<()> {
        let tutor = &self.tutor;
        let done = raw.terminal.draw(|frame| guide_view::draw(tutor, frame))?;
        let Some(links) = self.links.as_mut() else { return Ok(()) };
        let bytes = links.update(done.buffer, guide_view::file_title(tutor, done.area))?;
        if bytes.is_empty() {
            return Ok(());
        }
        let mut out = io::stdout();
        out.write_all(&bytes)?;
        out.flush()
    }

    /// Waits for the next key, update, save or tick and applies it; `false` once the guide is
    /// to stop.
    async fn next(&mut self, raw: &mut Raw) -> bool {
        let woke = tokio::select! {
            key = self.wires.keys.recv() => Woke::Key(key),
            Some(update) = self.wires.updates.recv() => Woke::Update(update),
            Some(()) = self.wires.saves.recv() => Woke::Saved,
            _ = self.wires.ticks.tick() => Woke::Tick,
        };
        self.apply(woke, raw).await && !self.tutor.quitting()
    }

    /// Applies what woke the loop; `false` once the keys are gone.
    async fn apply(&mut self, woke: Woke, raw: &mut Raw) -> bool {
        match woke {
            Woke::Key(None) => return false,
            Woke::Key(Some(event)) => self.pressed(event, raw).await,
            Woke::Update(update) => self.updated(update).await,
            Woke::Saved => self.look().await,
            Woke::Tick => self.tick().await,
        }
        true
    }

    /// Hands a pressed key to the tutor and carries out what it asks for.
    async fn pressed(&mut self, event: Event, raw: &mut Raw) {
        let Event::Key(key) = event else { return };
        if key.kind != KeyEventKind::Press {
            return;
        }
        if let Some(ask) = self.tutor.press(key) {
            self.carry(ask, raw).await;
        }
    }

    /// Applies an update; a finished command's files may have changed, so it looks again.
    async fn updated(&mut self, update: GuideUpdate) {
        let ran = matches!(update, GuideUpdate::Ran { .. });
        self.tutor.update(update);
        if ran {
            self.look().await;
        }
    }

    /// Carries out what a key asked for.
    async fn carry(&mut self, ask: GuideAsk, raw: &mut Raw) {
        match ask {
            GuideAsk::Edit { path, line } => self.edit(raw, (path, line)).await,
            GuideAsk::Command(words) => self.command(words),
            GuideAsk::Write(files) => {
                let root = self.engine.root().to_path_buf();
                let written = blocking(move || replace_files(&root, &files)).await;
                self.report(written.map(|_| ()));
                self.look().await;
            }
            GuideAsk::Begin(progress) => self.begin(progress).await,
        }
    }

    /// Begins the step `progress` names: writes its files, saves the progress and looks.
    async fn begin(&mut self, progress: Progress) {
        let root = self.engine.root().to_path_buf();
        let lessons = self.tutor.lessons().to_vec();
        let written = blocking(move || begin_step(&root, &lessons, &progress).and_then(|_| progress.save(&root))).await;
        self.report(written);
        self.since_ms = self.engine.now_ms();
        self.look().await;
    }

    /// Hands the terminal to the learner's editor on `at`'s file and line, then takes it back
    /// and looks.
    async fn edit(&mut self, raw: &mut Raw, at: (String, Option<u32>)) {
        let path = self.engine.root().join(&at.0).display().to_string();
        let chosen = std::env::var("VISUAL").ok().filter(|chosen| !chosen.trim().is_empty());
        let words = match editor(chosen.or_else(|| std::env::var("EDITOR").ok()).as_deref(), &path, at.1) {
            Ok(words) => words,
            Err(why) => {
                self.tutor.update(GuideUpdate::Failed(format!("$VISUAL or $EDITOR: {why}")));
                return;
            }
        };
        self.wires.paused.store(true, Ordering::SeqCst);
        tokio::time::sleep(POLL * 2).await;
        let edited = match raw.suspend() {
            Ok(()) => blocking(move || open_editor(&words)).await,
            Err(error) => Err(TuiError::Terminal(error)),
        };
        let resumed = raw.resume().map_err(TuiError::Terminal);
        self.wires.paused.store(false, Ordering::SeqCst);
        self.report(edited.and(resumed));
        self.look().await;
    }

    /// Runs `vc` with `words` on a task of its own; what it prints comes back as an update.
    fn command(&self, words: Vec<String>) {
        let root = self.engine.root().to_path_buf();
        let sender = self.wires.sender.clone();
        tokio::spawn(async move {
            let ran = tokio::task::spawn_blocking(move || run_vc(root, words)).await;
            let update = ran.unwrap_or_else(|error| GuideUpdate::Failed(format!("the command stopped: {error}")));
            let _ = sender.send(update).await;
        });
    }

    /// Looks at the project when another run landed in the history since the last look.
    async fn tick(&mut self) {
        let engine = Arc::clone(&self.engine);
        if let Ok(Ok(newest)) = tokio::task::spawn_blocking(move || latest(&engine)).await
            && newest != self.latest
        {
            self.look().await;
        }
    }

    /// Looks at the project and hands the tutor what it saw.
    async fn look(&mut self) {
        let engine = Arc::clone(&self.engine);
        let since_ms = self.since_ms;
        let paths = self.paths();
        let seen = blocking(move || look(&engine, since_ms, &paths).map_err(|error| guide_error(&error))).await;
        match seen {
            Ok(seen) => {
                self.latest.clone_from(&seen.latest);
                self.tutor.update(GuideUpdate::Seen(seen));
            }
            Err(error) => self.report(Err(error)),
        }
    }

    /// The files the step is about: its own, those it writes and those its answer writes.
    fn paths(&self) -> Vec<String> {
        let Some(step) = self.tutor.step() else { return Vec::new() };
        let written = step.files.iter().chain(&step.answer).map(|(path, _)| path.clone());
        let mut paths: Vec<String> = std::iter::once(step.file.clone()).chain(written).collect();
        paths.sort();
        paths.dedup();
        paths
    }

    /// Tells the learner when `done` failed.
    fn report(&mut self, done: Result<(), TuiError>) {
        if let Err(error) = done {
            self.tutor.update(GuideUpdate::Failed(error.to_string()));
        }
    }
}

/// Runs `work` on a blocking task, a task that died counted as a failure.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, TuiError> + Send + 'static,
) -> Result<T, TuiError> {
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|error| Err(TuiError::Guide { reason: error.to_string() }))
}

/// Runs the editor `words` name on the terminal and waits for it.
fn open_editor(words: &[String]) -> Result<(), TuiError> {
    let Some((program, args)) = words.split_first() else { return Ok(()) };
    let status = Command::new(program).args(args).status();
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(TuiError::Guide { reason: format!("the editor {program} ended with {status}") }),
        Err(error) => Err(TuiError::Guide { reason: format!("the editor {program} did not start: {error}") }),
    }
}

/// Runs this program, `vc`, with `words` in `root`, with no shell, colours off and no input,
/// and gathers what it prints.
fn run_vc(root: PathBuf, words: Vec<String>) -> GuideUpdate {
    let output = std::env::current_exe().and_then(|vc| {
        Command::new(vc).args(&words).current_dir(root).env("NO_COLOR", "1").stdin(Stdio::null()).output()
    });
    match output {
        Ok(output) => GuideUpdate::Ran {
            output: format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)),
            code: output.status.code(),
            words,
        },
        Err(error) => GuideUpdate::Ran { output: format!("vc did not start: {error}"), code: None, words },
    }
}

/// An engine error as the guide reports it.
fn guide_error(error: &vc_engine::EngineError) -> TuiError {
    TuiError::Guide { reason: error.to_string() }
}

/// Sends each terminal event until the guide stops listening, reading none while `paused`.
fn read_keys(sender: &Sender<Event>, paused: &AtomicBool) -> io::Result<()> {
    while !sender.is_closed() {
        if paused.load(Ordering::SeqCst) {
            std::thread::sleep(POLL);
        } else if event::poll(POLL)? && sender.blocking_send(event::read()?).is_err() {
            break;
        }
    }
    Ok(())
}

/// Each batch of saved files the engine's watch reports, as one `()`; nothing when the
/// project cannot be watched, as the guide also looks after each editor session.
fn watch_saves(engine: &Engine) -> Receiver<()> {
    let (sender, saves) = mpsc::channel(4);
    if let Ok(batches) = engine.watch() {
        tokio::task::spawn_blocking(move || {
            while !sender.is_closed() {
                match batches.recv_timeout(POLL) {
                    Ok(_) if sender.blocking_send(()).is_err() => break,
                    Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
    }
    saves
}
