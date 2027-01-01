//! Discovery reads what `vc build` wrote under `.vibranium/build/<ts|py|go>/`, though the project's
//! ignore files leave `.vibranium/` out, and nothing else in `.vibranium/` (D335, D1081).

use std::fs;

use tempfile::TempDir;
use vc_interfaces::{SourceFilter, SourceProvider};
use vc_model::SourcePath;

use super::FsSources;

const BUILT: &str = ".vibranium/build/ts/services/users/crud.test.yaml";

fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let file = dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    dir
}

fn found(dir: &TempDir, filter: &SourceFilter) -> (Vec<String>, Vec<String>) {
    let found = FsSources::new(dir.path()).unwrap().discover(filter).unwrap();
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    let files = found.files.iter().map(|file| file.path.to_string()).collect();
    (files, found.assets.iter().map(SourcePath::to_string).collect())
}

#[test]
fn the_build_output_is_read_though_gitignored_and_the_rest_of_vibranium_is_not() {
    let dir = project(&[
        (".gitignore", ".vibranium/\n"),
        ("services/users/users.api.yaml", "apis: []\n"),
        (BUILT, "tests: []\n"),
        (".vibranium/build/ts/services/users/crud.test.yaml.map.json", "{}"),
        (".vibranium/build/py/services/users/crud.test.yaml", "tests: []\n"),
        (".vibranium/build/go/services/users/signup.test.yaml", "tests: []\n"),
        (".vibranium/build/java/services/users/crud.test.yaml", "tests: []\n"),
        (".vibranium/reports/1/x.test.yaml", "tests: []\n"),
        (".vibranium/cache/compile.bin", "x"),
    ]);
    let (files, assets) = found(&dir, &SourceFilter::new(&["services/**"], &["services/legacy"]).unwrap());
    let built = [
        ".vibranium/build/go/services/users/signup.test.yaml",
        ".vibranium/build/py/services/users/crud.test.yaml",
        BUILT,
        "services/users/users.api.yaml",
    ];
    assert_eq!(files, built);
    assert!(assets.iter().all(|asset| !asset.starts_with(".vibranium")), "{assets:?}");
    let file = SourcePath::new(BUILT).unwrap();
    assert_eq!(file.file_id().as_deref(), Some("users.crud"), "the ID of the path it mirrors");
}

#[test]
fn a_build_folder_not_gitignored_is_read_once() {
    let dir = project(&[(BUILT, "tests: []\n")]);
    assert_eq!(found(&dir, &SourceFilter::default()).0, [BUILT]);
}

#[cfg(unix)]
#[test]
fn a_build_folder_reached_through_a_link_is_not_read() {
    let outside = project(&[("ts/services/users/crud.test.yaml", "tests: []\n")]);
    let dir = project(&[("services/users/users.api.yaml", "apis: []\n")]);
    fs::create_dir_all(dir.path().join(".vibranium")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join(".vibranium/build")).unwrap();
    assert_eq!(found(&dir, &SourceFilter::default()).0, ["services/users/users.api.yaml"]);
}
