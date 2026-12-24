//! The mouse (D1626): a click on a tab chooses it, a click on a row chooses it and a second
//! click opens it as `enter` does, never the first, even on the row the cursor starts on
//! (D1628), and the wheel moves as `↑` and `↓` do; hit-tested against the layout the views
//! draw with.

mod support;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use support::{Outcome, carry, engine, press, screen, tui};
use vc_engine::{ListKind, ListRequest, RunId, RunRow, RunStart, SelectRequest, Totals};
use vc_tui::{Ask, Tui, Update};

const SIZE: (u16, u16) = (100, 24);
const AREA: Rect = Rect { x: 0, y: 0, width: SIZE.0, height: SIZE.1 };

/// Where `text` first shows on `tui`'s screen: its column and row.
fn find(tui: &Tui, text: &str) -> Outcome<(u16, u16)> {
    let shown = screen(tui, SIZE);
    for (row, line) in shown.lines().enumerate() {
        if let Some(at) = line.find(text) {
            return Ok((u16::try_from(line[..at].chars().count())?, u16::try_from(row)?));
        }
    }
    Err(format!("`{text}` is not on the screen:\n{shown}").into())
}

/// `kind` at `(column, row)`.
fn mouse(tui: &mut Tui, kind: MouseEventKind, (column, row): (u16, u16)) -> Option<Ask> {
    tui.mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE }, AREA)
}

/// A left click on the first place `text` shows.
fn click(tui: &mut Tui, text: &str) -> Outcome<Option<Ask>> {
    let at = find(tui, text)?;
    Ok(mouse(tui, MouseEventKind::Down(MouseButton::Left), at))
}

/// The UI after a run of every test, and another driven by keys to compare with.
async fn ran() -> Outcome<(Tui, Tui)> {
    let (mut clicked, mut keyed) = (tui(), tui());
    for tui in [&mut clicked, &mut keyed] {
        let ask = press(tui, &[KeyCode::Char('a')]);
        carry(tui, ask).await?;
    }
    Ok((clicked, keyed))
}

#[test]
fn a_click_on_a_tab_chooses_it_and_elsewhere_in_the_header_does_nothing() {
    let mut tui = tui();
    click(&mut tui, "History").unwrap();
    assert_eq!(tui.tab(), "History");
    click(&mut tui, "6 Call").unwrap();
    assert_eq!(tui.tab(), "Call");
    click(&mut tui, "vibranium").unwrap();
    assert_eq!(tui.tab(), "Call");
    press(&mut tui, &[KeyCode::Char('?')]);
    click(&mut tui, "1 Run").unwrap();
    assert_eq!(tui.tab(), "Call", "not while the help is open");
}

#[tokio::test]
async fn a_click_chooses_a_test_and_a_second_click_opens_it() {
    let (mut clicked, mut keyed) = ran().await.unwrap();
    assert_eq!(click(&mut clicked, "createsUser").unwrap(), None);
    press(&mut keyed, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(screen(&clicked, SIZE), screen(&keyed, SIZE));
    click(&mut clicked, "✕ createsUser").unwrap();
    press(&mut keyed, &[KeyCode::Enter]);
    assert_eq!(screen(&clicked, SIZE), screen(&keyed, SIZE), "the Test view, as enter opens it");
}

#[tokio::test]
async fn the_wheel_moves_as_the_arrow_keys_do() {
    let (mut wheeled, mut keyed) = ran().await.unwrap();
    for _ in 0..2 {
        mouse(&mut wheeled, MouseEventKind::ScrollDown, (5, 5));
    }
    mouse(&mut wheeled, MouseEventKind::ScrollUp, (5, 5));
    press(&mut keyed, &[KeyCode::Down, KeyCode::Down, KeyCode::Up]);
    assert_eq!(screen(&wheeled, SIZE), screen(&keyed, SIZE));
    assert_eq!(mouse(&mut wheeled, MouseEventKind::Moved, (5, 5)), None);
}

#[test]
fn a_second_click_on_an_api_calls_it() {
    let mut tui = tui();
    press(&mut tui, &[KeyCode::Char('6')]);
    let listed = engine().unwrap().list(&ListRequest { kind: ListKind::Apis, ..ListRequest::default() }).unwrap();
    tui.update(&Update::Apis(listed.items));
    assert_eq!(click(&mut tui, "users#create").unwrap(), None);
    let Some(Ask::Call(request)) = click(&mut tui, "users#create").unwrap() else { panic!("the second click calls") };
    assert_eq!(request.api, "users#create");
    assert_eq!(click(&mut tui, "┌ Vars").unwrap(), None, "a border is no row");
}

/// The UI on the Call tab, the apis read: `users#list` first.
fn on_call() -> Outcome<Tui> {
    let mut tui = tui();
    press(&mut tui, &[KeyCode::Char('6')]);
    let listed = engine()?.list(&ListRequest { kind: ListKind::Apis, ..ListRequest::default() })?;
    tui.update(&Update::Apis(listed.items));
    Ok(tui)
}

#[test]
fn the_first_click_on_the_first_api_only_chooses_it() {
    let mut tui = on_call().unwrap();
    assert_eq!(click(&mut tui, "users#list").unwrap(), None, "the cursor starts on it, yet nothing is called");
    let Some(Ask::Call(request)) = click(&mut tui, "users#list").unwrap() else { panic!("the second click calls") };
    assert_eq!(request.api, "users#list");
    let mut keyed = on_call().unwrap();
    press(&mut keyed, &[KeyCode::Down, KeyCode::Up]);
    assert!(matches!(click(&mut keyed, "users#list").unwrap(), Some(Ask::Call(_))), "a key chose it before");
}

#[test]
fn the_first_click_on_the_first_explore_item_only_chooses_it() {
    let mut tui = tui();
    press(&mut tui, &[KeyCode::Char('2')]);
    let report = engine().unwrap().catalog(&SelectRequest::default()).unwrap();
    tui.update(&Update::Explored { items: report.items, notices: report.notices });
    let row = "   listsOrders";
    assert_eq!(click(&mut tui, row).unwrap(), None, "the cursor starts on it, yet nothing is explained");
    let Some(Ask::Explain { id, .. }) = click(&mut tui, row).unwrap() else { panic!("the second click explains") };
    assert_eq!(id, "orders.flow#listsOrders");
}

#[test]
fn the_first_click_on_the_newest_run_only_chooses_it() {
    let mut tui = tui();
    press(&mut tui, &[KeyCode::Char('3')]);
    let run = |id: u64| RunRow {
        id: RunId::new(id),
        start: RunStart { kind: "run".to_owned(), started_ms: 1_762_335_000_000 + id, ..RunStart::default() },
        finished_ms: None,
        status: None,
        totals: Totals::default(),
        call: None,
    };
    tui.update(&Update::History { runs: vec![run(42), run(41)], trends: Vec::new() });
    assert_eq!(click(&mut tui, "#42").unwrap(), None);
    assert_eq!(click(&mut tui, "#42").unwrap(), Some(Ask::Compare { before: 41, after: 42 }));
}
