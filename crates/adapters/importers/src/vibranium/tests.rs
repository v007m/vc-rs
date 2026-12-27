use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use vc_interfaces::{FetchError, ImportOptions, ImportSource, Importer, SecretFinding, SpecFetcher};
use vc_model::Method;
use vc_testkit::importer_suite;

use super::VibraniumImporter;

/// Files by path, decoded as JSON (the engine's fetcher decodes YAML with `vc-parser`).
struct Files(BTreeMap<String, Value>);

#[async_trait]
impl SpecFetcher for Files {
    async fn fetch(&self, location: &str) -> Result<Vec<u8>, FetchError> {
        let missing = || FetchError::Failed { location: location.to_owned(), reason: "missing".to_owned() };
        self.0.get(location).map(|doc| doc.to_string().into_bytes()).ok_or_else(missing)
    }

    fn decode(&self, location: &str, bytes: &[u8]) -> Result<Value, FetchError> {
        let undecodable = |error: serde_json::Error| FetchError::Undecodable {
            location: location.to_owned(),
            reason: error.to_string(),
        };
        serde_json::from_slice(bytes).map_err(undecodable)
    }
}

const LOCATION: &str = "services/github/github.api.yaml";

fn file() -> Value {
    json!({
        "name": "GitHub",
        "baseUrl": "${var.githubUrl}",
        "auth": "github",
        "headers": {"accept": "application/json"},
        "apis": [
            {"id": "listRepos", "name": "List repos", "path": "/user/repos", "query": {"per_page": 10},
             "headers": {"x-trace": "on"}, "expect": {"status": 200}},
            {"id": "createRepo", "method": "post", "path": "/user/repos", "auth": "none",
             "headers": {"authorization": "Bearer abc", "x-api-key": "${secret.GITHUB_KEY}"},
             "vars": {"name": "demo"}, "body": {"name": "${var.name}"}, "save": {"repoId": "${response.body.id}"}}
        ]
    })
}

fn importer() -> VibraniumImporter {
    importer_with(json!({"vars": {"githubUrl": "https://api.github.com/v3/"}}))
}

/// An importer whose config beside the file is `config`.
fn importer_with(config: Value) -> VibraniumImporter {
    let files = BTreeMap::from([("vibranium.config.yaml".to_owned(), config)]);
    VibraniumImporter::new(Arc::new(Files(files)))
}

fn source(doc: &Value) -> ImportSource {
    ImportSource { location: LOCATION.to_owned(), bytes: doc.to_string().into_bytes() }
}

fn opts(only: &[&str]) -> ImportOptions {
    let only = only.iter().map(|id| (*id).to_owned()).collect();
    ImportOptions { file_id: "github".to_owned(), only, ..ImportOptions::default() }
}

#[tokio::test]
async fn passes_the_importer_suite() {
    importer_suite(&importer(), &source(&file())).await;
}

#[tokio::test]
async fn keeps_every_key_of_an_api_and_what_it_inherits_from_its_file() {
    let draft = importer().read(&source(&file()), &opts(&[])).await.unwrap_or_default();
    let group = &draft.groups[0];
    assert_eq!(group.name.as_deref(), Some("GitHub"));
    assert_eq!(group.base_url.as_deref(), Some("${var.githubUrl}"));
    assert_eq!(group.config_vars.get("githubUrl"), Some(&json!("https://api.github.com")));
    let list = &group.apis[0];
    assert_eq!((list.id.as_str(), list.method, list.path.as_str()), ("listRepos", Method::Get, "/v3/user/repos"));
    assert!(list.query.is_empty(), "a number is no text, so the query is copied as written");
    assert_eq!(list.extra.get("query"), Some(&json!({"per_page": 10})));
    assert_eq!(list.extra.get("auth"), Some(&json!("github")));
    assert_eq!(list.extra.get("headers"), Some(&json!({"accept": "application/json", "x-trace": "on"})));
    assert_eq!(list.extra.get("expect"), Some(&json!({"status": 200})));
    let create = &group.apis[1];
    assert_eq!((create.method, create.extra.get("auth")), (Method::Post, Some(&json!("none"))));
    assert_eq!(create.vars.get("name"), Some(&json!("demo")));
    assert_eq!(create.body, Some(json!({"name": "${var.name}"})));
    assert_eq!(create.save.get("repoId").map(String::as_str), Some("${response.body.id}"));
}

