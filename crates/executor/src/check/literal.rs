//! Arguments rendered with no call to read: a threshold or gate holds literal values only, so a
//! reference in one fails to render.

use serde_json::{Map, Value};
use vc_model::{Part, TemplateValue};
use vc_template::RenderError;

use super::Arguments;

/// Renders a matcher's literal value; a load threshold has no call for a reference to read.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct LiteralArgs;

impl Arguments for LiteralArgs {
    fn render(&self, value: &TemplateValue) -> Result<Value, RenderError> {
        literal(value).ok_or_else(|| RenderError::invalid("a load threshold takes a literal value, not a reference"))
    }
}

/// `value` as JSON, when it holds no reference.
fn literal(value: &TemplateValue) -> Option<Value> {
    match value {
        TemplateValue::Null => Some(Value::Null),
        TemplateValue::Bool(flag) => Some(Value::Bool(*flag)),
        TemplateValue::Number(number) => Some(Value::Number(number.clone())),
        TemplateValue::String(template) => template
            .parts
            .iter()
            .map(|part| if let Part::Literal(text) = part { Some(text.as_str()) } else { None })
            .collect::<Option<String>>()
            .map(Value::String),
        TemplateValue::List(items) => items.iter().map(literal).collect::<Option<Vec<_>>>().map(Value::Array),
        TemplateValue::Map(fields) => fields
            .iter()
            .map(|(name, field)| literal(field).map(|field| (name.clone(), field)))
            .collect::<Option<Map<_, _>>>()
            .map(Value::Object),
        _ => None,
    }
}
