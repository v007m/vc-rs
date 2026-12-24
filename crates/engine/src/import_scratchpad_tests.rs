//! Save to project (D1690): `scratchpad:` sources copy the Scratch Pad's requests into the
//! project, by file ID only, through the recorded import.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use vc_adapter_system::UserData;
use vc_testkit::{FakeVcs, MemoryEnvironment};

use super::file_id;
use crate::sample::builder;
use crate::{Changes, Engine, EngineError, ImportRequest};

const GITHUB: &str = "baseUrl: ${var.githubUrl}
auth: github
apis:
  - id: listRepos
    name: List repos
    path: /user/repos
    query: {per_page: 10}
    headers: {accept: application/json}
    expect: {status: 200}
  - id: createRepo
    method: POST
    path: /user/repos
    auth: none
    headers: {authorization: Bearer abc}
    body: {name: demo}
";

/// A project whose user data folder is in `home`, with a Scratch Pad holding [`GITHUB`].
fn project(home: &Path) -> Engine {
    let environment = MemoryEnvironment::new(&[("HOME", &home.display().to_string())]);
    let data = UserData::default_path(&environment).unwrap();
    let pad = UserData::scratchpad(&data).unwrap();
    let config = fs::read_to_string(pad.join("vibranium.config.yaml")).unwrap();
    fs::write(pad.join("vibranium.config.yaml"), config + "vars: {githubUrl: 'https://api.github.com'}\n").unwrap();
    fs::create_dir_all(pad.join("services/github")).unwrap();
    fs::write(pad.join("services/github/github.api.yaml"), GITHUB).unwrap();
    builder(FakeVcs::default()).environment(Arc::new(environment)).build().unwrap()
}

fn import(source: &str, only: &[&str]) -> ImportRequest {
    let only = only.iter().map(|id| (*id).to_owned()).collect();
    ImportRequest { kind: "vibranium".to_owned(), source: source.to_owned(), only, ..ImportRequest::default() }
}

fn after<'c>(changes: &'c Changes, path: &str) -> &'c str {
    changes.files.iter().find(|file| file.path == path).map_or("", |file| file.after.as_str())
}

#[tokio::test]
async fn a_collection_is_copied_with_its_headers_checks_and_a_lifted_base_url() {
    let home = tempfile::tempdir().unwrap();
    let changes = project(home.path()).import(&import("scratchpad:github", &[])).await.unwrap();
    let api = after(&changes, "services/github/github.api.yaml");
    assert!(api.contains("baseUrl: ${var.githubUrl}"), "{api}");
    assert!(api.contains("accept: application/json") && api.contains("status: 200"), "{api}");
    assert!(api.contains("per_page: \"10\"") || api.contains("per_page: '10'"), "{api}");
    assert!(api.contains("authorization: ${secret.GITHUB_AUTHORIZATION}"), "the credential is lifted: {api}");
    assert!(!api.contains("Bearer abc"), "{api}");
    assert!(api.contains("auth: none"), "a built-in auth stays: {api}");
    assert!(!api.contains("auth: github"), "an auth the project lacks is dropped: {api}");
    assert!(after(&changes, "vibranium.config.yaml").contains("githubUrl: https://api.github.com"));
    assert!(changes.titles.iter().any(|title| title.contains("auth `github`")), "{:?}", changes.titles);
}

#[tokio::test]
async fn only_the_named_requests_are_copied() {
    let home = tempfile::tempdir().unwrap();
    let changes = project(home.path()).import(&import("scratchpad:", &["github#listRepos"])).await.unwrap();
    let api = after(&changes, "services/github/github.api.yaml");
    assert!(api.contains("listRepos") && !api.contains("createRepo"), "{api}");
}

#[tokio::test]
async fn a_source_is_a_file_id_and_never_a_path() {
    let home = tempfile::tempdir().unwrap();
    let engine = project(home.path());
    for source in ["scratchpad:../etc", "scratchpad:/etc/passwd", "scratchpad:github/x", "scratchpad:a..b"] {
        let refused = engine.import(&import(source, &[])).await;
        assert!(
            matches!(&refused, Err(EngineError::Edit { reason, .. }) if reason.contains("not a file ID")),
            "{source}: {refused:?}"
        );
    }
    let unknown = engine.import(&import("scratchpad:gitlab", &[])).await;
    assert!(
        matches!(&unknown, Err(EngineError::Edit { help: Some(help), .. }) if help.contains("github")),
        "{unknown:?}"
    );
    assert!(file_id("payments.refunds-v2") && !file_id("Payments") && !file_id(""));
}

#[tokio::test]
async fn the_scratchpad_cannot_import_from_itself() {
    let home = tempfile::tempdir().unwrap();
    let engine = crate::EngineBuilder::scratchpad_at(home.path()).unwrap().build().unwrap();
    let refused = engine.import(&import("scratchpad:github", &[])).await;
    assert!(
        matches!(&refused, Err(EngineError::Edit { reason, .. }) if reason.contains("this is the Scratch Pad")),
        "{refused:?}"
    );
}
