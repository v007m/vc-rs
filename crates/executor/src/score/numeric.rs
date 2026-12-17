//! `numeric` (D1199): the answer's number is within a tolerance of a value. A text answer gives
//! its last number, as lm-eval's GSM8K flexible extract reads one.

use regex::Regex;
use serde_json::{Value, json};

use super::{ScoreInput, Scored, Scorer, read};

/// A number in text: digits with thousands commas and a fraction; a `$` before it or a `%`
/// after it is not part of it.
const NUMBER: &str = r"-?\d[\d,]*(?:\.\d+)?";

/// The `numeric` scorer.
#[derive(Debug)]
pub struct Numeric;

impl Scorer for Numeric {
    fn score(&self, input: &ScoreInput<'_>) -> Scored {
        scored(input).unwrap_or_else(Scored::Error)
    }
}

fn scored(input: &ScoreInput<'_>) -> Result<Scored, String> {
    let value = read::number(input.config, "value", None)?;
    let tolerance = read::number(input.config, "tolerance", Some(0.0))?;
    let relative = read::number(input.config, "relative", Some(0.0))?;
    if tolerance < 0.0 || relative < 0.0 {
        return Err("`tolerance` and `relative` are 0 or more".to_owned());
    }
    let Some((read, number)) = answered(input.of)? else {
        let raw = json!({"read": null, "value": value, "difference": null});
        return Ok(Scored::binary(false, "the answer holds no number".to_owned(), raw));
    };
    let allowed = tolerance.max(relative * value.abs());
    let difference = (number - value).abs();
    let within = difference <= allowed;
    let not = if within { "" } else { " not" };
    let reason = format!("the answer's number is{not} within {allowed} of {value}");
    Ok(Scored::binary(within, reason, json!({"read": read, "value": value, "difference": difference})))
}

/// A number read: the value it was read from, and the number.
type Read = (Value, f64);

/// The number `of` holds, with what was read: a JSON number as it is, else the last number in
/// its text; `None` when it holds none.
fn answered(of: &Value) -> Result<Option<Read>, String> {
    if let Value::Number(number) = of {
        return Ok(number.as_f64().map(|read| (of.clone(), read)));
    }
    let text = read::text(of)?;
    let pattern = Regex::new(NUMBER).map_err(|error| error.to_string())?;
    let last = pattern.find_iter(&text).last();
    Ok(last.and_then(|found| {
        let read = found.as_str().replace(',', "").parse::<f64>().ok()?;
        Some((Value::String(found.as_str().to_owned()), read))
    }))
}

#[cfg(test)]
#[path = "numeric_tests.rs"]
mod tests;
