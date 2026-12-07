//! A load threshold's limit in the unit of its metric.

use serde_json::Value;
use vc_loadtest::Unit;
use vc_model::{Pos, SourceFileId, SourceSpan};

/// `limit` as it was written: each number of a share's limit as a percentage, `"1%"` for `1%`;
/// every other unit's limit is as it was (D977).
pub fn as_written(unit: Unit, limit: &Value) -> Value {
    match limit {
        Value::Number(number) if unit == Unit::SHARE => {
            number.as_f64().map_or_else(|| limit.clone(), |value| Value::from(unit.show(value)))
        }
        Value::Array(items) => Value::Array(items.iter().map(|item| as_written(unit, item)).collect()),
        Value::Object(fields) => {
            Value::Object(fields.iter().map(|(name, arg)| (name.clone(), as_written(unit, arg))).collect())
        }
        other => other.clone(),
    }
}

/// `limit` with each duration text of a latency threshold in milliseconds (`"1ms"` is `1.0`), the
/// unit of its metric; every other value is as it was.
pub fn in_unit(unit: Unit, limit: &Value) -> Value {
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

#[cfg(test)]
#[path = "load_limit_tests.rs"]
mod tests;
