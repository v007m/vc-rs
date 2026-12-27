//! The file-level keys of a vc api file each api carries when it is copied out of its file
//! (D1751): an api lands in a file that may say something else, so it takes what its own file
//! said for it, the way the file's key applies. A key no api can hold is refused, never dropped
//! silently: the two that change nothing an api sends are left out with a note (D1757).

use serde_json::{Map, Value, json};
use vc_model::Protocol;

/// The keys the copy writes on its group, not on each api.
const GROUP: [&str; 3] = ["name", "baseUrl", "apis"];

/// How an api takes its file's value of one key: the file's value, the api, the key.
type Carry = fn(&Value, &mut Map<String, Value>, &str);

/// Each key an api carries, and how; `type` first, as the others read the api's type.
const CARRIED: [(&str, Carry); 11] = [
    ("type", own_or_file),
    ("auth", own_or_file),
    ("headers", key_by_key),
    ("vars", key_by_key),
    ("tools", key_by_key),
    ("ai", read_answers),
    ("sse", streams),
    ("graphql", graphql_path),
    ("jsonrpc", jsonrpc_path),
    ("beforeRequest", file_first),
    ("afterResponse", file_first),
];

/// The blocks whose only key an api carries is `path`.
const PATH_ONLY: [&str; 2] = ["graphql", "jsonrpc"];

/// The keys no api can hold that a copy leaves out with a note, since they only check the apis
/// or sync them and change nothing they send (D1757), each with what its note says.
const DROPPED: [(&str, &str); 2] = [
    (
        "graphql.schema",
        "only checks the GraphQL documents against a schema, so it is not copied: add it to the api file by hand \
         to keep those checks",
    ),
    (
        "source",
        "only says where `vc sync` reads the spec, so it is not copied: add it to the api file by hand to keep \
         syncing it",
    ),
];

/// `item` with each key of `doc` it carries.
pub fn carried(doc: &Value, item: &Value) -> Map<String, Value> {
    let mut item = item.as_object().cloned().unwrap_or_default();
    for (key, carry) in CARRIED {
        if let Some(file) = doc.get(key) {
            carry(file, &mut item, key);
        }
    }
    if let Some(block) = plugin_type(doc) {
        key_by_key(&doc[block], &mut item, block);
    }
    item
}

/// The keys of `doc` no api can carry that refuse the copy (`profiles`, `grpc`), in the map's order.
pub fn refused(doc: &Value) -> Vec<String> {
    uncarried(doc).into_iter().filter(|key| !DROPPED.iter().any(|(dropped, _)| dropped == key)).collect()
}

/// The note on each key of `doc` a copy leaves out (`graphql.schema`, `source`), in the map's order.
pub fn dropped(doc: &Value) -> Vec<String> {
    let note =
        |key: &String| DROPPED.iter().find(|(dropped, _)| dropped == key).map(|(_, why)| format!("`{key}` {why}"));
    uncarried(doc).iter().filter_map(note).collect()
}

/// The keys of `doc` no api can carry, as written (`profiles`, `graphql.schema`), in the map's order.
fn uncarried(doc: &Value) -> Vec<String> {
    let Some(fields) = doc.as_object() else { return Vec::new() };
    let plugin = plugin_type(doc);
    let mut refused = Vec::new();
    for (key, value) in fields {
        let known = GROUP.contains(&key.as_str()) || CARRIED.iter().any(|(carried, _)| carried == key);
        if !known && plugin != Some(key.as_str()) {
            refused.push(key.clone());
        } else if PATH_ONLY.contains(&key.as_str()) {
            let inner = value.as_object().into_iter().flat_map(Map::keys).filter(|inner| *inner != "path");
            refused.extend(inner.map(|inner| format!("{key}.{inner}")));
        }
    }
    refused
}

/// The file's `type` when a plugin adds it and the file writes its block: `kv` for `type: kv`.
fn plugin_type(doc: &Value) -> Option<&str> {
    let kind = doc.get("type").and_then(Value::as_str)?;
    (Protocol::from_key(kind).is_none() && doc.get(kind).is_some()).then_some(kind)
}

