//! What `vc mock` reads from a spec snapshot (`openapi/<fileId>.yaml`, D996, D997): the
//! operation with an api's `operationId`, its success response's example and schema, and its
//! request schema and required parameters.

use serde_json::Value;
use vc_model::Method;

/// How deep a chain of local `$ref`s is followed.
const MAX_REFS: usize = 8;

/// One operation of a snapshot.
#[derive(Clone, Copy, Debug)]
pub struct Operation<'d> {
    doc: &'d Value,
    /// The path key, `/users/{id}`.
    path: &'d str,
    /// The method key as written, `get`.
    method: &'d str,
    item: &'d Value,
    op: &'d Value,
}

/// The operation of `doc` whose `operationId` is `id`.
pub fn operation<'d>(doc: &'d Value, id: &str) -> Option<Operation<'d>> {
    let paths = doc.get("paths")?.as_object()?;
    paths.iter().find_map(|(path, item)| {
        let item = resolve(doc, item);
        let ops = item.as_object()?;
        ops.iter().find_map(|(method, op)| {
            let known = Method::named(&method.to_ascii_uppercase()).is_some();
            let named = op.get("operationId").and_then(Value::as_str) == Some(id);
            (known && named).then_some(Operation { doc, path, method, item, op })
        })
    })
}

/// `value`, or what its local `$ref` chain points at.
pub fn resolve<'d>(doc: &'d Value, value: &'d Value) -> &'d Value {
    let mut at = value;
    for _ in 0..MAX_REFS {
        let pointer = at.get("$ref").and_then(Value::as_str).and_then(|text| text.strip_prefix('#'));
        match pointer.and_then(|pointer| doc.pointer(pointer)) {
            Some(next) => at = next,
            None => break,
        }
    }
    at
}

impl<'d> Operation<'d> {
    /// The example of the success response's JSON: its `example`, else its first
    /// `examples.*.value`, else its schema's `example`.
    pub fn example(&self) -> Option<Value> {
        let media = self.success_json()?;
        let first = || {
            let examples = media.get("examples")?.as_object()?;
            examples.values().find_map(|example| resolve(self.doc, example).get("value"))
        };
        let schema = || self.response_schema().and_then(|schema| schema.get("example"));
        media.get("example").or_else(first).or_else(schema).cloned()
    }

    /// The success response's JSON schema, its `$ref`s left for the sampler to follow.
    pub fn response_schema(&self) -> Option<&'d Value> {
        self.success_json()?.get("schema")
    }

    /// The JSON pointer of the request body's JSON schema in the snapshot.
    pub fn request_pointer(&self) -> Option<String> {
        let body = self.op.get("requestBody")?;
        let base = match body.get("$ref").and_then(Value::as_str) {
            Some(target) => target.strip_prefix('#')?.to_owned(),
            None => format!("/paths/{}/{}/requestBody", escape(self.path), escape(self.method)),
        };
        let pointer = format!("{base}/content/application~1json/schema");
        self.doc.pointer(&pointer).map(|_| pointer)
    }

    /// Whether the request body says `required: true`; the spec's default is `false`.
    pub fn body_required(&self) -> bool {
        let body = self.op.get("requestBody").map(|body| resolve(self.doc, body));
        body.and_then(|body| body.get("required")) == Some(&Value::Bool(true))
    }

    /// The `required` query and header parameters, as `(in, name)`; the operation's own
    /// replace the path item's with the same place and name (a header's name in any case).
    pub fn required(&self) -> Vec<(String, String)> {
        let listed = |holder: &'d Value| holder.get("parameters").and_then(Value::as_array).into_iter().flatten();
        let (mut seen, mut found) = (Vec::<(String, String)>::new(), Vec::new());
        for parameter in listed(self.op).chain(listed(self.item)) {
            let parameter = resolve(self.doc, parameter);
            let text = |key: &str| parameter.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
            let named = (text("in"), text("name"));
            if seen.iter().any(|held| same_parameter(held, &named)) {
                continue;
            }
            seen.push(named.clone());
            let required = parameter.get("required") == Some(&Value::Bool(true));
            if required && ["query", "header"].contains(&named.0.as_str()) {
                found.push(named);
            }
        }
        found
    }

    /// The JSON media type of the first 2xx response, else of `default`.
    fn success_json(&self) -> Option<&'d Value> {
        let responses = self.op.get("responses")?.as_object()?;
        let success = responses.iter().find(|(code, _)| code.starts_with('2')).map(|(_, response)| response);
        let response = resolve(self.doc, success.or_else(|| responses.get("default"))?);
        response.get("content")?.get("application/json")
    }
}

/// Whether two `(in, name)` pairs name one parameter: the same place and name, the name in any
/// case for a header.
fn same_parameter((place, name): &(String, String), (other_place, other_name): &(String, String)) -> bool {
    place == other_place && (name == other_name || (place == "header" && name.eq_ignore_ascii_case(other_name)))
}

/// `text` as one JSON pointer token.
fn escape(text: &str) -> String {
    text.replace('~', "~0").replace('/', "~1")
}

#[cfg(test)]
#[path = "mock_spec_tests.rs"]
mod tests;
