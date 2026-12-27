//! The build settings that keep vc-desktop out of the way of the rest (D1750): read from the
//! repository's files, so a change that undoes one fails here.

use std::fs;
use std::io;
use std::path::PathBuf;

/// The text of `path`, relative to the repository root.
fn read(path: &str) -> io::Result<String> {
    fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..").join(path))
}

/// The lines of `text` from the one that is `head` to the next at the same or a lower indent;
/// none when no line is `head`.
fn block<'a>(text: &'a str, head: &str) -> Vec<&'a str> {
    let indent = head.len() - head.trim_start().len();
    let mut lines = text.lines().skip_while(|line| *line != head);
    let Some(first) = lines.next() else { return Vec::new() };
    let rest = lines.take_while(|line| line.trim().is_empty() || line.len() - line.trim_start().len() > indent);
    std::iter::once(first).chain(rest).collect()
}

#[test]
fn dist_builds_only_the_packages_it_ships() {
    let manifest = read("Cargo.toml").unwrap();
    let dist: Vec<&str> = manifest
        .lines()
        .skip_while(|line| *line != "[workspace.metadata.dist]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .collect();
    assert!(dist.contains(&"precise-builds = true"), "{dist:?}");
}

#[test]
fn the_selftest_job_installs_what_vc_desktop_needs_on_linux() {
    let selftest = block(&read(".github/workflows/ci.yml").unwrap(), "  selftest:").join("\n");
    assert!(selftest.contains("libwebkit2gtk-4.1-dev"), "{selftest}");
    assert!(selftest.contains("libayatana-appindicator3-dev"), "{selftest}");
}

#[test]
fn only_the_macos_bundle_can_hold_the_release_back() {
    let workflow = read(".github/workflows/build-desktop.yml").unwrap();
    for job in ["  windows:", "  linux:"] {
        assert!(block(&workflow, job).contains(&"    continue-on-error: true"), "{job}");
    }
    let macos = block(&workflow, "  macos:");
    assert!(!macos.is_empty() && !macos.contains(&"    continue-on-error: true"));
}
