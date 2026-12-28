use std::path::Path;

use super::{Action, CLOSE, OPEN, Pick, QUIT, SETTINGS, SHOW, VIEW, action, recent_label, script};

/// The chords the page keeps for itself (D493): tab close, new tab, run.
const PAGE_CHORDS: [&str; 3] = ["CmdOrCtrl+W", "CmdOrCtrl+T", "CmdOrCtrl+Enter"];

#[test]
fn no_accelerator_takes_a_chord_the_page_keeps() {
    for item in VIEW.iter().chain([&SETTINGS]) {
        if let Some(accelerator) = item.accelerator {
            assert!(!PAGE_CHORDS.contains(&accelerator), "{} takes {accelerator}", item.label);
        }
    }
    for accelerator in [CLOSE.1, OPEN.1, QUIT.1] {
        assert!(!PAGE_CHORDS.contains(&accelerator), "{accelerator}");
    }
}

#[test]
fn every_page_item_names_a_palette_id() {
    for item in VIEW.iter().chain([&SETTINGS]) {
        let (space, route) = item.command.split_once(':').unwrap();
        assert!(route == "palette" || route == format!("/{space}"), "{}", item.command);
    }
}

#[test]
fn the_spaces_keep_the_pages_number_keys_in_rail_order() {
    let keys: Vec<_> = VIEW[..4].iter().map(|item| item.accelerator.unwrap()).collect();
    assert_eq!(keys, ["CmdOrCtrl+1", "CmdOrCtrl+2", "CmdOrCtrl+3", "CmdOrCtrl+4"]);
}

#[test]
fn the_script_dispatches_one_vc_command_with_the_id_as_a_json_string() {
    assert_eq!(script("runs:/runs"), r#"window.dispatchEvent(new CustomEvent('vc:command', {detail: "runs:/runs"}))"#);
    assert_eq!(script("a'b\"c"), r#"window.dispatchEvent(new CustomEvent('vc:command', {detail: "a'b\"c"}))"#);
}

#[test]
fn each_menu_id_names_its_action() {
    let cases = [
        ("page:runs:/runs", Some(Action::Page("runs:/runs"))),
        ("recent:0", Some(Action::Recent(0))),
        ("recent:9", Some(Action::Recent(9))),
        ("recent:none", None),
        ("recent:-1", None),
        ("file:scratchpad", Some(Action::Scratchpad)),
        ("file:open", Some(Action::Pick(Pick::Open))),
        ("file:new", Some(Action::Pick(Pick::New))),
        ("file:close", Some(Action::Close)),
        ("app:quit", Some(Action::Quit)),
        ("help:updates", Some(Action::Updates)),
        (SHOW, Some(Action::Show)),
        ("help:docs", Some(Action::Browse("https://v007m.github.io/vc-rs/"))),
        ("help:issue", Some(Action::Browse("https://github.com/v007m/vc-rs/issues/new"))),
        ("tray:runs", None),
        ("", None),
    ];
    for (id, expected) in cases {
        assert_eq!(action(id), expected, "{id}");
    }
}

#[test]
fn a_recent_project_shows_its_name_then_where_it_is() {
    let parent = Path::new("/work").display().to_string();
    assert_eq!(recent_label(Path::new("/work/shop")), format!("shop \u{2014} {parent}"));
    assert_eq!(recent_label(Path::new("/")), "/");
}
