//! `Engine::write` checks every file before writing any: each part of the check on a moved
//! file (its text where it was, and its new path) refuses or allows the whole write.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use vc_adapter_system::FsSources;
use vc_testkit::FakeVcs;

use super::{Changes, FileChange};
use crate::Engine;
use crate::sample::builder;

const CONFIG: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";
const OLD: &str = "services/users/old.test.yaml";
const NEW: &str = "services/users/new.test.yaml";
const READ: &str = "tests: []\n";
const MOVED: &str = "tests: []  # moved\n";

/// A project holding `OLD` with the text [`READ`], and an engine that writes into it.
fn project() -> (tempfile::TempDir, Engine) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("vibranium.config.yaml"), CONFIG).unwrap();
    fs::create_dir_all(dir.path().join("services/users")).unwrap();
    fs::write(dir.path().join(OLD), READ).unwrap();
    let folder = Arc::new(FsSources::new(dir.path()).unwrap());
    (dir, builder(FakeVcs::default()).sources(folder.clone()).writer(folder).build().unwrap())
}

/// The move of `OLD`, read as [`READ`], to `NEW` with the text [`MOVED`].
fn moved() -> Changes {
    let change = FileChange {
        path: NEW.to_owned(),
        before: Some(READ.to_owned()),
        after: MOVED.to_owned(),
        moved_from: Some(OLD.to_owned()),
    };
    Changes { files: vec![change], titles: Vec::new() }
}

fn read(dir: &Path, path: &str) -> Option<String> {
    fs::read_to_string(dir.join(path)).ok()
}

#[test]
fn a_move_whose_file_changed_where_it_was_is_refused() {
    let (dir, engine) = project();
    fs::write(dir.path().join(OLD), "tests: []  # saved since\n").unwrap();
    assert!(engine.write(&moved()).is_err());
    assert_eq!(read(dir.path(), OLD).as_deref(), Some("tests: []  # saved since\n"));
    assert_eq!(read(dir.path(), NEW), None, "nothing is written");
}

#[test]
fn a_move_onto_a_path_holding_other_text_is_refused() {
    let (dir, engine) = project();
    fs::write(dir.path().join(NEW), "tests: []  # another file\n").unwrap();
    assert!(engine.write(&moved()).is_err());
    assert_eq!(read(dir.path(), NEW).as_deref(), Some("tests: []  # another file\n"));
    assert_eq!(read(dir.path(), OLD).as_deref(), Some(READ), "nothing is moved");
}

#[test]
fn a_move_onto_a_path_holding_the_same_text_is_allowed() {
    let (dir, engine) = project();
    fs::write(dir.path().join(NEW), READ).unwrap();
    engine.write(&moved()).unwrap();
    assert_eq!(read(dir.path(), NEW).as_deref(), Some(MOVED), "as a rename that changes only the case");
    assert_eq!(read(dir.path(), OLD), None);
}

#[test]
fn a_move_to_a_free_path_is_allowed() {
    let (dir, engine) = project();
    engine.write(&moved()).unwrap();
    assert_eq!(read(dir.path(), NEW).as_deref(), Some(MOVED));
    assert_eq!(read(dir.path(), OLD), None, "moved away");
}
