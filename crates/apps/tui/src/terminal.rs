//! The terminal: raw mode on the alternate screen while the UI runs, restored however it ends.
//! Keys are read on a blocking task and sent over a channel, and what the engine sends back
//! arrives on another, so the loop never waits on the keyboard or the engine while it could
//! be drawing.

use std::io::{self, Stdout, Write};
use std::panic::{self, PanicHookInfo};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use crossterm::execute;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use tokio::sync::mpsc::{self, Receiver};
use vc_engine::Engine;

use crate::clipboard::osc52;
use crate::driver::Driver;
use crate::screen::{Ask, Update};
use crate::{Tui, TuiError, TuiOptions, view};

/// How long the key reader waits for a key before it checks whether the UI has quit.
pub const POLL: Duration = Duration::from_millis(100);
/// Key events, or updates, the senders may get ahead of the UI by.
pub const QUEUE: usize = 64;

/// How the UI ended: whether quitting ended a run or load run still in progress, so the caller
/// knows the work it began may have left a blocking task behind (D406).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::exhaustive_enums, reason = "quitting either interrupts a run in progress or does not")]
pub enum Quit {
    /// No run or load run was in progress.
    Idle,
    /// Quitting ended the run or load run in progress.
    Interrupted,
}

/// Runs the UI over `engine` in this terminal until a key quits it, ending a run still in
/// progress first, and says whether it did. Call it from within a Tokio runtime.
///
/// # Errors
///
/// [`TuiError::Terminal`] when the terminal cannot be set up or drawn on, and
/// [`TuiError::Input`] when the keyboard cannot be read.
pub async fn run(engine: Engine, options: TuiOptions) -> Result<Quit, TuiError> {
    let mut raw = Raw::open()?;
    if options.mouse {
        raw.capture_mouse()?;
    }
    let (sender, keys) = mpsc::channel(QUEUE);
    let reader = tokio::task::spawn_blocking(move || read_keys(&sender));
    let (updates_sender, updates) = mpsc::channel(QUEUE);
    let driver = Driver::new(engine, options.base.clone(), updates_sender);
    let mut session = Session { tui: Tui::new(options), keys, updates, driver, copy: None, size: Rect::default() };
    let drawn = loop {
        match raw.terminal.draw(|frame| session.tui.draw(frame)) {
            Ok(frame) => session.size = frame.area,
            Err(error) => break Err(TuiError::Terminal(error)),
        }
        if let Err(error) = session.copy.take().map_or(Ok(()), |text| copy(&mut raw, &text)) {
            break Err(TuiError::Terminal(error));
        }
        if !session.next().await {
            break Ok(());
        }
    };
    let quit = if session.driver.busy() { Quit::Interrupted } else { Quit::Idle };
    let drawn = drawn.and_then(|()| draw_stopping(&mut raw, &session));
    session.close().await;
    let read = reader.await.map_err(|error| TuiError::Input { reason: error.to_string() })?;
    drawn.and_then(|()| read.map_err(|error| TuiError::Input { reason: error.to_string() })).map(|()| quit)
}

/// Puts `text` on the terminal's clipboard, after the frame (D1583).
fn copy(raw: &mut Raw, text: &str) -> io::Result<()> {
    let out = raw.terminal.backend_mut();
    out.write_all(osc52(text).as_bytes())?;
    out.flush()
}

/// When a run or load run is still in progress, shows that quitting is ending it, as that can
/// take a few seconds.
fn draw_stopping(raw: &mut Raw, session: &Session) -> Result<(), TuiError> {
    if session.driver.busy() {
        raw.terminal.draw(|frame| view::draw_stopping(&session.tui, frame)).map_err(TuiError::Terminal)?;
    }
    Ok(())
}

/// The UI, where its keys and updates come from, and the engine side.
struct Session {
    tui: Tui,
    keys: Receiver<Event>,
    updates: Receiver<Update>,
    driver: Driver,
    /// Text a tab asked to copy, written after the next frame.
    copy: Option<String>,
    /// The terminal's size at the last draw, which a click is hit-tested against.
    size: Rect,
}

impl Session {
    /// Waits for the next key, update or run asked for again, and applies it; `false` once the
    /// UI is to stop.
    async fn next(&mut self) -> bool {
        tokio::select! {
            key = self.keys.recv() => match key {
                Some(Event::Key(key)) => {
                    let ask = self.tui.press(key);
                    self.ask(ask);
                }
                Some(Event::Mouse(mouse)) => {
                    let ask = self.tui.mouse(mouse, self.size);
                    self.ask(ask);
                }
                Some(_) => {}
                None => return false,
            },
            Some(update) = self.updates.recv() => self.tui.update(&update),
            Some(ask) = self.driver.retried() => self.driver.carry(ask),
        }
        drain(&mut self.tui, &mut self.updates);
        !self.tui.quitting()
    }

    /// Stops listening to the keyboard and the engine, then ends the run in progress.
    /// Carries out what a key or click asked for: a copy here, the rest by the driver.
    fn ask(&mut self, ask: Option<Ask>) {
        match ask {
            Some(Ask::Copy(text)) => self.copy = Some(text),
            Some(ask) => self.driver.carry(ask),
            None => {}
        }
    }

    async fn close(self) {
        drop((self.keys, self.updates));
        self.driver.finish().await;
    }
}

/// Applies the updates already waiting, up to a queue's worth, so one frame is drawn for a
/// burst of them rather than one each: drawing after every one lets the engine get ahead.
fn drain(tui: &mut Tui, updates: &mut Receiver<Update>) {
    for _ in 0..QUEUE {
        match updates.try_recv() {
            Ok(update) => tui.update(&update),
            Err(_) => break,
        }
    }
}

