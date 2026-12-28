use std::path::PathBuf;

use super::{Frame, Place, RECENT, State, fallback, first, load, opened, save};

/// What makes `/name` absolute on this platform: a drive on Windows, nothing elsewhere.
const ROOT: &str = if cfg!(windows) { "C:" } else { "" };

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|name| PathBuf::from(format!("{ROOT}{name}"))).collect()
}

#[test]
fn a_saved_state_reads_back_the_same() {
    let state = State {
        recent: paths(&["/work/shop", "/work/users"]),
        last: Some(Place::Folder(paths(&["/work/shop"]).remove(0))),
        port: Some(51234),
        frame: Some(Frame { x: 10.0, y: 20.5, width: 1280.0, height: 820.0 }),
        held: paths(&["/work/users"]),
    };
    assert_eq!(State::parse(&state.to_json()), state);
}

#[test]
fn a_file_that_does_not_parse_gives_the_defaults() {
    assert_eq!(State::parse("{ not json"), State::default());
    assert_eq!(State::parse(""), State::default());
    assert_eq!(State::parse("[1, 2]"), State::default());
}

#[test]
fn each_malformed_field_falls_back_on_its_own() {
    let frame = r#"{"x": 1, "y": 2, "width": 0, "height": 5}"#;
    let text = format!(r#"{{"recent": ["{ROOT}/ok", 3, "relative/path"], "port": 70000, "frame": {frame}}}"#);
    let state = State::parse(&text);
    assert_eq!(state.recent, paths(&["/ok"]));
    assert_eq!(state.port, None);
    assert_eq!(state.frame, None);
    assert_eq!(State::parse(r#"{"port": 0}"#).port, None);
    assert_eq!(State::parse(r#"{"frame": {"x": 1, "y": 2, "width": 3}}"#).frame, None);
}

#[test]
fn a_read_list_is_deduplicated_and_capped() {
    let many: Vec<String> = (0..15).map(|n| format!("\"{ROOT}/p{n}\"")).collect();
    let text = format!(r#"{{"recent": ["{ROOT}/p0", {}]}}"#, many.join(", "));
    let state = State::parse(&text);
    assert_eq!(state.recent.len(), RECENT);
    assert_eq!(state.recent[..2], paths(&["/p0", "/p1"]));
}

#[test]
fn an_opened_project_goes_first_once() {
    let mut state = State { recent: paths(&["/a", "/b", "/c"]), ..State::default() };
    opened(&mut state.recent, &paths(&["/c"])[0]);
    assert_eq!(state.recent, paths(&["/c", "/a", "/b"]));
    opened(&mut state.recent, &paths(&["/d"])[0]);
    assert_eq!(state.recent, paths(&["/d", "/c", "/a", "/b"]));
}

#[test]
fn the_list_keeps_the_newest_ten() {
    let mut recent = Vec::new();
    for n in 0..12 {
        opened(&mut recent, &PathBuf::from(format!("/p{n}")));
    }
    assert_eq!(recent.len(), RECENT);
    assert_eq!(recent[0], PathBuf::from("/p11"));
    assert_eq!(recent[RECENT - 1], PathBuf::from("/p2"));
}

#[test]
fn missing_folders_are_pruned() {
    let mut state = State { recent: paths(&["/kept", "/gone", "/also-kept"]), ..State::default() };
    let gone = paths(&["/gone"]).remove(0);
    state.pruned(|path| path != gone);
    assert_eq!(state.recent, paths(&["/kept", "/also-kept"]));
}

#[test]
fn a_saved_file_loads_back_without_the_projects_that_are_gone() {
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let state = State {
        recent: vec![project.path().to_path_buf(), PathBuf::from("/no/such/vc-project")],
        last: Some(Place::Folder(PathBuf::from("/no/such/vc-project"))),
        port: Some(4000),
        frame: None,
        held: vec![project.path().to_path_buf(), PathBuf::from("/no/such/vc-project")],
    };
    save(&data.path().join("nested"), &state).unwrap();
    let loaded = load(&data.path().join("nested"));
    assert_eq!(loaded.recent, [project.path().to_path_buf()]);
    assert_eq!(loaded.last, None);
    assert_eq!(loaded.port, Some(4000));
    assert_eq!(loaded.held, [project.path().to_path_buf()], "only the held projects still listed");
}

#[test]
fn no_file_loads_the_defaults() {
    let data = tempfile::tempdir().unwrap();
    assert_eq!(load(data.path()), State::default());
}

#[test]
fn the_last_place_is_the_scratch_pad_or_an_absolute_folder() {
    let state = State { last: Some(Place::Scratchpad), ..State::default() };
    assert!(state.to_json().contains(r#""last": "scratchpad""#));
    assert_eq!(State::parse(&state.to_json()), state);
    let folder = format!(r#"{{"last": "{ROOT}/work/shop"}}"#);
    assert_eq!(State::parse(&folder).last, Some(Place::Folder(paths(&["/work/shop"]).remove(0))));
    for text in [r#"{"last": "relative/shop"}"#, r#"{"last": "Scratchpad"}"#, r#"{"last": 3}"#, "{}"] {
        assert_eq!(State::parse(text).last, None, "{text}");
    }
    assert!(State::default().to_json().contains(r#""last": null"#));
}

#[test]
fn a_gone_last_folder_is_pruned_and_the_scratch_pad_is_kept() {
    let [gone, kept_folder]: [PathBuf; 2] = paths(&["/gone", "/kept"]).try_into().unwrap();
    let mut state = State { last: Some(Place::Folder(gone.clone())), ..State::default() };
    state.pruned(|path| path != gone);
    assert_eq!(state.last, None);
    let mut kept = State { last: Some(Place::Folder(kept_folder.clone())), ..State::default() };
    kept.pruned(|path| path != gone);
    assert_eq!(kept.last, Some(Place::Folder(kept_folder)));
    let mut scratchpad = State { last: Some(Place::Scratchpad), ..State::default() };
    scratchpad.pruned(|_| false);
    assert_eq!(scratchpad.last, Some(Place::Scratchpad));
}

#[test]
fn the_app_opens_the_given_folder_else_the_last_place_else_the_scratch_pad() {
    let shop = PathBuf::from("/work/shop");
    let users = Place::Folder(PathBuf::from("/work/users"));
    assert_eq!(first(Some(shop.clone()), Some(users.clone())), Place::Folder(shop));
    assert_eq!(first(None, Some(users.clone())), users);
    assert_eq!(first(None, Some(Place::Scratchpad)), Place::Scratchpad);
    assert_eq!(first(None, None), Place::Scratchpad);
}

#[test]
fn the_held_list_is_read_like_the_recent_list_and_kept_within_it() {
    let text = format!(r#"{{"recent": ["{ROOT}/a", "{ROOT}/b"], "held": ["{ROOT}/b", "{ROOT}/b", "relative", 4]}}"#);
    let mut state = State::parse(&text);
    assert_eq!(state.held, paths(&["/b"]));
    assert!(state.to_json().contains("\"held\""));
    let gone = paths(&["/b"]).remove(0);
    state.pruned(|path| path != gone);
    assert_eq!((state.recent, state.held), (paths(&["/a"]), Vec::new()));
    assert_eq!(State::parse("{}").held, Vec::<PathBuf>::new());
}

#[test]
fn a_place_that_cannot_be_served_at_start_falls_back_to_the_scratch_pad_once() {
    let folder = Place::Folder(paths(&["/work/shop"]).remove(0));
    assert_eq!(fallback(&folder), Some(Place::Scratchpad));
    assert_eq!(fallback(&Place::Scratchpad), None);
}
