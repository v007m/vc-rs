//! The Run tab's live tree: every planned instance is listed from the run's start, `·` while it
//! waits and `▸` once it runs; `s` orders each file's tests by finish or by time.

mod support;

use std::time::Duration;

use crossterm::event::KeyCode;
use insta::assert_snapshot;
use support::{engine, feed_of, press, screen, tui};
use vc_engine::{Event, RunFeed, Sequenced};
use vc_tui::Update;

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
