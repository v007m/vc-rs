//! The Run tab's filter line and marks: `/` lists only the tests its terms match as they are
//! typed, `enter` keeps it and `esc` clears it; `space` marks tests, which `r` then reruns.

mod support;

use crossterm::event::KeyCode;
use support::{carry, press, screen, tui};
use vc_tui::Ask;

const SIZE: (u16, u16) = (90, 14);

/// The rows of the Tests pane.
fn tree(shown: &str) -> Vec<String> {
    let rows = shown.lines().skip(3).map(|row| row.split('│').nth(1).unwrap_or_default().trim().to_owned());
    rows.filter(|row| !row.is_empty()).collect()
}

fn typed(tui: &mut vc_tui::Tui, text: &str) {
    for typed in text.chars() {
        press(tui, &[KeyCode::Char(typed)]);
    }
}

#[tokio::test]
async fn slash_filters_the_tree_as_it_is_typed_and_esc_clears_it() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    let every = tree(&screen(&tui, SIZE));
    press(&mut tui, &[KeyCode::Char('/')]);
    typed(&mut tui, "crud @passed");
    let shown = screen(&tui, SIZE);
    assert!(shown.contains("Tests · 2 files · /crud @passed▏"), "{shown}");
    assert_eq!(tree(&shown), ["▾ users.crud  ✓ 1  ✕ 1  – 1", "✓ listsUsers  0ms"]);
    assert!(shown.lines().last().unwrap_or_default().contains("⏎  keep the filter"), "{shown}");
    press(&mut tui, &[KeyCode::Enter]);
    assert!(screen(&tui, SIZE).contains("Tests · 2 files · /crud @passed ─"), "kept, no longer typed");
    press(&mut tui, &[KeyCode::Esc]);
    assert_eq!(tree(&screen(&tui, SIZE)), every, "esc clears it");
}

#[tokio::test]
async fn space_marks_tests_and_r_reruns_the_marked_ones() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    press(&mut tui, &[KeyCode::Char(' '), KeyCode::Down, KeyCode::Down, KeyCode::Char(' ')]);
    assert!(tree(&screen(&tui, SIZE)).contains(&"● ✕ createsUser  0ms".to_owned()), "{}", screen(&tui, SIZE));
    let Some(Ask::Run(request)) = press(&mut tui, &[KeyCode::Char('r')]) else { panic!("r asks for a run") };
    assert_eq!(request.plan.select.ids, ["orders.flow#listsOrders", "users.crud#createsUser"]);
}
