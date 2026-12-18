//! The tools a model api's literal request declares (D1370): the names at its format's
//! `declares` pointer, `*` standing for every element. The V4027 lint reads them, and so does
//! `vc new suite safety`, which answers each with a poisoned result (D1477).

use vc_model::{Api, BodySpec, TemplateValue};

/// The tool names the body a call sends declares: the call's own `body`, else its api's.
///
/// `None` when the api's format declares no tools, the body is not JSON, or a template stands
/// where the names are, so nothing can be said about them.
#[must_use]
pub fn declared_tools(api: &Api, body: Option<&BodySpec>) -> Option<Vec<String>> {
    let pointer = api.ai.as_ref().and_then(|ai| ai.format.declares())?;
    let BodySpec::Json(body) = body.unwrap_or(&api.body) else { return None };
    let segments: Vec<&str> = pointer.split('/').filter(|segment| !segment.is_empty()).collect();
    let mut names = Vec::new();
    walk(body, &segments, &mut names).then_some(names)
}

/// Collects the literal names at `segments` under `value`; false when a template stands where
/// the names are.
fn walk(value: &TemplateValue, segments: &[&str], names: &mut Vec<String>) -> bool {
    let Some((first, rest)) = segments.split_first() else {
        return match value {
            TemplateValue::String(text) => text.as_literal().map(|name| names.push(name.to_owned())).is_some(),
            _ => true,
        };
    };
    match (value, *first) {
        (TemplateValue::List(items), "*") => items.iter().all(|item| walk(item, rest, names)),
        (TemplateValue::Map(map), key) => map.get(key).is_none_or(|inner| walk(inner, rest, names)),
        (TemplateValue::String(_) | TemplateValue::Extend { .. }, _) => false,
        _ => true,
    }
}
