//! The Run tab's Test view: a failed check's source excerpt, read once a run, and its diff,
//! which `d` folds.

mod support;

use crossterm::event::KeyCode;
use insta::assert_snapshot;
use support::{carry_on, engine, feed_of, press, screen, tui};
use vc_engine::{Event, RunFeed, Sequenced};
use vc_tui::{Ask, Update};

const SIZE: (u16, u16) = (90, 24);

#[tokio::test]
async fn a_failed_checks_file_is_read_once_a_run_and_its_line_shown_with_the_span_marked() {
    let engine = engine().unwrap();
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry_on(&engine, &mut tui, ask).await.unwrap();
    let Some(Ask::Source(paths)) = press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]) else {
        panic!("the view asks for the failed check's file");
    };
    assert_eq!(paths, ["services/users/users.api.yaml"]);
    let read = paths
        .into_iter()
        .map(|path| (path.clone(), engine.read_file(&path).map(|file| file.text).map_err(|error| error.to_string())));
    tui.update(&Update::Sources(read.collect()));
    assert_snapshot!("run_excerpt", screen(&tui, SIZE));
    assert_eq!(press(&mut tui, &[KeyCode::Esc, KeyCode::Enter]), None, "the file is not read again this run");
}

#[tokio::test]
async fn a_failed_checks_diff_shows_under_it_and_d_folds_it() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for mut item in feed_of(&engine().unwrap(), ask).await.unwrap() {
        if let RunFeed::Event(Sequenced { event: Event::CheckEvaluated { check, .. }, .. }) = &mut item
            && !check.passed
        {
            check.diff = Some(
                "--- expected\n+++ actual\n@@ -1 +1 @@\n-{\"role\":\"member\"}\n+{\"role\":\"guest\"}\n".to_owned(),
            );
        }
        tui.update(&Update::Run(item));
    }
    press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    let shown = screen(&tui, SIZE);
    assert!(shown.contains("      -{\"role\":\"member\"}"), "{shown}");
    assert!(shown.contains("+{\"role\":\"guest\"}"), "{shown}");
    press(&mut tui, &[KeyCode::Char('d')]);
    let folded = screen(&tui, SIZE);
    assert!(!folded.contains("+{\"role\"") && folded.contains("✕ status :8"), "d folds the diff only:\n{folded}");
}