#[tokio::test]
async fn lifts_a_written_credential_and_declares_the_secrets_the_apis_use() {
    let draft = importer().read(&source(&file()), &opts(&["github#createRepo"])).await.unwrap_or_default();
    let apis = &draft.groups[0].apis;
    assert_eq!(apis.iter().map(|api| api.id.as_str()).collect::<Vec<_>>(), ["createRepo"]);
    let headers = apis[0].extra.get("headers").cloned().unwrap_or_default();
    assert_eq!(headers["authorization"], json!("${secret.GITHUB_AUTHORIZATION}"));
    assert_eq!(headers["x-api-key"], json!("${secret.GITHUB_KEY}"));
    let names: Vec<&str> = draft.secrets.iter().map(|secret: &SecretFinding| secret.name.as_str()).collect();
    assert_eq!(names, ["GITHUB_AUTHORIZATION", "GITHUB_KEY"]);
    assert!(!format!("{draft:?}").contains("Bearer abc"), "the value is never kept");
}

#[tokio::test]
async fn a_credential_query_param_or_var_written_out_becomes_a_secret_reference() {
    let doc = json!({"baseUrl": "https://api.test", "vars": {"token": "abc123"}, "apis": [
        {"id": "search", "path": "/search", "query": {"api_key": "abc123", "q": "shoes", "limit": 5, "access_token": 987_654},
         "vars": {"name": "ada", "retries": 3, "password": "${secret.SHOP_PASSWORD}", "trace": "Xk9pQ2mZ7vR4tL8wB3nY6cH1"}}
    ]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let api = &draft.groups[0].apis[0];
    let query = json!({"access_token": "${secret.GITHUB_ACCESS_TOKEN}", "api_key": "${secret.GITHUB_API_KEY}",
        "limit": 5, "q": "shoes"});
    assert_eq!((api.query.len(), api.extra.get("query")), (0, Some(&query)), "the number stays one");
    let vars = json!({"token": "${secret.GITHUB_TOKEN}", "name": "ada", "retries": 3,
        "password": "${secret.SHOP_PASSWORD}", "trace": "${secret.GITHUB_TRACE}"});
    assert_eq!(Value::Object(api.vars.clone().into_iter().collect()), vars);
    let names: Vec<&str> = draft.secrets.iter().map(|secret| secret.name.as_str()).collect();
    assert_eq!(names, ["GITHUB_TOKEN", "GITHUB_TRACE", "GITHUB_ACCESS_TOKEN", "GITHUB_API_KEY", "SHOP_PASSWORD"]);
    let places: Vec<&str> = draft.secrets.iter().map(|secret| secret.found_at.as_str()).collect();
    assert_eq!(places[..3], ["GET /search: var token", "GET /search: var trace", "GET /search: query access_token"]);
    let shown = format!("{draft:?}");
    assert!(!shown.contains("abc123") && !shown.contains("987654"), "the value is never kept");
}

#[tokio::test]
async fn a_base_url_with_no_value_in_the_config_is_kept_as_written() {
    let doc = json!({"baseUrl": "${var.elsewhere}", "apis": [{"id": "ping", "path": "/ping"}]});
    let draft = importer().read(&source(&doc), &opts(&["ping"])).await.unwrap_or_default();
    let group = &draft.groups[0];
    assert_eq!((group.base_url.as_deref(), group.config_vars.len()), (Some("${var.elsewhere}"), 0));
    assert_eq!(group.apis[0].path, "/ping");
}

#[tokio::test]
async fn a_file_without_apis_is_invalid() {
    let read = importer().read(&source(&json!({"name": "x"})), &opts(&[])).await;
    assert!(read.is_err_and(|error| error.to_string().contains("no `apis` list")));
}

#[tokio::test]
async fn a_graphql_files_type_and_path_go_onto_each_api() {
    let doc = json!({"type": "graphql", "baseUrl": "https://api.test", "graphql": {"path": "/api/graphql"}, "apis": [
        {"id": "getUser", "graphql": {"document": "query GetUser { me { id } }", "variables": {"id": "${var.userId}"}}},
        {"id": "ping", "type": "http", "path": "/ping"}
    ]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let apis = &draft.groups[0].apis;
    assert_eq!((apis[0].path.as_str(), apis[0].extra.get("type")), ("/api/graphql", Some(&json!("graphql"))));
    let request = json!({"document": "query GetUser { me { id } }", "variables": {"id": "${var.userId}"}});
    assert_eq!(apis[0].extra.get("graphql"), Some(&request));
    assert_eq!((apis[1].path.as_str(), apis[1].extra.get("type")), ("/ping", Some(&json!("http"))));
}

#[tokio::test]
async fn a_files_hooks_run_before_each_apis_own() {
    let doc = json!({"baseUrl": "https://api.test", "beforeRequest": [{"script": "hooks/sign.ts#sign"}],
        "afterResponse": [{"script": "hooks/check.ts#check"}], "apis": [
        {"id": "upload", "path": "/upload", "beforeRequest": [{"script": "hooks/stamp.ts#stamp"}]}
    ]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let api = &draft.groups[0].apis[0];
    let before = json!([{"script": "hooks/sign.ts#sign"}, {"script": "hooks/stamp.ts#stamp"}]);
    assert_eq!(api.extra.get("beforeRequest"), Some(&before));
    assert_eq!(api.extra.get("afterResponse"), Some(&json!([{"script": "hooks/check.ts#check"}])));
}

#[tokio::test]
async fn a_file_key_no_api_can_hold_refuses_the_copy_by_name() {
    let doc = json!({"baseUrl": "https://api.test", "vars": {"region": "eu"},
        "profiles": [{"id": "us", "vars": {"region": "us"}}], "apis": [{"id": "ping", "path": "/ping"}]});
    let read = importer().read(&source(&doc), &opts(&[])).await;
    let reason = "cannot read services/github/github.api.yaml: it sets `profiles`, which no api can carry into another file: \
        take it out of the collection, save, then add it to the project by hand";
    assert!(read.as_ref().is_err_and(|error| error.to_string() == reason), "{read:?}");
    let doc = json!({"type": "graphql", "graphql": {"schema": {"$file": "s.graphql"}}, "grpc": {"service": "a.B"},
        "apis": []});
    let read = importer().read(&source(&doc), &opts(&[])).await;
    assert!(read.is_err_and(|error| error.to_string().contains("it sets `grpc`, which")));
}

#[tokio::test]
async fn a_schema_or_a_source_is_left_out_with_a_note_naming_it() {
    let doc = json!({"type": "graphql", "baseUrl": "https://api.test", "graphql": {"schema": {"$file": "s.graphql"}},
        "apis": [{"id": "me", "graphql": {"document": "query Me { me { id } }"}}]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let notes: Vec<(&str, &str)> = draft.notes.iter().map(|note| (note.at.as_str(), note.message.as_str())).collect();
    let schema = "`graphql.schema` only checks the GraphQL documents against a schema, so it is not copied: add it \
        to the api file by hand to keep those checks";
    assert_eq!(notes, [("github", schema)]);
    assert_eq!(draft.groups[0].apis[0].path, "/graphql");
    let doc = json!({"baseUrl": "https://api.test", "source": {"openapi": "specs/github.yaml"},
        "apis": [{"id": "ping", "path": "/ping"}]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let synced = "`source` only says where `vc sync` reads the spec, so it is not copied: add it to the api file by \
        hand to keep syncing it";
    assert_eq!(draft.notes.iter().map(|note| note.message.as_str()).collect::<Vec<_>>(), [synced]);
    assert!(!format!("{:?}", draft.groups[0].apis[0]).contains("specs/github.yaml"), "the key is not on the api");
}

#[tokio::test]
async fn a_var_set_under_the_default_profile_and_every_var_the_apis_read_go_with_the_copy() {
    let config = json!({"vars": {"region": "eu", "apiToken": "tok-1"}, "profiles": [
        {"id": "staging", "vars": {"apiUrl": "https://staging.test"}},
        {"id": "local", "default": true, "vars": {"apiUrl": "https://api.test/v2", "region": "us", "deep": {"a": 1}}}
    ]});
    let doc = json!({"baseUrl": "${var.apiUrl}", "apis": [{"id": "ping", "path": "/ping",
        "headers": {"x-region": "${var.region}", "x-token": "${var.apiToken}", "x-deep": "${var.deep}"}}]});
    let draft = importer_with(config).read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let group = &draft.groups[0];
    assert_eq!(group.base_url.as_deref(), Some("${var.githubUrl}"));
    assert_eq!(group.config_vars.get("githubUrl"), Some(&json!("https://api.test")), "the profile's, not undefined");
    assert_eq!(group.apis[0].path, "/v2/ping");
    let used: Vec<(&str, &Value)> = group.used_vars.iter().map(|(name, value)| (name.as_str(), value)).collect();
    assert_eq!(used, [("region", &json!("us")), ("apiToken", &json!("${secret.GITHUB_API_TOKEN}"))]);
    let secrets: Vec<(&str, &str)> =
        draft.secrets.iter().map(|secret| (secret.name.as_str(), secret.found_at.as_str())).collect();
    assert_eq!(secrets, [("GITHUB_API_TOKEN", "vibranium.config.yaml: var apiToken")]);
    let deep = "var `deep` holds a map or a list, so it is not copied: add it to the project's config by hand";
    assert_eq!(draft.notes.iter().map(|note| note.message.as_str()).collect::<Vec<_>>(), [deep]);
    assert!(!format!("{draft:?}").contains("tok-1"), "the value is never kept");
}

#[tokio::test]
async fn a_base_url_kept_as_written_takes_the_vars_it_reads_and_a_vars_secret_is_declared() {
    let config = json!({"vars": {"host": "api.test:8080", "key": "${secret.SHOP_KEY}"}});
    let doc =
        json!({"baseUrl": "${var.host}", "apis": [{"id": "ping", "path": "/ping", "query": {"k": "${var.key}"}}]});
    let draft = importer_with(config).read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let group = &draft.groups[0];
    assert_eq!((group.base_url.as_deref(), group.config_vars.len()), (Some("${var.host}"), 0), "no origin to lift");
    let used: Vec<(&str, &Value)> = group.used_vars.iter().map(|(name, value)| (name.as_str(), value)).collect();
    assert_eq!(used, [("key", &json!("${secret.SHOP_KEY}")), ("host", &json!("api.test:8080"))]);
    let secrets: Vec<(&str, &str)> =
        draft.secrets.iter().map(|secret| (secret.name.as_str(), secret.found_at.as_str())).collect();
    assert_eq!(secrets, [("SHOP_KEY", "vibranium.config.yaml: var key uses it")]);
}

#[tokio::test]
async fn a_check_is_copied_as_written_and_only_what_is_sent_is_lifted() {
    let doc = json!({"baseUrl": "https://api.test", "apis": [{"id": "login", "method": "POST", "path": "/login",
        "body": {"token": "t0k3n"},
        "expect": {"body": {"token_type": "bearer", "session": "anon", "id": "Xk9pQ2mZ7vR4tL8wB3nY6cH1"}},
        "saveOn": {"$in": [200, 201]},
        "exchange": [{"send": {"token": "s3nd"}}, {"receive": {"data": {"token": "r3cv"}}}]}]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let api = &draft.groups[0].apis[0];
    let expect = json!({"body": {"token_type": "bearer", "session": "anon", "id": "Xk9pQ2mZ7vR4tL8wB3nY6cH1"}});
    assert_eq!(api.extra.get("expect"), Some(&expect));
    assert_eq!(api.extra.get("saveOn"), Some(&json!({"$in": [200, 201]})));
    let exchange = json!([{"send": {"token": "${secret.GITHUB_TOKEN}"}}, {"receive": {"data": {"token": "r3cv"}}}]);
    assert_eq!(api.extra.get("exchange"), Some(&exchange));
    assert_eq!(api.body, Some(json!({"token": "${secret.GITHUB_TOKEN}"})));
    let names: Vec<&str> = draft.secrets.iter().map(|secret| secret.name.as_str()).collect();
    assert_eq!(names, ["GITHUB_TOKEN"], "nothing in a check is declared");
}

#[tokio::test]
async fn an_apis_own_auth_replaces_its_files_whole() {
    let doc = json!({"baseUrl": "https://api.test", "auth": {"use": "github", "vars": {"scope": "repo"}}, "apis": [
        {"id": "a", "path": "/a", "auth": {"use": "admin"}}, {"id": "b", "path": "/b"}
    ]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let apis = &draft.groups[0].apis;
    assert_eq!(apis[0].extra.get("auth"), Some(&json!({"use": "admin"})));
    assert_eq!(apis[1].extra.get("auth"), Some(&json!({"use": "github", "vars": {"scope": "repo"}})));
}

#[tokio::test]
async fn a_credential_at_any_depth_of_any_key_becomes_a_secret_reference() {
    let doc = json!({"baseUrl": "https://api.test", "auth": {"use": "basic", "vars": {"user": "ada", "password": "hunter2"}},
        "apis": [{"id": "me", "path": "/me", "cookies": {"session": "abc123", "theme": "dark"},
            "body": {"user": {"name": "ada", "pin_code": 4321, "client_secret": "s3cr3t"}},
            "jsonrpc": {"method": "login", "params": [{"token": "t0k3n", "keep": "${secret.KEPT}"}]}}]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let api = &draft.groups[0].apis[0];
    let auth = json!({"use": "basic", "vars": {"user": "ada", "password": "${secret.GITHUB_PASSWORD}"}});
    assert_eq!(api.extra.get("auth"), Some(&auth));
    assert_eq!(api.extra.get("cookies"), Some(&json!({"session": "${secret.GITHUB_SESSION}", "theme": "dark"})));
    let body = json!({"user": {"name": "ada", "pin_code": 4321, "client_secret": "${secret.GITHUB_CLIENT_SECRET}"}});
    assert_eq!(api.body, Some(body));
    let rpc = json!({"method": "login", "params": [{"token": "${secret.GITHUB_TOKEN}", "keep": "${secret.KEPT}"}]});
    assert_eq!(api.extra.get("jsonrpc"), Some(&rpc));
    let names: Vec<&str> = draft.secrets.iter().map(|secret| secret.name.as_str()).collect();
    assert_eq!(names, ["GITHUB_CLIENT_SECRET", "GITHUB_PASSWORD", "GITHUB_SESSION", "GITHUB_TOKEN", "KEPT"]);
    let places: Vec<&str> = draft.secrets.iter().map(|secret| secret.found_at.as_str()).collect();
    let lifted =
        ["body client_secret", "auth password", "cookies session", "jsonrpc token"].map(|at| format!("GET /me: {at}"));
    assert_eq!(places[..4], lifted);
    let shown = format!("{draft:?}");
    assert!(["hunter2", "abc123", "s3cr3t", "t0k3n"].iter().all(|value| !shown.contains(value)), "{shown}");
}

#[test]
fn the_project_root_is_above_the_first_services_folder() {
    assert_eq!(super::root_of("services/web-services/web-services.api.yaml"), Some(""));
    assert_eq!(super::root_of("vendor/shop/services/web-services/web-services.api.yaml"), Some("vendor/shop/"));
    assert_eq!(super::root_of("services/services/services.api.yaml"), Some(""));
    assert_eq!(super::root_of("my-services/web/web.api.yaml"), None);
    assert_eq!(super::root_of("web-services.api.yaml"), None);
}

#[tokio::test]
async fn a_service_named_like_its_folder_reads_the_config_at_the_project_root() {
    let doc = json!({"baseUrl": "${var.githubUrl}", "apis": [{"id": "ping", "path": "/ping"}]});
    let source = ImportSource {
        location: "services/web-services/web-services.api.yaml".to_owned(),
        bytes: doc.to_string().into_bytes(),
    };
    let draft = importer().read(&source, &opts(&[])).await.unwrap_or_default();
    let group = &draft.groups[0];
    assert_eq!(group.config_vars.get("githubUrl"), Some(&json!("https://api.github.com")));
    assert_eq!(group.apis[0].path, "/v3/ping");
}

#[tokio::test]
async fn a_secret_read_with_spaces_a_pipe_or_a_default_is_declared() {
    let doc = json!({"apis": [{"id": "ping", "path": "/ping",
        "headers": {"x-key": "${ secret.KEY | trim }", "x-other": "${default(secret.OTHER_1, '')}"}}]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let secrets: Vec<(&str, &str)> =
        draft.secrets.iter().map(|secret| (secret.name.as_str(), secret.found_at.as_str())).collect();
    assert_eq!(secrets, [("KEY", "GET /ping: uses it"), ("OTHER_1", "GET /ping: uses it")]);
}

#[tokio::test]
async fn the_vars_in_a_base_urls_path_and_in_its_origins_value_go_with_the_copy() {
    let config = json!({"vars": {"apiUrl": "https://${var.region}.api.test", "region": "${var.zone}-1", "zone": "eu",
        "version": "v2", "unused": "x"}});
    let doc = json!({"baseUrl": "${var.apiUrl}/${var.version}", "apis": [{"id": "ping", "path": "/ping"}]});
    let draft = importer_with(config).read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let group = &draft.groups[0];
    assert_eq!(group.base_url.as_deref(), Some("${var.githubUrl}"));
    assert_eq!(group.config_vars.get("githubUrl"), Some(&json!("https://${var.region}.api.test")));
    assert_eq!(group.apis[0].path, "/${var.version}/ping");
    let used: Vec<(&str, &Value)> = group.used_vars.iter().map(|(name, value)| (name.as_str(), value)).collect();
    assert_eq!(used, [("region", &json!("${var.zone}-1")), ("version", &json!("v2")), ("zone", &json!("eu"))]);
}

#[tokio::test]
async fn a_base_url_written_out_takes_the_vars_of_its_host_and_its_path() {
    let config = json!({"vars": {"host": "api.test", "version": "v1"}});
    let doc = json!({"baseUrl": "https://${var.host}/${var.version}", "apis": [{"id": "ping", "path": "/ping"}]});
    let draft = importer_with(config).read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let group = &draft.groups[0];
    assert_eq!(group.config_vars.get("githubUrl"), Some(&json!("https://${var.host}")));
    let used: Vec<(&str, &Value)> = group.used_vars.iter().map(|(name, value)| (name.as_str(), value)).collect();
    assert_eq!(used, [("host", &json!("api.test")), ("version", &json!("v1"))]);
}

#[tokio::test]
async fn a_secret_a_base_url_reads_is_declared() {
    let config = json!({"vars": {"apiUrl": "https://${secret.TENANT}.api.test"}});
    let doc = json!({"baseUrl": "${var.apiUrl}/${secret.PATH_KEY}", "apis": [{"id": "ping", "path": "/ping"}]});
    let draft = importer_with(config).read(&source(&doc), &opts(&[])).await.unwrap_or_default();
    let secrets: Vec<(&str, &str)> =
        draft.secrets.iter().map(|secret| (secret.name.as_str(), secret.found_at.as_str())).collect();
    assert_eq!(secrets, [("TENANT", "baseUrl: uses it"), ("PATH_KEY", "baseUrl: uses it")]);
}

#[path = "typed_tests.rs"]
mod typed;
