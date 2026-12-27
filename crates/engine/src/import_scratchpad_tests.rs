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
    builder(FakeVcs::default()).environment(Arc::new(pad(home, &[("github", GITHUB)]))).build().unwrap()
}

/// The environment whose user data folder is in `home`, with a Scratch Pad holding each
/// `(fileId, text)` collection of `files`.
fn pad(home: &Path, files: &[(&str, &str)]) -> MemoryEnvironment {
    let environment = MemoryEnvironment::new(&[("HOME", &home.display().to_string())]);
    let data = UserData::default_path(&environment).unwrap();
    let pad = UserData::scratchpad(&data).unwrap();
    let config = fs::read_to_string(pad.join("vibranium.config.yaml")).unwrap();
    fs::write(pad.join("vibranium.config.yaml"), config + "vars: {githubUrl: 'https://api.github.com'}\n").unwrap();
    for (id, text) in files {
        fs::create_dir_all(pad.join(format!("services/{id}"))).unwrap();
        fs::write(pad.join(format!("services/{id}/{id}.api.yaml")), text).unwrap();
    }
    environment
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
    for source in ["scratchpad:", "scratchpad:github"] {
        let changes = project(home.path()).import(&import(source, &["github#listRepos"])).await.unwrap();
        let api = after(&changes, "services/github/github.api.yaml");
        assert!(api.contains("listRepos") && !api.contains("createRepo"), "{source}: {api}");
        assert!(changes.titles.iter().any(|title| title.ends_with("(new)  1 new")), "{source}: {:?}", changes.titles);
    }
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

/// A project whose `github` api file already has `listRepos`, the Scratch Pad's method and path.
fn project_with_github(home: &Path) -> Engine {
    let files: [(&str, &[u8]); 2] = [
        (
            "vibranium.config.yaml",
            b"syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {githubUrl: 'https://api.github.com'}\n",
        ),
        ("services/github/github.api.yaml", b"baseUrl: ${var.githubUrl}\napis:\n  - id: listRepos\n    path: /user/repos\n"),
    ];
    let sources: Arc<dyn vc_interfaces::SourceProvider> = Arc::new(vc_testkit::MemorySources::new(&files));
    let environment = Arc::new(pad(home, &[("github", GITHUB)]));
    builder(FakeVcs::default()).sources(sources).environment(environment).build().unwrap()
}

#[tokio::test]
async fn a_copy_beside_an_api_of_its_shape_is_written_under_a_fresh_id_with_a_note() {
    let home = tempfile::tempdir().unwrap();
    let changes = project_with_github(home.path()).import(&import("scratchpad:github", &["listRepos"])).await.unwrap();
    let api = after(&changes, "services/github/github.api.yaml");
    let copy = api.split("id: listRepos2").nth(1).unwrap_or_default();
    assert!(copy.contains("accept: application/json") && copy.contains("status: 200"), "{api}");
    assert!(
        changes.titles.iter().any(|title| title == "  api.github.com → github (existing)  1 new"),
        "{:?}",
        changes.titles
    );
    let note = "github#listRepos2: a new api, since a copy keeps its own keys; `github#listRepos` has the same method and path";
    assert!(changes.titles.iter().any(|title| title == note), "{:?}", changes.titles);
}

const ACCOUNTS: &str = "type: graphql
baseUrl: https://accounts.test
graphql: {path: /api/graphql}
auth: {use: github, vars: {scope: repo}}
apis:
  - id: getMe
    graphql: {document: 'query GetMe { me { id } }'}
";

#[tokio::test]
async fn a_graphql_collection_keeps_its_type_and_path_and_an_unknown_auth_object_is_noted() {
    let home = tempfile::tempdir().unwrap();
    let environment = Arc::new(pad(home.path(), &[("accounts", ACCOUNTS)]));
    let engine = builder(FakeVcs::default()).environment(environment).build().unwrap();
    let changes = engine.import(&import("scratchpad:accounts", &[])).await.unwrap();
    let api = after(&changes, "services/accounts/accounts.api.yaml");
    assert!(api.contains("path: /api/graphql") && api.contains("type: graphql"), "{api}");
    assert!(!api.contains("use: github"), "an auth the project lacks is dropped: {api}");
    let note = "accounts#getMe: auth `github` is not in this project's config: add it, or the file's auth applies";
    assert!(changes.titles.iter().any(|title| title == note), "{:?}", changes.titles);
}

#[tokio::test]
async fn a_collection_with_a_key_no_api_can_carry_is_refused_naming_it() {
    let home = tempfile::tempdir().unwrap();
    let profiled =
        "baseUrl: https://x.test\nprofiles: [{id: us, vars: {region: us}}]\napis:\n  - id: ping\n    path: /ping\n";
    let environment = Arc::new(pad(home.path(), &[("ops", profiled)]));
    let engine = builder(FakeVcs::default()).environment(environment).build().unwrap();
    let refused = engine.import(&import("scratchpad:ops", &[])).await;
    let help = "change the Scratch Pad collection as the reason says, then save again";
    assert!(
        matches!(&refused, Err(EngineError::Edit { reason, help: Some(given) })
            if reason.contains("it sets `profiles`, which no api can carry") && given == help),
        "{refused:?}"
    );
}

const SHOP: &str = "baseUrl: ${var.apiUrl}
apis:
  - id: listOrders
    path: /orders
    headers: {x-region: '${var.region}'}
";

#[tokio::test]
async fn a_var_set_in_an_environment_and_every_var_read_come_out_in_the_projects_config() {
    let home = tempfile::tempdir().unwrap();
    let environment = pad(home.path(), &[("shop", SHOP)]);
    let config =
        UserData::scratchpad(&UserData::default_path(&environment).unwrap()).unwrap().join("vibranium.config.yaml");
    let seeded = fs::read_to_string(&config).unwrap();
    let profiled = seeded
        .replace("    default: true\n", "    default: true\n    vars: {apiUrl: 'https://shop.test', region: eu}\n");
    fs::write(&config, profiled).unwrap();
    let engine = builder(FakeVcs::default()).environment(Arc::new(environment)).build().unwrap();
    let changes = engine.import(&import("scratchpad:shop", &[])).await.unwrap();
    let written = after(&changes, "vibranium.config.yaml");
    assert!(written.contains("shopUrl: https://shop.test") && written.contains("region: eu"), "{written}");
    let api = after(&changes, "services/shop/shop.api.yaml");
    assert!(api.contains("baseUrl: ${var.shopUrl}") && api.contains("x-region: ${var.region}"), "{api}");
}

#[tokio::test]
async fn a_schema_is_left_out_with_a_note_and_the_rest_is_copied() {
    let home = tempfile::tempdir().unwrap();
    let schema =
        ACCOUNTS.replace("graphql: {path: /api/graphql}", "graphql: {path: /api/graphql, schema: {$file: s.graphql}}");
    let environment = Arc::new(pad(home.path(), &[("accounts", &schema)]));
    let engine = builder(FakeVcs::default()).environment(environment).build().unwrap();
    let changes = engine.import(&import("scratchpad:accounts", &[])).await.unwrap();
    let api = after(&changes, "services/accounts/accounts.api.yaml");
    assert!(api.contains("path: /api/graphql") && !api.contains("s.graphql"), "{api}");
    let note = "accounts: `graphql.schema` only checks the GraphQL documents against a schema, so it is not copied: \
        add it to the api file by hand to keep those checks";
    assert!(changes.titles.iter().any(|title| title == note), "{:?}", changes.titles);
}

#[tokio::test]
async fn an_auth_the_projects_config_defines_is_kept_though_the_project_does_not_compile() {
    let home = tempfile::tempdir().unwrap();
    let files: [(&str, &[u8]); 3] = [
        (
            "vibranium.config.yaml",
            b"syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {githubUrl: 'https://api.github.com'}\n\
              auth:\n  - id: github\n    type: bearer\n    token: abc\n",
        ),
        ("services/other/other.api.yaml", b"baseUrl: https://other.test\napis:\n  - id: ping\n    path: /ping\n"),
        ("services/other/ping.test.yaml", b"tests:\n  - id: pingsNothing\n    call: other#missing\n"),
    ];
    let sources: Arc<dyn vc_interfaces::SourceProvider> = Arc::new(vc_testkit::MemorySources::new(&files));
    let environment = Arc::new(pad(home.path(), &[("github", GITHUB)]));
    let engine = builder(FakeVcs::default()).sources(sources).environment(environment).build().unwrap();
    assert_eq!(engine.project_info().unwrap().auths, Vec::<String>::new(), "the project does not compile");
    let changes = engine.import(&import("scratchpad:github", &[])).await.unwrap();
    let api = after(&changes, "services/github/github.api.yaml");
    assert!(api.contains("auth: github") && api.contains("auth: none"), "{api}");
    assert!(!changes.titles.iter().any(|title| title.contains("auth `github`")), "{:?}", changes.titles);
}