/// What the api speaks: its own `type`, which it carries from its file, else `http`.
fn kind(item: &Map<String, Value>) -> &str {
    item.get("type").and_then(Value::as_str).unwrap_or("http")
}

/// The api's own value, else the file's whole: an api's `auth` replaces its file's.
fn own_or_file(file: &Value, item: &mut Map<String, Value>, key: &str) {
    if !item.contains_key(key) {
        item.insert(key.to_owned(), file.clone());
    }
}

/// The file's map with the api's keys over it; an api value that is no map wins whole.
fn key_by_key(file: &Value, item: &mut Map<String, Value>, key: &str) {
    let merged = match (file, item.get(key)) {
        (Value::Object(file), Some(Value::Object(own))) => {
            Value::Object(file.clone().into_iter().chain(own.clone()).collect())
        }
        (_, Some(own)) => own.clone(),
        (file, None) => file.clone(),
    };
    item.insert(key.to_owned(), merged);
}

/// The file's list, then the api's: a hook of the file runs before the api's own.
fn file_first(file: &Value, item: &mut Map<String, Value>, key: &str) {
    let own = item.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let file = file.as_array().cloned().unwrap_or_default();
    item.insert(key.to_owned(), Value::Array(file.into_iter().chain(own).collect()));
}

/// The file's `ai` block, under the api's keys, on an `http` or `sse` api only.
fn read_answers(file: &Value, item: &mut Map<String, Value>, key: &str) {
    if matches!(kind(item), "http" | "sse") {
        key_by_key(file, item, key);
    }
}

/// The file's `sse` block, under the api's keys, on an `sse` api only.
fn streams(file: &Value, item: &mut Map<String, Value>, key: &str) {
    if kind(item) == "sse" {
        key_by_key(file, item, key);
    }
}

fn graphql_path(file: &Value, item: &mut Map<String, Value>, key: &str) {
    routed(file, item, (key, "/graphql"));
}

fn jsonrpc_path(file: &Value, item: &mut Map<String, Value>, key: &str) {
    routed(file, item, (key, "/"));
}

