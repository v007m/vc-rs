use serde_json::json;
use vc_interfaces::PluginPermissions;

use super::clash;
use crate::plugin_lock::Locked;
use crate::plugin_manifest::manifest;

/// An executor plugin's manifest with `types` as written.
fn executor(types: &str) -> String {
    format!("id: kv\nversion: 1.0.0\ntype: executor\nentry: {{command: python3, args: [kv.py]}}\n{types}")
}

const KV: &str = concat!(
    "types:\n",
    "  - name: kv\n",
    "    schema:\n",
    "      type: object\n",
    "      required: [op, key]\n",
    "      additionalProperties: false\n",
    "      properties:\n",
    "        op: {enum: [get, put, delete]}\n",
    "        key: {type: string}\n",
    "        value: {type: string}\n",
    "  - name: kvadmin\n",
    "    schema: {type: object}\n",
);

#[test]
fn an_executor_lists_its_types_each_with_its_inline_schema() {
    let read = manifest(&executor(KV)).unwrap();
    let names: Vec<&str> = read.types.iter().map(|plugin_type| plugin_type.name.as_str()).collect();
    assert_eq!(names, ["kv", "kvadmin"], "a type may share its plugin's ID (D1165)");
    let expected = json!({
        "type": "object",
        "required": ["op", "key"],
        "additionalProperties": false,
        "properties": {"op": {"enum": ["get", "put", "delete"]}, "key": {"type": "string"}, "value": {"type": "string"}},
    });
    assert_eq!(read.types[0].schema, expected);
    assert_eq!(manifest(&executor("")).unwrap().types, [], "an executor may list none");
}

#[test]
fn a_key_this_vc_does_not_know_is_left_alone() {
    let later = executor(&format!("{KV}later:\n  - name: tone\n    schema: {{type: object}}\n"));
    assert_eq!(manifest(&later).unwrap().types.len(), 2);
    let described = executor("types:\n  - name: kv\n    description: a key-value store\n    schema: {}\n");
    assert_eq!(manifest(&described).unwrap().types[0].schema, json!({}));
}

#[test]
fn only_an_executor_plugin_lists_types() {
    let reporter = "id: report\nversion: 1\ntype: reporter\nentry: {command: x}\ntypes: [{name: kv, schema: {}}]\n";
    let refused = manifest(reporter).unwrap_err();
    assert_eq!(refused, "it is a reporter plugin and lists `types`; only an executor plugin adds api types");
    let auth = reporter.replace("type: reporter", "type: auth");
    assert!(manifest(&auth).unwrap_err().starts_with("it is an auth plugin and lists `types`"));
}

#[test]
fn a_type_name_is_a_lowercase_word_no_built_in_type_and_no_api_key() {
    let named = |name: &str| manifest(&executor(&format!("types:\n  - name: {name}\n    schema: {{}}\n"))).unwrap_err();
    assert_eq!(named("keyValue"), "its type `keyValue` is not a lowercase word, such as `keyvalue`");
    assert_eq!(named("kv-store"), "its type `kv-store` is not a lowercase word, such as `kvstore`");
    assert_eq!(named("graphql"), "its type `graphql` is a built-in api type");
    assert_eq!(named("http"), "its type `http` is a built-in api type");
    for key in ["expect", "headers", "body", "apis", "vars", "save"] {
        let refused = named(key);
        assert_eq!(
            refused,
            format!("its type `{key}` is a key an api file takes, so its block could not be told apart")
        );
    }
}

#[test]
fn a_type_listed_twice_or_without_a_name_or_schema_is_refused() {
    let wrong = |types: &str| manifest(&executor(types)).unwrap_err();
    let twice = "types:\n  - {name: kv, schema: {}}\n  - {name: kv, schema: {type: object}}\n";
    assert_eq!(wrong(twice), "it lists the type `kv` twice");
    assert_eq!(wrong("types:\n  - schema: {}\n"), "a `types` item has no `name`");
    assert_eq!(wrong("types:\n  - name: kv\n"), "its type `kv` has no `schema`");
    assert_eq!(wrong("types: kv\n"), "`types` is a value, not a list");
}

#[test]
fn a_schema_that_does_not_compile_is_refused_with_where_it_breaks() {
    let bad = "types:\n  - name: kv\n    schema:\n      type: object\n      properties:\n        op: {type: strung}\n";
    let refused = manifest(&executor(bad)).unwrap_err();
    assert!(refused.starts_with("the schema of its type `kv` does not compile: "), "{refused}");
    assert!(refused.contains("strung"), "{refused}");
    assert!(refused.ends_with("(at `/properties/op/type`)"), "{refused}");
}

fn locked(id: &str, types: &[&str]) -> Locked {
    Locked {
        id: id.to_owned(),
        source: format!("path:plugins/{id}"),
        resolved: format!("plugins/{id}"),
        integrity: "blake3-abc".to_owned(),
        types: types.iter().map(|name| (*name).to_owned()).collect(),
        scorers: Vec::new(),
        formats: Vec::new(),
        permissions: PluginPermissions::default(),
    }
}

#[test]
fn a_type_another_plugin_adds_is_refused_but_the_plugin_s_own_again_is_not() {
    let kv = manifest(&executor(KV)).unwrap();
    let others = [locked("cache", &["redis", "kvadmin"])];
    let refused = clash("kv", &kv.types, &others).unwrap_err();
    assert_eq!(
        refused,
        "its type `kvadmin` is added by the plugin `cache` already: rename the type, or `vc plugin remove cache` first"
    );
    assert_eq!(clash("kv", &kv.types, &[locked("kv", &["kv", "kvadmin"])]), Ok(()), "adding it again updates it");
    assert_eq!(clash("kv", &kv.types, &[locked("cache", &["redis"])]), Ok(()));
}
