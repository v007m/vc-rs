use std::fs;
use std::path::PathBuf;

use vc_testkit::MemoryEnvironment;

use super::{Os, UserData, data_folder};

fn folder(os: Os, vars: &[(&str, &str)]) -> Option<PathBuf> {
    data_folder(os, &MemoryEnvironment::new(vars))
}

#[test]
fn the_data_folder_is_the_desktop_apps_on_each_os() {
    let mac = folder(Os::Mac, &[("HOME", "/h")]);
    assert_eq!(mac, Some(PathBuf::from("/h/Library/Application Support/io.github.v007m.vibranium")));
    assert_eq!(folder(Os::Windows, &[("APPDATA", "/a"), ("HOME", "/h")]), Some(PathBuf::from("/a/io.github.v007m.vibranium")));
    let xdg = folder(Os::Other, &[("XDG_DATA_HOME", "/x"), ("HOME", "/h")]);
    assert_eq!(xdg, Some(PathBuf::from("/x/io.github.v007m.vibranium")));
    let home = folder(Os::Other, &[("XDG_DATA_HOME", ""), ("HOME", "/h")]);
    assert_eq!(home, Some(PathBuf::from("/h/.local/share/io.github.v007m.vibranium")));
    assert_eq!(folder(Os::Mac, &[]), None);
    assert_eq!(folder(Os::Windows, &[("HOME", "/h")]), None);
    assert!(UserData::default_path(&MemoryEnvironment::new(&[("HOME", "/h"), ("APPDATA", "/a")])).is_some());
}

#[test]
fn the_scratchpad_is_made_and_seeded_once() {
    let data = tempfile::tempdir().unwrap();
    let base = data.path().join("io.github.v007m.vibranium");
    let pad = UserData::scratchpad(&base).unwrap();
    assert_eq!(pad, base.join("scratchpad"));
    let config = pad.join("vibranium.config.yaml");
    let seeded = fs::read_to_string(&config).unwrap();
    assert!(seeded.starts_with("# Your Scratch Pad"), "{seeded}");
    assert!(seeded.contains("project: Scratch Pad\n") && seeded.contains("  - id: local\n    default: true\n"));
    fs::write(&config, "syntaxVersion: 2\nprofiles: [{id: mine}]\n").unwrap();
    assert_eq!(UserData::scratchpad(&base).unwrap(), pad);
    assert_eq!(fs::read_to_string(&config).unwrap(), "syntaxVersion: 2\nprofiles: [{id: mine}]\n");
}

#[cfg(unix)]
#[test]
fn the_folders_are_private() {
    use std::os::unix::fs::PermissionsExt as _;
    let data = tempfile::tempdir().unwrap();
    let base = data.path().join("data");
    let pad = UserData::scratchpad(&base).unwrap();
    for folder in [&base, &pad] {
        assert_eq!(fs::metadata(folder).unwrap().permissions().mode() & 0o777, 0o700, "{}", folder.display());
    }
}

#[test]
fn a_file_in_the_way_is_an_error() {
    let data = tempfile::tempdir().unwrap();
    let base = data.path().join("data");
    fs::write(&base, "not a folder").unwrap();
    assert!(UserData::scratchpad(&base).is_err());
}
