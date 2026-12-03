//! A load threshold's limit in the unit of its metric.

use serde_json::Value;
use vc_loadtest::Unit;
use vc_model::{Pos, SourceFileId, SourceSpan};

/// `limit` with each duration text of a latency threshold in milliseconds (`"1ms"` is `1.0`), the
/// unit of its metric; every other value is as it was.
pub(crate) fn in_unit(unit: Unit, limit: &Value) -> Value {
    match limit {
        Value::String(text) if unit == Unit::MS => {
            let at = SourceSpan::new(SourceFileId::new(0), Pos::START, Pos::START);
            let parsed = vc_template::parse_duration(text, at);
            parsed.map_or_else(|_| limit.clone(), |time| Value::from(unit.round(time.get().as_secs_f64() * 1000.0)))
        }
        Value::Array(items) => Value::Array(items.iter().map(|item| in_unit(unit, item)).collect()),
        Value::Object(fields) => {
            Value::Object(fields.iter().map(|(name, arg)| (name.clone(), in_unit(unit, arg))).collect())
        }
        other => other.clone(),
    }
}
