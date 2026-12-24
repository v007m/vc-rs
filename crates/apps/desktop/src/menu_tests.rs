use super::{CLOSE, SETTINGS, VIEW, script};

/// The chords the page keeps for itself (D493): tab close, new tab, run.
const PAGE_CHORDS: [&str; 3] = ["CmdOrCtrl+W", "CmdOrCtrl+T", "CmdOrCtrl+Enter"];

#[test]
fn no_accelerator_takes_a_chord_the_page_keeps() {
    for item in VIEW.iter().chain([&SETTINGS]) {
        if let Some(accelerator) = item.accelerator {
            assert!(!PAGE_CHORDS.contains(&accelerator), "{} takes {accelerator}", item.label);
        }
    }
    assert!(!PAGE_CHORDS.contains(&CLOSE.1));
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
