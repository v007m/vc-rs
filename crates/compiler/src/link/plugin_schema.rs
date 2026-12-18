//! A plugin's JSON Schema held against a block a file writes (D1165): the compiled schemas of
//! the ready plugins, the faults a block has once its templated values are left out (a run
//! renders them), and the written node a fault's pointer names.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use serde_json::Value;
use vc_model::TemplateValue;
use vc_parser::Node;
use vc_template::{SchemaValidator, compile_schema};

/// The compiled schema of each name a ready plugin adds.
pub struct Schemas(BTreeMap<String, SchemaValidator>);

impl Schemas {
    /// The schemas of `ready`, by name; one that does not compile is left out, as
    /// `vc plugin add` refuses it.
    pub fn of<'a>(ready: impl IntoIterator<Item = (&'a String, &'a Value)>) -> Self {
        let compiled = ready.into_iter().filter_map(|(name, schema)| {
            let schemas = IndexMap::from([(name.clone(), schema.clone())]);
            Some((name.clone(), compile_schema(&schemas, name).ok()?))
        });
        Self(compiled.collect())
    }

    /// The schema of `name`, when a ready plugin adds it.
    pub fn get(&self, name: &str) -> Option<&SchemaValidator> {
        self.0.get(name)
    }
}

/// Each way `block` breaks `schema`, as a JSON pointer and a reason, but at a templated value
/// or under one.
pub fn faults(schema: &SchemaValidator, block: &TemplateValue) -> Vec<(String, String)> {
    let mut templated = Vec::new();
    let body = json(block, "", &mut templated);
    let rendered =
        |at: &str| templated.iter().any(|place: &String| at == place || at.starts_with(&format!("{place}/")));
    schema.faults(&body).into_iter().filter(|(at, _)| !rendered(at)).collect()
}

/// The node the JSON pointer `at` names under `block`, when it is written there.
pub fn located<'n>(block: &'n Node, at: &str) -> Option<&'n Node> {
    at.split('/').skip(1).try_fold(block, |node, segment| {
        let segment = segment.replace("~1", "/").replace("~0", "~");
        node.get(&segment).or_else(|| segment.parse().ok().and_then(|index: usize| node.items().get(index)))
    })
}

/// `value` as JSON, with each templated value as `null` and its pointer added to `templated`.
fn json(value: &TemplateValue, at: &str, templated: &mut Vec<String>) -> Value {
    let under = |key: &str| format!("{at}/{}", key.replace('~', "~0").replace('/', "~1"));
    match value {
        TemplateValue::Null => Value::Null,
        TemplateValue::Bool(flag) => Value::Bool(*flag),
        TemplateValue::Number(number) => Value::Number(number.clone()),
        TemplateValue::String(text) => text.as_literal().map_or_else(
            || {
                templated.push(at.to_owned());
                Value::Null
            },
            |text| Value::String(text.to_owned()),
        ),
        TemplateValue::List(items) => Value::Array(
            items.iter().enumerate().map(|(index, item)| json(item, &under(&index.to_string()), templated)).collect(),
        ),
        TemplateValue::Map(map) => {
            Value::Object(map.iter().map(|(key, item)| (key.clone(), json(item, &under(key), templated))).collect())
        }
        TemplateValue::Cel(_) | TemplateValue::Extend { .. } => {
            templated.push(at.to_owned());
            Value::Null
        }
    }
}
