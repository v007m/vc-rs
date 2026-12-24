//! The Call tab (D1573, D1624): `6` reads the apis, `enter` calls the chosen one through the
//! engine and the tab shows its checks and exchange; a refused call shows its help.

mod support;

use crossterm::event::KeyCode;
use insta::assert_snapshot;
use support::{Outcome, engine, press, screen, tui};
use vc_tui::{Ask, Tui, Update};

const SIZE: (u16, u16) = (100, 24);

/// The UI on the Call tab, the project's apis read.
fn on_call() -> Outcome<Tui> {
    let mut tui = tui();
    let Some(Ask::Apis) = press(&mut tui, &[KeyCode::Char('6')]) else { return Err("6 reads the apis".into()) };
    let listed = engine()?.list(&vc_engine::ListRequest { kind: vc_engine::ListKind::Apis, ..Default::default() })?;
    tui.update(&Update::Apis(listed.items));
    Ok(tui)
}

#[tokio::test]
async fn enter_calls_the_chosen_api_and_shows_its_checks_and_exchange() {
    let mut tui = on_call().unwrap();
    assert_eq!(tui.tab(), "Call");
    typed(&mut tui, &[KeyCode::Char('/')], "list");
    typed(&mut tui, &[KeyCode::Enter, KeyCode::Char('v')], "id=7  page=2");
    press(&mut tui, &[KeyCode::Enter]);
    let Some(Ask::Call(request)) = press(&mut tui, &[KeyCode::Enter]) else { panic!("enter calls") };
    assert_eq!((request.api.as_str(), request.vars.clone()), ("users#list", vec!["id=7".into(), "page=2".into()]));
    assert_eq!(request.profiles, ["staging"]);
    assert_eq!(press(&mut tui, &[KeyCode::Enter]), None, "one call at a time");
    assert!(screen(&tui, SIZE).lines().nth(1).unwrap_or_default().starts_with("calling users#list…"));
    let report = engine().unwrap().call(&request).await.unwrap();
    tui.update(&Update::Called(Box::new(report)));
    assert_snapshot!("call_done", screen(&tui, SIZE));
    assert!(matches!(press(&mut tui, &[KeyCode::Char('c')]), Some(Ask::Copy(curl)) if curl.starts_with("curl")));
}

/// Presses `codes`, then types `text`.
fn typed(tui: &mut Tui, codes: &[KeyCode], text: &str) {
    press(tui, codes);
    for letter in text.chars() {
        press(tui, &[KeyCode::Char(letter)]);
    }
}

#[test]
fn esc_drops_vars_being_typed_and_clears_the_filter() {
    let mut tui = on_call().unwrap();
    let apis = |tui: &Tui| screen(tui, SIZE).lines().filter(|line| line.contains('#')).count();
    let every = apis(&tui);
    typed(&mut tui, &[KeyCode::Char('v')], "id=1");
    typed(&mut tui, &[KeyCode::Enter, KeyCode::Char('v')], "9");
    press(&mut tui, &[KeyCode::Esc]);
    assert!(screen(&tui, SIZE).contains("│id=1 "), "the change is dropped:\n{}", screen(&tui, SIZE));
    typed(&mut tui, &[KeyCode::Char('/')], "create");
    assert!(apis(&tui) < every, "the filter filters as it is typed");
    press(&mut tui, &[KeyCode::Esc]);
    assert_eq!(apis(&tui), every);
}

#[tokio::test]
async fn a_refused_call_shows_why_and_its_help() {
    let mut tui = on_call().unwrap();
    let request = vc_engine::CallRequest {
        api: "users#list".to_owned(),
        vars: vec!["page".to_owned()],
        ..vc_engine::CallRequest::default()
    };
    let Err(error) = engine().unwrap().call(&request).await else { panic!("a var that is not name=value") };
    tui.update(&Update::CallFailed { reason: error.to_string(), help: error.help() });
    let shown = screen(&tui, SIZE);
    assert!(shown.lines().nth(1).unwrap_or_default().starts_with("error "), "{shown}");
    assert!(shown.contains("┌ Refused") && shown.contains("help: "), "{shown}");
    assert_eq!(press(&mut tui, &[KeyCode::Char('c')]), None, "nothing to copy");
}
