//! The response paths `vc sdk generate --lang ts` types an api's `body('…')` with (D1077): every
//! path of the api's expected response schema, `$` first, an array's elements both as `[#]`
//! (any index) and `[*]`. Past the caps, or at a key a `.key` step cannot spell, there are none,
//! and the type stays open.

use serde_json::Value;

/// The most steps a path takes from `$`.
const DEEPEST: usize = 8;
/// The most paths an api's union holds.
const MOST: usize = 256;
/// The most `$ref`s followed in a row before a schema counts as unknown.
const MOST_REFS: usize = 16;

/// The step that stands for any one index of an array.
pub const ANY_INDEX: &str = "[#]";

/// The paths of `schema`, a schema in the document `root`, `$` first; `None` past the caps or at
/// a key that is no plain name.
pub fn response_paths<'r>(schema: &'r Value, root: &'r Value) -> Option<Vec<String>> {
    let mut walk = Walk { root, paths: vec!["$".to_owned()] };
    walk.node(schema, ("$", 0))?;
    Some(walk.paths)
}

/// A walk of one schema, with the paths found so far.
struct Walk<'r> {
    root: &'r Value,
    paths: Vec<String>,
}

impl<'r> Walk<'r> {
    /// Adds the paths under `schema`, which is at `at`, `depth` steps from `$`.
    fn node(&mut self, schema: &'r Value, (at, depth): (&str, usize)) -> Option<()> {
        for member in self.members(schema) {
            if let Some(Value::Object(properties)) = member.get("properties") {
                for (key, child) in properties {
                    plain(key).then_some(())?;
                    self.step(child, (format!("{at}.{key}"), depth))?;
                }
            }
            if let Some(items) = member.get("items").filter(|items| items.is_object()) {
                self.step(items, (format!("{at}{ANY_INDEX}"), depth))?;
                self.step(items, (format!("{at}[*]"), depth))?;
            }
        }
        Some(())
    }

    /// Adds `path`, one step below `depth`, and the paths under `schema` there.
    fn step(&mut self, schema: &'r Value, (path, depth): (String, usize)) -> Option<()> {
        let depth = depth.saturating_add(1);
        if depth > DEEPEST {
            return None;
        }
        if !self.paths.contains(&path) {
            if self.paths.len() >= MOST {
                return None;
            }
            self.paths.push(path.clone());
        }
        self.node(schema, (&path, depth))
    }

    /// `schema` and each `allOf`, `anyOf` and `oneOf` schema in it, `$ref`s followed.
    fn members(&self, schema: &'r Value) -> Vec<&'r Value> {
        let Some(schema) = self.resolved(schema) else { return Vec::new() };
        let parts = ["allOf", "anyOf", "oneOf"].into_iter().filter_map(|key| schema.get(key)?.as_array());
        let mut members = vec![schema];
        members.extend(parts.flatten().filter_map(|part| self.resolved(part)));
        members
    }

    /// `schema` with its `$ref`s within `root` followed; `None` for a `$ref` elsewhere or a
    /// chain past [`MOST_REFS`].
    fn resolved(&self, mut schema: &'r Value) -> Option<&'r Value> {
        for _ in 0..MOST_REFS {
            let Some(reference) = schema.get("$ref").and_then(Value::as_str) else { return Some(schema) };
            schema = self.root.pointer(reference.strip_prefix('#')?)?;
        }
        None
    }
}

/// Whether `key` can follow a `.` in a path: a JavaScript name.
pub fn plain(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::response_paths;

    #[test]
    fn paths_cover_properties_array_elements_and_refs_in_the_document() {
        let root = json!({
            "$defs": {"tag": {"type": "object", "properties": {"name": {"type": "string"}}}},
            "type": "object",
            "properties": {"id": {"type": "string"}, "tags": {"type": "array", "items": {"$ref": "#/$defs/tag"}}},
        });
        let paths = response_paths(&root, &root).unwrap();
        let expected = ["$", "$.id", "$.tags", "$.tags[#]", "$.tags[#].name", "$.tags[*]", "$.tags[*].name"];
        assert_eq!(paths, expected);
    }

    #[test]
    fn all_of_members_add_their_properties() {
        let schema = json!({"allOf": [{"properties": {"a": {}}}, {"properties": {"b": {}}}]});
        assert_eq!(response_paths(&schema, &schema).unwrap(), ["$", "$.a", "$.b"]);
    }

    #[test]
    fn a_recursive_schema_a_key_no_step_spells_or_too_many_paths_leave_the_type_open() {
        let recursive = json!({"properties": {"next": {"$ref": "#"}}});
        assert_eq!(response_paths(&recursive, &recursive), None, "deeper than 8 steps");
        let dashed = json!({"properties": {"x-trace": {}}});
        assert_eq!(response_paths(&dashed, &dashed), None);
        let wide: serde_json::Map<String, serde_json::Value> = (0..300).map(|n| (format!("k{n}"), json!({}))).collect();
        let wide = json!({"properties": wide});
        assert_eq!(response_paths(&wide, &wide), None, "over 256 paths");
    }
}