/// On an api of the type `kind` that sets no `path`: the file's `<kind>.path`, else `default`.
fn routed(file: &Value, item: &mut Map<String, Value>, (kind_of, default): (&str, &str)) {
    if kind(item) == kind_of && !item.contains_key("path") {
        let path = file.get("path").cloned().unwrap_or_else(|| json!(default));
        item.insert("path".to_owned(), path);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{carried, dropped, plugin_type, refused, uncarried};

    fn carry(doc: &Value, item: &Value) -> Value {
        Value::Object(carried(doc, item))
    }

    #[test]
    fn an_api_takes_each_file_key_the_way_the_file_applies_it() {
        let doc = json!({"type": "sse", "auth": {"use": "basic", "vars": {"user": "a"}}, "headers": {"a": "1", "b": "2"},
            "vars": {"x": 1}, "tools": {"lookup": {"call": "a#b"}}, "ai": {"format": "openai"}, "sse": {"reconnect": true},
            "beforeRequest": [{"script": "f.ts#a"}], "afterResponse": [{"script": "f.ts#b"}], "baseUrl": "https://x.test"});
        let item = json!({"id": "a", "path": "/a", "auth": {"use": "basic"}, "headers": {"b": "3"}, "vars": {"y": 2},
            "ai": {"price": 1}, "beforeRequest": [{"script": "f.ts#c"}]});
        let want = json!({"id": "a", "path": "/a", "auth": {"use": "basic"}, "headers": {"a": "1", "b": "3"},
            "vars": {"x": 1, "y": 2}, "ai": {"format": "openai", "price": 1}, "type": "sse",
            "tools": {"lookup": {"call": "a#b"}}, "sse": {"reconnect": true},
            "beforeRequest": [{"script": "f.ts#a"}, {"script": "f.ts#c"}], "afterResponse": [{"script": "f.ts#b"}]});
        assert_eq!(carry(&doc, &item), want);
        assert_eq!(uncarried(&doc), Vec::<String>::new());
    }

    #[test]
    fn a_typed_block_reaches_only_the_apis_of_its_type() {
        let doc = json!({"type": "graphql", "graphql": {"path": "/api/graphql"}, "ai": {"format": "openai"},
            "sse": {"reconnect": true}});
        assert_eq!(carry(&doc, &json!({"id": "a"})), json!({"id": "a", "type": "graphql", "path": "/api/graphql"}));
        let own = json!({"id": "b", "path": "/gql"});
        assert_eq!(carry(&doc, &own), json!({"id": "b", "path": "/gql", "type": "graphql"}));
        let http = json!({"id": "c", "type": "http", "path": "/c"});
        assert_eq!(carry(&doc, &http), json!({"id": "c", "type": "http", "path": "/c", "ai": {"format": "openai"}}));
        let bare = json!({"type": "graphql"});
        assert_eq!(carry(&bare, &json!({})), json!({"type": "graphql"}), "no block, so nothing routes");
        let rpc = json!({"type": "jsonrpc", "jsonrpc": {}});
        assert_eq!(carry(&rpc, &json!({"id": "d"})), json!({"id": "d", "type": "jsonrpc", "path": "/"}));
        let gql = json!({"type": "graphql", "graphql": {}});
        assert_eq!(carry(&gql, &json!({})), json!({"type": "graphql", "path": "/graphql"}));
    }

    #[test]
    fn a_plugin_types_block_goes_under_the_apis_keys() {
        let doc = json!({"type": "kv", "kv": {"namespace": "s", "op": "get"}});
        let item = json!({"id": "a", "kv": {"op": "put"}});
        assert_eq!(carry(&doc, &item), json!({"id": "a", "kv": {"namespace": "s", "op": "put"}, "type": "kv"}));
        assert_eq!(uncarried(&doc), Vec::<String>::new());
        assert_eq!(uncarried(&json!({"type": "http", "http": {}})), ["http"]);
        let docs = ["kv", "sse", "jsonrpc", "plugin"].map(|kind| json!({"type": kind, kind: {}}));
        let typed = docs.iter().map(plugin_type).collect::<Vec<_>>();
        assert_eq!(typed, [Some("kv"), None, None, Some("plugin")], "a built-in type is read from the type table");
        assert_eq!(plugin_type(&json!({"type": "kv"})), None, "no block, no plugin type to carry");
    }

    #[test]
    fn a_key_no_api_can_hold_is_named() {
        let doc = json!({"name": "x", "profiles": [{"id": "dev"}], "graphql": {"path": "/g", "schema": {"$file": "s.graphql"}},
            "jsonrpc": {"path": "/", "batch": true}, "grpc": {"service": "a.B"}, "source": {"openapi": "a.yaml"}, "apis": []});
        assert_eq!(uncarried(&doc), ["graphql.schema", "grpc", "jsonrpc.batch", "profiles", "source"]);
        assert_eq!(uncarried(&json!("text")), Vec::<String>::new());
    }

    #[test]
    fn a_schema_and_a_source_are_left_out_with_a_note_and_the_rest_refuse() {
        let doc = json!({"profiles": [{"id": "dev"}], "graphql": {"path": "/g", "schema": {"$file": "s.graphql"}},
            "grpc": {"service": "a.B"}, "source": {"openapi": "a.yaml"}, "apis": []});
        assert_eq!(refused(&doc), ["grpc", "profiles"]);
        let notes = [
            "`graphql.schema` only checks the GraphQL documents against a schema, so it is not copied: add it to the \
             api file by hand to keep those checks",
            "`source` only says where `vc sync` reads the spec, so it is not copied: add it to the api file by hand to \
             keep syncing it",
        ];
        assert_eq!(dropped(&doc), notes);
        let clean = json!({"graphql": {"path": "/g"}, "apis": []});
        assert_eq!((refused(&clean), dropped(&clean)), (Vec::<String>::new(), Vec::<String>::new()));
    }
}
