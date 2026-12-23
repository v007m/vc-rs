//! The Run tab's Exchange view: `enter` on a step of the Test view opens its last exchange, with
//! its request, response, timing and the asking pipes' notes; `esc` goes back.

mod support;

use crossterm::event::KeyCode;
use insta::assert_snapshot;
use support::{carry, engine, feed_of, press, screen, tui};
use vc_engine::{Event, RunFeed, Sequenced};
use vc_tui::{Ask, Update};

const SIZE: (u16, u16) = (90, 30);

#[tokio::test]
async fn enter_on_a_step_opens_its_exchange_and_esc_goes_back_to_the_test() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for mut item in feed_of(&engine().unwrap(), ask).await.unwrap() {
        if let RunFeed::Event(Sequenced { event: Event::Exchanged { exchange, .. }, .. }) = &mut item
            && exchange.request.method == "POST"
        {
            exchange.request.headers.insert("content-type", "application/json".parse().unwrap());
            exchange.request.body = br#"{"name":"Ada"}"#.to_vec().into();
            exchange.response.body = br#"{"id":7,"role":"guest"}"#.to_vec().into();
        }
        tui.update(&Update::Run(item));
    }
    press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    let test = screen(&tui, SIZE);
    assert!(test.contains("⏎  exchange"), "{test}");
    press(&mut tui, &[KeyCode::Enter]);
    assert_snapshot!("run_exchange", screen(&tui, SIZE));
    press(&mut tui, &[KeyCode::Esc]);
    assert_eq!(screen(&tui, SIZE), test, "esc goes back to the test as it was");
}

#[tokio::test]
async fn the_exchange_shows_what_its_asking_pipes_got() {
    let note = serde_json::json!({"pipe": "paraphrase", "api": "rewriters#mini", "model": "mini-1", "variant": 2,
                                  "cached": true, "rewritesHash": "0123456789ab"});
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for mut item in feed_of(&engine().unwrap(), ask).await.unwrap() {
        if let RunFeed::Event(Sequenced { event: Event::Exchanged { asked, .. }, .. }) = &mut item {
            asked.push(serde_json::from_value(note.clone()).unwrap());
        }
        tui.update(&Update::Run(item));
    }
    press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter, KeyCode::Enter]);
    let shown = screen(&tui, (160, 40));
    assert!(shown.contains("Asked"), "{shown}");
    assert!(
        shown.contains("  paraphrase rewriters#mini · variant 2 · mini-1 · cached · rewrites 0123456789ab"),
        "{shown}"
    );
}

#[tokio::test]
async fn enter_on_a_step_that_sent_nothing_stays_on_the_test() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    let test = screen(&tui, SIZE);
    assert!(test.contains("– users.crud#deletesUser"), "{test}");
    press(&mut tui, &[KeyCode::Enter]);
    assert_eq!(screen(&tui, SIZE), test, "the skipped test has no steps to open");
}

#[tokio::test]
async fn c_copies_the_exchange_as_curl_without_its_auth_and_the_title_says_so() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for mut item in feed_of(&engine().unwrap(), ask).await.unwrap() {
        if let RunFeed::Event(Sequenced { event: Event::Exchanged { exchange, .. }, .. }) = &mut item {
            exchange.request.headers.insert("authorization", "Bearer ••••".parse().unwrap());
        }
        tui.update(&Update::Run(item));
    }
    press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter, KeyCode::Enter]);
    let Some(Ask::Copy(curl)) = press(&mut tui, &[KeyCode::Char('c')]) else { panic!("c asks to copy") };
    assert_eq!(curl, "# the authorization header is left out: vc applies the auth\ncurl -X POST 'http://x/users'");
    assert!(screen(&tui, SIZE).contains("┌ call users#create · copied as curl "), "{}", screen(&tui, SIZE));
}
