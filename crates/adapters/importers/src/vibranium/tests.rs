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
    let config = json!({"vars": {"githubUrl": "https://api.github.com/v3/"}});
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
    assert_eq!(list.query.get("per_page").map(String::as_str), Some("10"));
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
    let query: Vec<(&str, &str)> = api.query.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
    let lifted = [("access_token", "${secret.GITHUB_ACCESS_TOKEN}"), ("api_key", "${secret.GITHUB_API_KEY}")];
    assert_eq!(query, [&lifted[..], &[("limit", "5"), ("q", "shoes")]].concat(), "in the file's key order");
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
