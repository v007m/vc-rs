//! What `--operation` passes over, the values a copy keeps as written, and the keys an api's
//! type takes (D1791, D1794, D1795).

use serde_json::json;
use vc_interfaces::{ImportDraft, Importer};
use vc_model::Method;

use super::{importer, opts, source};

#[tokio::test]
async fn a_file_none_of_whose_apis_is_named_is_passed_over_whole() {
    let doc = json!({"baseUrl": "https://${secret.B_TOKEN}.api.test", "profiles": [{"id": "us"}],
        "source": {"openapi": "b.yaml"}, "apis": [{"id": "ping", "path": "/ping"}]});
    let draft = importer().read(&source(&doc), &opts(&["github#listRepos"])).await.unwrap();
    assert_eq!(draft, ImportDraft::default(), "no refusal, no note and no secret from a file nothing is copied from");
    let named = importer().read(&source(&doc), &opts(&["ping"])).await.unwrap_err();
    assert!(named.to_string().contains("it sets `profiles`, which no api can carry"), "{named}");
}

#[tokio::test]
async fn a_save_or_query_value_that_is_not_text_is_copied_as_written() {
    let doc = json!({"baseUrl": "https://api.test", "apis": [{"id": "list", "path": "/items",
        "query": {"tags": ["a", "b"], "q": "shoes", "api_key": "abc123"},
        "save": {"count": {"$cel": "size(response.body)"}, "first": "${response.body[0].id}"}},
        {"id": "plain", "path": "/plain", "query": {"q": "x"}, "save": {"id": "${response.body.id}"}}]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap();
    let (list, plain) = (&draft.groups[0].apis[0], &draft.groups[0].apis[1]);
    assert!(list.query.is_empty() && list.save.is_empty(), "{list:?}");
    let query = json!({"api_key": "${secret.GITHUB_API_KEY}", "q": "shoes", "tags": ["a", "b"]});
    assert_eq!(list.extra.get("query"), Some(&query), "a credential is still lifted");
    let save = json!({"count": {"$cel": "size(response.body)"}, "first": "${response.body[0].id}"});
    assert_eq!(list.extra.get("save"), Some(&save));
    let texts =
        |map: &indexmap::IndexMap<String, String>| map.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>();
    assert_eq!(
        (texts(&plain.query), texts(&plain.save)),
        (vec!["q=x".to_owned()], vec!["id=${response.body.id}".to_owned()])
    );
    assert_eq!((plain.extra.get("query"), plain.extra.get("save")), (None, None));
}

#[tokio::test]
async fn an_api_of_a_plugins_type_gets_no_path_method_or_query() {
    let doc = json!({"type": "kv", "kv": {"namespace": "users"}, "baseUrl": "https://api.test/v1",
        "apis": [{"id": "getUser", "kv": {"op": "get"}, "save": {"user": "${response.body}"}}]});
    let draft = importer().read(&source(&doc), &opts(&[])).await.unwrap();
    let api = &draft.groups[0].apis[0];
    assert_eq!((api.path.as_str(), api.method, api.query.len()), ("", Method::Get, 0));
    assert_eq!(api.extra.get("type"), Some(&json!("kv")));
    assert_eq!(api.extra.get("kv"), Some(&json!({"namespace": "users", "op": "get"})));
    let socket = json!({"baseUrl": "https://api.test", "apis": [{"id": "ws", "type": "websocket", "path": "/ws",
        "method": "GET", "query": {"room": "a"}}]});
    let draft = importer().read(&source(&socket), &opts(&[])).await.unwrap();
    let ws = &draft.groups[0].apis[0];
    assert_eq!(
        (ws.path.as_str(), ws.query.get("room").map(String::as_str)),
        ("/ws", Some("a")),
        "a websocket takes both"
    );
}
