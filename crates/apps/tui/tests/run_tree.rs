//! The Run tab's live tree: every planned instance is listed from the run's start, `·` while it
//! waits and `▸` once it runs; `s` orders each file's tests by finish or by time; a chosen test
//! stays chosen as others finish above it (D1629).

mod support;

use std::time::Duration;

use crossterm::event::KeyCode;
use insta::assert_snapshot;
use support::{Outcome, engine, feed_of, press, screen, tui};
use vc_engine::{Event, RunFeed, Sequenced};
use vc_tui::{Ask, Tui, Update};

const SIZE: (u16, u16) = (90, 16);

#[tokio::test]
async fn a_running_run_lists_its_waiting_instances_and_marks_the_one_running() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    let feed = feed_of(&engine().unwrap(), ask).await.unwrap();
    let finished = |item: &RunFeed| matches!(item, RunFeed::Event(Sequenced { event: Event::TestFinished { .. }, .. }));
    let first = feed.iter().position(finished).unwrap();
    let second = feed.iter().skip(first + 1).position(finished).unwrap() + first;
    for item in &feed[..second] {
        tui.update(&Update::Run(item.clone()));
    }
    assert_snapshot!("run_live_tree", screen(&tui, SIZE));
}

#[tokio::test]
async fn s_orders_each_files_tests_by_finish_then_slowest_first_then_as_planned() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    let mut millis = [10, 20, 30].into_iter();
    for mut item in feed_of(&engine().unwrap(), ask).await.unwrap() {
        if let RunFeed::Event(Sequenced { event: Event::TestFinished { result }, .. }) = &mut item
            && result.instance.is_some()
        {
            result.duration = Duration::from_millis(millis.next().unwrap_or(5));
        }
        tui.update(&Update::Run(item));
    }
    let tree = |tui: &vc_tui::Tui| {
        let shown = screen(tui, SIZE);
        let rows = shown.lines().skip(2).map(|row| row.split('│').nth(1).unwrap_or_default().trim().to_owned());
        rows.filter(|row| !row.is_empty()).collect::<Vec<_>>()
    };
    let planned = tree(&tui);
    press(&mut tui, &[KeyCode::Char('s')]);
    assert!(screen(&tui, SIZE).contains("Tests · 2 files · finish order"));
    press(&mut tui, &[KeyCode::Char('s')]);
    let slowest = tree(&tui);
    assert!(screen(&tui, SIZE).contains("Tests · 2 files · slowest first"));
    let at = |rows: &[String], test: &str| rows.iter().position(|row| row.contains(test)).unwrap();
    assert!(at(&planned, "listsUsers") < at(&planned, "createsUser"), "{planned:?}");
    assert!(at(&slowest, "createsUser") < at(&slowest, "listsUsers"), "{slowest:?}");
    press(&mut tui, &[KeyCode::Char('s')]);
    assert_eq!(tree(&tui), planned, "a third s goes back to plan order");
}

/// Starts a run of every test and hands `tui` its feed with `listsUsers`'s end held back until
/// after `createsUser`'s, which is listed below it: the held end, and the feed after it.
async fn lists_users_late(tui: &mut Tui) -> Outcome<(RunFeed, Vec<RunFeed>)> {
    let ask = press(tui, &[KeyCode::Char('a')]);
    let mut feed = feed_of(&engine()?, ask).await?;
    let ended = |item: &RunFeed| matches!(item, RunFeed::Event(Sequenced { event: Event::TestFinished { result }, .. }) if result.instance.is_some());
    let ends: Vec<usize> = feed.iter().enumerate().filter(|(_, item)| ended(item)).map(|(at, _)| at).collect();
    let (Some(&lists), Some(&creates)) = (ends.get(1), ends.get(2)) else { return Err("three instances end".into()) };
    let held = feed.remove(lists);
    let rest = feed.split_off(creates);
    for item in feed {
        tui.update(&Update::Run(item));
    }
    Ok((held, rest))
}

/// The pane title of the view open on the right of the tree.
fn opened(tui: &Tui) -> String {
    screen(tui, SIZE).lines().nth(2).unwrap_or_default().to_owned()
}

#[tokio::test]
async fn the_test_view_stays_on_its_test_as_a_test_above_it_finishes() {
    let mut tui = tui();
    let (held, rest) = lists_users_late(&mut tui).await.unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Enter]);
    assert!(screen(&tui, SIZE).contains("users.crud#createsUser"), "{}", screen(&tui, SIZE));
    let open = opened(&tui);
    tui.update(&Update::Run(held));
    assert!(screen(&tui, SIZE).contains("users.crud#createsUser"), "{}", screen(&tui, SIZE));
    assert_eq!(opened(&tui), open);
    for item in rest {
        tui.update(&Update::Run(item));
    }
    assert!(screen(&tui, SIZE).contains("users.crud#createsUser"), "the run's end keeps it too");
}

#[tokio::test]
async fn c_in_the_exchange_view_copies_its_tests_request_after_a_test_above_it_finishes() {
    let mut tui = tui();
    let (held, _) = lists_users_late(&mut tui).await.unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Enter, KeyCode::Enter]);
    let exchange = screen(&tui, SIZE);
    assert!(exchange.contains("POST"), "createsUser's exchange:\n{exchange}");
    tui.update(&Update::Run(held));
    let Some(Ask::Copy(curl)) = press(&mut tui, &[KeyCode::Char('c')]) else { panic!("c copies the exchange shown") };
    assert!(curl.contains("-X POST"), "createsUser's request, not listsUsers': {curl}");
}
