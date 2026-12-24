//! The docs frames (#113, D1576): the Run and Load tabs of a small `shop` project, drawn through
//! `TestBackend` at 120×34, the size the docs' terminal pictures use. Nothing here is measured: the
//! transport is canned, one instance runs at a time, the seed is 42, the clock is fixed and every
//! duration is a stand-in hashed from what it times, so two renders are the same by construction.
//! `examples/frames.rs` prints them as ANSI for `site/scripts/screenshots/terminals.mjs`, and
//! `tests/frames.rs` holds them.

#![allow(dead_code, reason = "the example and the test each use part of it")]

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::text::Span;
use tokio::sync::mpsc;
use vc_engine::{
    Engine, EngineBuilder, Event, ListKind, ListRequest, RunFeed, RunRequest, RunWatch, Sequenced, interrupts,
};
use vc_testkit::{
    FakeTransport, FakeVcs, FixedTime, MemoryCompileCache, MemoryEnvironment, MemoryHistory, MemorySources,
};
use vc_tui::{Ask, Tui, TuiOptions, Update};

/// What a frame comes back as; the example and the test unwrap it.
pub type Frame = Result<Buffer, Box<dyn Error + Send + Sync>>;

/// The size of the docs' terminal pictures.
pub const SIZE: (u16, u16) = (120, 34);
/// The seed the docs' runs show (`history.mjs`'s `SEED`).
const SEED: u64 = 42;
/// When the docs' first stored run starts: 2026-11-02 09:30 UTC (`project.mjs`'s `FIRST_RUN_AT`).
const FIRST_RUN_AT: u64 = 1_793_611_800_000;

const CONFIG: &[u8] = b"syntaxVersion: 2
profiles:
  - id: dev
    default: true
vars: {baseUrl: 'http://localhost:7421'}
";
const USERS_API: &[u8] = b"baseUrl: ${var.baseUrl}
apis:
  - id: list
    path: /users
  - id: create
    method: POST
    path: /users
    body: {name: Ada, email: ada@example.com}
    expect: {status: 201}
  - id: get
    path: /users/1
";
const USERS_CRUD: &[u8] = b"tests:
  - id: listsUsers
    call: users#list
    expect:
      status: 200
  - id: createsUser
    call: users#create
    expect:
      body: {match: {role: member}}
  - id: getsCreatedUser
    call: users#get
  - id: deletesUser
    call: users#list
    skip: {reason: waits for DELETE}
";
const ORDERS_API: &[u8] = b"baseUrl: ${var.baseUrl}
apis:
  - id: list
    path: /orders
  - id: place
    method: POST
    path: /orders
    body: {sku: a1, quantity: 2}
    expect: {status: 201}
";
const ORDERS_FLOW: &[u8] = b"tests:
  - id: listsOrders
    call: orders#list
  - id: placesOrder
    call: orders#place
