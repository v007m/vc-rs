use std::path::{Path, PathBuf};

use super::{Frame, RECENT, State, load, opened, save};

/// What makes `/name` absolute on this platform: a drive on Windows, nothing elsewhere.
const ROOT: &str = if cfg!(windows) { "C:" } else { "" };

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|name| PathBuf::from(format!("{ROOT}{name}"))).collect()
}

#[test]
fn a_saved_state_reads_back_the_same() {
    let state = State {
        recent: paths(&["/work/shop", "/work/users"]),
        port: Some(51234),
        frame: Some(Frame { x: 10.0, y: 20.5, width: 1280.0, height: 820.0 }),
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
    opened(&mut state.recent, Path::new("/c"));
    assert_eq!(state.recent, paths(&["/c", "/a", "/b"]));
    opened(&mut state.recent, Path::new("/d"));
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
    state.pruned(|path| path != Path::new("/gone"));
    assert_eq!(state.recent, paths(&["/kept", "/also-kept"]));
}

#[test]
fn a_saved_file_loads_back_without_the_projects_that_are_gone() {
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let state = State {
        recent: vec![project.path().to_path_buf(), PathBuf::from("/no/such/vc-project")],
        port: Some(4000),
        frame: None,
    };
    save(&data.path().join("nested"), &state).unwrap();
    let loaded = load(&data.path().join("nested"));
    assert_eq!(loaded.recent, [project.path().to_path_buf()]);
    assert_eq!(loaded.port, Some(4000));
}

#[test]
fn no_file_loads_the_defaults() {
    let data = tempfile::tempdir().unwrap();
    assert_eq!(load(data.path()), State::default());
}
