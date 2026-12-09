use std::fs;
use std::path::Path;
use std::sync::Arc;

use vc_adapter_system::{Bin, FsSources};
use vc_testkit::FakeVcs;

use super::FileReference;
use crate::sample::builder;
use crate::{Engine, EngineError};

const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nvars: {baseUrl: 'http://x'}\n";
const USERS: &str = "baseUrl: ${var.baseUrl}\napis:\n  - id: list\n    path: /users\n";
const CRUD: &str = "tests:\n  - id: listsUsers\n    name: Lists users\n    call: users#list\n";
const API: &str = "services/users/users.api.yaml";
const TESTS: &str = "services/users/crud.test.yaml";

/// A bin that names each file it is given and leaves it beside itself, renamed.
#[derive(Debug)]
struct Beside;

impl Bin for Beside {
    fn put(&self, file: &Path) -> std::io::Result<String> {
        let to = file.with_extension("binned");
        fs::rename(file, &to)?;
        Ok("binned".into())
    }
}

fn project() -> (tempfile::TempDir, Engine) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("vibranium.config.yaml"), CONFIG).unwrap();
    fs::create_dir_all(dir.path().join("services/users")).unwrap();
    fs::write(dir.path().join(API), USERS).unwrap();
    fs::write(dir.path().join(TESTS), CRUD).unwrap();
    let folder = Arc::new(FsSources::new(dir.path()).unwrap().with_bin(Arc::new(Beside)));
    (dir, builder(FakeVcs::default()).sources(folder.clone()).writer(folder).build().unwrap())
}

#[test]
fn the_references_list_names_each_call_from_another_file_and_the_files_it_could_not_read() {
    let (dir, engine) = project();
    fs::create_dir_all(dir.path().join("services/orders")).unwrap();
    fs::write(dir.path().join("services/orders/broken.test.yaml"), "tests: [\n").unwrap();
    let found = engine.file_references(API).unwrap();
    let reference = FileReference {
        path: TESTS.into(),
        line: 4,
        from: "users.crud#listsUsers".into(),
        target: "users#list".into(),
    };
    assert_eq!(found.references, vec![reference]);
    assert_eq!(found.unread, vec!["services/orders/broken.test.yaml".to_owned()]);
    assert_eq!(engine.file_references(TESTS).unwrap().references, Vec::new());
    let config = engine.file_references("vibranium.config.yaml");
    assert!(matches!(config, Err(EngineError::Edit { .. })), "{config:?}");
    let missing = engine.file_references("services/users/none.test.yaml");
    assert!(matches!(missing, Err(EngineError::NoFilesMatch { .. })), "{missing:?}");
}

#[test]
fn a_schedule_selector_naming_the_file_or_a_full_id_in_it_is_a_reference() {
    let (dir, engine) = project();
    let schedules = "schedules:\n  - id: nightly\n    cron: '0 2 * * *'\n    \
                     selectors: [users.crud, users.crud#listsUsers, users.crudx, services/users/]\n  \
                     - id: smoke\n    cron: '0 3 * * *'\n    selectors: users.crud\n";
    fs::write(dir.path().join("vibranium.config.yaml"), format!("{CONFIG}{schedules}")).unwrap();
    let found = engine.file_references(TESTS).unwrap();
    let selector = |line: u32, from: &str, target: &str| FileReference {
        path: "vibranium.config.yaml".into(),
        line,
        from: from.into(),
        target: target.into(),
    };
    let expected = vec![
        selector(7, "schedule nightly", "users.crud"),
        selector(7, "schedule nightly", "users.crud#listsUsers"),
        selector(10, "schedule smoke", "users.crud"),
    ];
    assert_eq!(found.references, expected);
    assert_eq!(engine.file_references(API).unwrap().references.len(), 1, "only the call names the api file");
}

#[test]
fn a_trashed_file_goes_to_the_bin_only_while_it_is_the_file_opened() {
    let (dir, engine) = project();
    let opened = engine.read_file(TESTS).unwrap();
    let stale = engine.trash_file(TESTS, "0");
    assert!(matches!(stale, Err(EngineError::Stale { .. })), "{stale:?}");
    assert_eq!(engine.trash_file(TESTS, &opened.digest).unwrap(), "binned");
    assert!(!dir.path().join(TESTS).exists());
    assert_eq!(fs::read_to_string(dir.path().join("services/users/crud.test.binned")).unwrap(), CRUD);
    let config = engine.read_file("vibranium.config.yaml").unwrap();
    let refused = engine.trash_file("vibranium.config.yaml", &config.digest);
    assert!(matches!(refused, Err(EngineError::Edit { .. })), "{refused:?}");
    assert!(dir.path().join("vibranium.config.yaml").exists());
}

#[test]
fn the_editor_text_formats_in_the_house_style_without_being_written() {
    let (dir, engine) = project();
    let text = "apis:\n  - path: /people\n    id: list\nbaseUrl: ${var.baseUrl}\n";
    let formatted = engine.format_text(API, text, false).unwrap();
    assert_eq!(formatted, "baseUrl: ${var.baseUrl}\napis:\n  - id: list\n    path: /people\n");
    assert_eq!(fs::read_to_string(dir.path().join(API)).unwrap(), USERS);
    let broken = engine.format_text(API, "apis: [\n", false);
    assert!(matches!(broken, Err(EngineError::Edit { .. })), "{broken:?}");
    let hidden = engine.format_text(".env", "A=1\n", false);
    assert!(matches!(hidden, Err(EngineError::Edit { .. })), "{hidden:?}");
}