/// Sends each terminal event until the UI stops listening.
fn read_keys(sender: &mpsc::Sender<Event>) -> io::Result<()> {
    while !sender.is_closed() {
        if event::poll(POLL)? && sender.blocking_send(event::read()?).is_err() {
            break;
        }
    }
    Ok(())
}

/// The terminal in raw mode on the alternate screen; dropping it restores the terminal, and
/// so does a panic on the UI thread while it is open, before the panic is printed.
pub struct Raw {
    pub terminal: Terminal<CrosstermBackend<Stdout>>,
    mouse: bool,
    _hook: PanicRestore,
}

impl Raw {
    pub fn open() -> io::Result<Self> {
        enable_raw_mode()?;
        let hook = PanicRestore::install(restore);
        let mut raw = Self::restoring(Terminal::new(CrosstermBackend::new(io::stdout())), hook)?;
        execute!(raw.terminal.backend_mut(), EnterAlternateScreen)?;
        raw.terminal.clear()?;
        Ok(raw)
    }

    /// `terminal` wrapped so that raw mode ends even when it could not be made.
    fn restoring(terminal: io::Result<Terminal<CrosstermBackend<Stdout>>>, hook: PanicRestore) -> io::Result<Self> {
        terminal.map(|terminal| Self { terminal, mouse: false, _hook: hook }).inspect_err(|_| {
            let _ = disable_raw_mode();
        })
    }

    /// Hands the terminal back for a while, as to an editor (`vc guide`, D985): leaves the
    /// alternate screen and raw mode and shows the cursor.
    /// Takes the mouse's clicks and wheel from the terminal, until the UI ends or is suspended.
    pub fn capture_mouse(&mut self) -> io::Result<()> {
        execute!(self.terminal.backend_mut(), EnableMouseCapture)?;
        self.mouse = true;
        Ok(())
    }

    pub fn suspend(&mut self) -> io::Result<()> {
        execute!(self.terminal.backend_mut(), DisableMouseCapture, LeaveAlternateScreen, crossterm::cursor::Show)?;
        disable_raw_mode()
    }

    /// Takes the terminal again after [`Raw::suspend`], cleared so the next frame is drawn whole.
    pub fn resume(&mut self) -> io::Result<()> {
        enable_raw_mode()?;
        execute!(self.terminal.backend_mut(), EnterAlternateScreen)?;
        if self.mouse {
            execute!(self.terminal.backend_mut(), EnableMouseCapture)?;
        }
        self.terminal.clear()
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = execute!(self.terminal.backend_mut(), DisableMouseCapture, LeaveAlternateScreen);
        let _ = disable_raw_mode();
        let _ = self.terminal.show_cursor();
    }
}

/// Leaves the alternate screen and raw mode, showing the cursor, for a panic's message.
fn restore() {
    let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen, crossterm::cursor::Show);
    let _ = disable_raw_mode();
}

/// A panic hook, shared so that the one put in front of it can call it and it can be put back.
type Hook = Arc<dyn Fn(&PanicHookInfo<'_>) + Send + Sync + 'static>;

/// The panic hook that runs `restore` when the thread installing it panics, then the hook it
/// replaced, which prints the panic; dropping it puts the replaced hook back. While the UI is
/// up, a panic on another thread, as in an engine task, is held, not printed, as that would
/// write over the screen in raw mode: the terminal stays the UI's, which hears of it as a
/// failed update. Dropping the hook, after the terminal is restored, prints what it held on
/// stderr; once the terminal is restored, or the hook dropped, every panic is printed.
struct PanicRestore {
    previous: Hook,
    up: Arc<AtomicBool>,
    held: std_mpsc::Receiver<String>,
}

impl PanicRestore {
    fn install(restore: impl Fn() + Send + Sync + 'static) -> Self {
        let previous: Hook = Arc::from(panic::take_hook());
        let chained = Arc::clone(&previous);
        let up = Arc::new(AtomicBool::new(true));
        let ui_up = Arc::clone(&up);
        let ui = std::thread::current().id();
        let (keep, held) = std_mpsc::channel();
        panic::set_hook(Box::new(move |info| {
            if std::thread::current().id() == ui && ui_up.swap(false, Ordering::SeqCst) {
                restore();
            }
            if ui_up.load(Ordering::SeqCst) {
                let _ = keep.send(told(info));
            } else {
                chained(info);
            }
        }));
        Self { previous, up, held }
    }
}

/// `thread 'engine' panicked at src/run.rs:4:2:` and the panic's message, as the default
/// hook prints it.
fn told(info: &PanicHookInfo<'_>) -> String {
    let thread = std::thread::current();
    let at = info.location().map_or_else(|| "an unknown place".to_owned(), ToString::to_string);
    let message = info.payload_as_str().unwrap_or("Box<dyn Any>");
    format!("thread '{}' panicked at {at}:\n{message}", thread.name().unwrap_or("<unnamed>"))
}

/// Writes each panic `held` while the UI was up to `out`, one after another.
fn tell_held(held: &std_mpsc::Receiver<String>, out: &mut impl Write) {
    for told in held.try_iter() {
        let _ = writeln!(out, "{told}");
    }
}

impl Drop for PanicRestore {
    fn drop(&mut self) {
        self.up.store(false, Ordering::SeqCst);
        tell_held(&self.held, &mut io::stderr());
        if std::thread::panicking() {
            return;
        }
        let previous = Arc::clone(&self.previous);
        panic::set_hook(Box::new(move |info| previous(info)));
    }
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod tests;