";
const PEAK: &[u8] = b"mix:
  - {test: users.crud#listsUsers, weight: 3}
  - {test: orders.flow#listsOrders, weight: 1}
stages:
  - {duration: 5s, users: 20}
  - {duration: 10s, users: 50}
thresholds:
  errorRate: {$lt: 1%}
  p95: {$lt: 250ms}
";

/// The canned answer to a request to `path` with `method`: what the demo would send.
fn answer(method: &str, path: &str) -> (u16, &'static str) {
    match (method, path) {
        ("GET", "/users") => (200, r#"[{"id":1,"name":"Ada","role":"admin"}]"#),
        ("POST", "/users") => (201, r#"{"id":2,"name":"Ada","email":"ada@example.com","role":"guest"}"#),
        ("GET", "/users/1") => (200, r#"{"id":1,"name":"Ada","role":"admin"}"#),
        ("GET", "/orders") => (200, r#"[{"id":7,"sku":"a1","quantity":2}]"#),
        ("POST", "/orders") => (201, r#"{"id":8,"sku":"a1","quantity":2}"#),
        _ => (404, ""),
    }
}

/// The engine over the `shop` project, its clock stopped at the docs' first run.
fn engine() -> Result<Engine, Box<dyn Error + Send + Sync>> {
    let files: [(&str, &[u8]); 6] = [
        ("vibranium.config.yaml", CONFIG),
        ("services/users/users.api.yaml", USERS_API),
        ("services/users/crud.test.yaml", USERS_CRUD),
        ("services/orders/orders.api.yaml", ORDERS_API),
        ("services/orders/flow.test.yaml", ORDERS_FLOW),
        ("load/shop/peak.load.yaml", PEAK),
    ];
    let transport = FakeTransport::new(|request, _| {
        let (code, body) = answer(request.method.as_str(), request.uri.path());
        let mut response = vc_testkit::status(code);
        response.body = body.into();
        if let Ok(json) = "application/json".parse() {
            response.headers.insert("content-type", json);
        }
        Ok(response)
    });
    let history = Arc::new(MemoryHistory::new());
    let engine = EngineBuilder::new(PathBuf::from("/shop"))
        .sources(Arc::new(MemorySources::new(&files)))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .environment(Arc::new(MemoryEnvironment::new(&[])))
        .vcs(Arc::new(FakeVcs::default()))
        .clock(Arc::new(FixedTime::at(FIRST_RUN_AT)))
        .transport(Arc::new(transport))
        .history(history.clone(), history)
        .build()?;
    Ok(engine)
}

/// A hash of `key` that depends on nothing else (FNV-1a, as `history.mjs`'s `hash`).
pub fn hash(key: &str) -> u32 {
    key.chars().fold(0x811c_9dc5, |h: u32, c| (h ^ u32::from(c)).wrapping_mul(0x0100_0193))
}

/// A stand-in duration for what `key` names: a quick call's 12 to 71 milliseconds, as
/// `history.mjs`'s `fixedMs` gives a measured one.
pub fn steady_ms(key: &str) -> u64 {
    12 + u64::from(hash(key) % 60)
}

/// `item` with each time it carries replaced by its stand-in: an exchange's phases and total,
/// keyed by its action and request, and a test's duration, keyed by its test and instance.
fn steady(mut item: RunFeed) -> RunFeed {
    let RunFeed::Event(Sequenced { event, .. }) = &mut item else { return item };
    match event {
        Event::Exchanged { action, exchange, .. } => {
            let key = format!("{action:?} {} {}", exchange.request.method, exchange.request.uri);
            let total = Duration::from_millis(steady_ms(&key));
            let timing = &mut exchange.timing;
            (timing.dns, timing.connect, timing.tls) = (None, Some(total / 10), None);
            (timing.first_byte, timing.download, timing.total) = (total * 8 / 10, total / 10, total);
        }
        Event::TestFinished { result } => {
            let key = format!("{:?} {:?}", result.test, result.instance);
            result.duration = Duration::from_millis(steady_ms(&key) * 3);
        }
        _ => {}
    }
    item
}

/// Presses each key in turn, without modifiers; what the last one asked for.
fn press(tui: &mut Tui, codes: &[KeyCode]) -> Option<Ask> {
    codes.iter().fold(None, |_, code| tui.press(KeyEvent::new(*code, KeyModifiers::NONE)))
}

/// `tui` drawn at [`SIZE`].
fn drawn(tui: &Tui) -> Frame {
    let mut terminal = Terminal::new(TestBackend::new(SIZE.0, SIZE.1))?;
    terminal.draw(|frame| tui.draw(frame))?;
    Ok(terminal.backend().buffer().clone())
}

/// The UI of `shop` under `dev`.
fn shop() -> Tui {
    Tui::new(TuiOptions::new("shop", vec!["dev".to_owned()]))
}

/// The Run tab after `a`, its run done, with `createsUser`, which failed, chosen.
pub async fn run() -> Frame {
    let mut tui = shop();
    let Some(Ask::Run(request)) = press(&mut tui, &[KeyCode::Char('a')]) else { return Err("a runs".into()) };
    let (sender, mut feed) = mpsc::channel(1_024);
    let reports = tempfile::tempdir()?;
    let mut request =
        RunRequest { watch: Some(RunWatch::new(sender)), concurrency: Some(1), seed: Some(SEED), ..*request };
    request.files.out = Some(reports.path().to_path_buf());
    engine()?.run(&request, interrupts().1).await?;
    drop(request);
    while let Some(item) = feed.recv().await {
        tui.update(&Update::Run(steady(item)));
    }
    choose(&mut tui, "createsUser")?;
    drawn(&tui)
}

/// Moves the Run tab's cursor down until the chosen test's pane is titled `label`.
fn choose(tui: &mut Tui, label: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
    for _ in 0..20 {
        if text(&drawn(tui)?).contains(&format!("┌ {label} ")) {
            return Ok(());
        }
        press(tui, &[KeyCode::Char('j')]);
    }
    Err(format!("{label} could not be chosen").into())
}

/// The closed second `second` of the scripted load run: the users of the fixture's stages and
/// fixed curves for the rest.
fn tick(second: u64) -> Update {
    let users = if second <= 5 { 4 * second } else { 20 + 6 * (second - 5) };
    let ms = Duration::from_millis;
    let mut host = vc_engine::HostStats::default();
    (host.cpu_percent, host.memory_bytes, host.connections) = (Some(31), Some(96 * 1024 * 1024), Some(8));
    Update::Load(Event::LoadTick {
        second,
        users: u32::try_from(users).unwrap_or(u32::MAX),
        rps: 18 * users,
        p50: ms(38 + second * 2),
        p90: ms(96 + second * 5),
        p95: ms(120 + second * 8),
        p99: ms(190 + second * 11),
        errors: second / 4,
        breaching: if second >= 10 { vec!["p95".to_owned()] } else { Vec::new() },
        host,
    })
}

/// The Load tab with `shop.peak` running, at its eleventh second.
pub fn load() -> Frame {
    let mut tui = shop();
    if press(&mut tui, &[KeyCode::Char('4')]) != Some(Ask::Scenarios) {
        return Err("the Load tab lists the scenarios".into());
    }
    let files = engine()?.list(&ListRequest { kind: ListKind::Files, ..ListRequest::default() })?.items;
    tui.update(&Update::Scenarios(files.into_iter().filter(|file| file.path.ends_with(".load.yaml")).collect()));
    let Some(Ask::Load(_)) = press(&mut tui, &[KeyCode::Enter]) else { return Err("enter runs it".into()) };
    for second in 1..=11 {
        tui.update(&tick(second));
    }
    drawn(&tui)
}

/// `buffer` as text, one line per row, trailing spaces dropped.
pub fn text(buffer: &Buffer) -> String {
    let (width, height) = (buffer.area.width, buffer.area.height);
    let rows = (0..height).map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>());
    rows.map(|row| row.trim_end().to_owned()).collect::<Vec<_>>().join("\n")
}

/// `buffer` as truecolor SGR ANSI, a line per row: what a terminal shows, for the docs' xterm.
pub fn ansi(buffer: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buffer.area.height {
        let mut skip = 0;
        let mut last = String::new();
        for x in 0..buffer.area.width {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let cell = &buffer[(x, y)];
            let sgr = sgr(cell.fg, cell.bg, cell.modifier);
            if sgr != last {
                out.push_str(&sgr);
                last = sgr;
            }
            out.push_str(cell.symbol());
            skip = Span::raw(cell.symbol()).width().saturating_sub(1);
        }
        out.push_str("\u{1b}[0m");
        if y + 1 < buffer.area.height {
            out.push_str("\r\n");
        }
    }
    out
}

/// The escape that sets `fg`, `bg` and `modifier`, from a reset.
fn sgr(fg: Color, bg: Color, modifier: Modifier) -> String {
    let mut codes = String::from("\u{1b}[0");
    for (flag, code) in [
        (Modifier::BOLD, 1),
        (Modifier::DIM, 2),
        (Modifier::ITALIC, 3),
        (Modifier::UNDERLINED, 4),
        (Modifier::REVERSED, 7),
    ] {
        if modifier.contains(flag) {
            let _ = write!(codes, ";{code}");
        }
    }
    if let Color::Rgb(r, g, b) = fg {
        let _ = write!(codes, ";38;2;{r};{g};{b}");
    }
    if let Color::Rgb(r, g, b) = bg {
        let _ = write!(codes, ";48;2;{r};{g};{b}");
    }
    codes.push('m');
    codes
}
