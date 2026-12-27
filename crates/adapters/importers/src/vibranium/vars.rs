//! The config vars a copy takes with it (D1758): what the source's config gives each var under
//! its default profile, as Manage environments writes a value under a profile as often as at
//! the top, and which of them the copied apis read.

use indexmap::IndexMap;
use serde_json::{Map, Value};
use vc_model::template_reads;

/// The config's `vars` with its default profile's `vars` over them: what a run under that
/// profile reads. Only the top-level `vars` when no profile is the default.
pub fn profiled(config: &Value) -> Value {
    let mut vars = config.get("vars").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut profiles = config.get("profiles").and_then(Value::as_array).into_iter().flatten();
    let default = profiles.find(|profile| profile.get("default").and_then(Value::as_bool) == Some(true));
    if let Some(own) = default.and_then(|profile| profile.get("vars")).and_then(Value::as_object) {
        vars.extend(own.clone());
    }
    Value::Object(vars)
}

/// The vars of `vars` that `items` read as `${var.NAME}` without setting them in their own
/// `vars`, then the ones those values read in turn, in the order first read.
pub fn config_reads(items: &[Map<String, Value>], vars: &Value) -> IndexMap<String, Value> {
    let mut names: Vec<String> = Vec::new();
    for item in items {
        let own = item.get("vars").and_then(Value::as_object);
        for name in template_reads(&Value::Object(item.clone()).to_string(), "var") {
            if own.is_none_or(|own| !own.contains_key(&name)) && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let mut read = IndexMap::new();
    let mut at = 0;
    while let Some(name) = names.get(at).cloned() {
        at += 1;
        let Some(value) = vars.get(&name) else { continue };
        for more in template_reads(&value.to_string(), "var") {
            if !names.contains(&more) {
                names.push(more);
            }
        }
        read.insert(name, value.clone());
    }
    read
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;
    use serde_json::{Map, Value, json};

    use super::{config_reads, profiled};

    #[test]
    fn the_default_profiles_vars_go_over_the_configs() {
        let config = json!({"vars": {"apiUrl": "https://top.test", "region": "eu"}, "profiles": [
            {"id": "staging", "vars": {"apiUrl": "https://staging.test"}},
            {"id": "local", "default": true, "vars": {"apiUrl": "http://localhost:4010", "team": "a"}}
        ]});
        let want = json!({"apiUrl": "http://localhost:4010", "region": "eu", "team": "a"});
        assert_eq!(profiled(&config), want);
        let none = json!({"vars": {"a": 1}, "profiles": [{"id": "dev", "vars": {"a": 2}}]});
        assert_eq!(profiled(&none), json!({"a": 1}), "no profile is the default");
        assert_eq!(profiled(&json!({"profiles": [{"id": "dev", "default": true}]})), json!({}));
        assert_eq!(profiled(&Value::Null), json!({}));
    }

    fn items(items: &Value) -> Vec<Map<String, Value>> {
        items.as_array().into_iter().flatten().filter_map(Value::as_object).cloned().collect()
    }

    #[test]
    fn reads_the_config_vars_the_apis_read_and_what_those_read() {
        let vars = json!({"region": "eu", "host": "${var.region}.api.test", "team": "a", "trace": "on", "unused": 1});
        let apis = items(&json!([
            {"id": "a", "headers": {"x-host": "${var.host}", "x-trace": "${var.trace | upper}"}},
            {"id": "b", "vars": {"trace": "off"}, "body": {"team": "${var.team}", "t": "${var.trace}", "s": "${var.saved.id}"}}
        ]));
        let read = config_reads(&apis, &vars);
        let want: IndexMap<String, Value> = [
            ("host", json!("${var.region}.api.test")),
            ("trace", json!("on")),
            ("team", json!("a")),
            ("region", json!("eu")),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
        assert_eq!(read, want, "`saved` is no config var, and `b` sets its own `trace`");
        assert_eq!(config_reads(&[], &vars), IndexMap::<String, Value>::new());
    }
}
