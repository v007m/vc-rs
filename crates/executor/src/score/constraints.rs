//! `constraints` (D1203): the share of `IFEval`'s verifiable instructions the answer follows,
//! strictly or, with `loose`, as `IFEval`'s loose check reads it.

use std::ops::Range;

use serde_json::{Map, Value, json};

use super::instructions::{Check, Followed, INSTRUCTIONS};
use super::{ScoreInput, Scored, Scorer, read, text};

/// The `constraints` scorer.
#[derive(Debug)]
pub struct Constraints;

impl Scorer for Constraints {
    fn score(&self, input: &ScoreInput<'_>) -> Scored {
        scored(input).unwrap_or_else(Scored::Error)
    }
}

fn scored(input: &ScoreInput<'_>) -> Result<Scored, String> {
    let answer = read::text(input.of)?;
    let answers = if read::flag(input.config, "loose", false)? { loosened(&answer) } else { vec![answer] };
    let set: Vec<(&str, Check)> = INSTRUCTIONS.into_iter().filter(|(key, _)| set(input.config, key)).collect();
    if set.is_empty() {
        return Err("no constraint is set".to_owned());
    }
    let (mut met, mut missed) = (Vec::new(), Vec::new());
    for instruction in &set {
        let (follows, measured) = followed(input.config, *instruction, &answers)?;
        if follows { met.push(instruction.0) } else { missed.push((instruction.0, measured)) }
    }
    let reason = reason(&missed, set.len());
    let missed: Vec<Value> =
        missed.into_iter().map(|(key, measured)| json!({ "key": key, "measured": measured })).collect();
    let raw = json!({ "met": met, "missed": missed });
    Ok(Scored::Value { score: text::ratio(met.len(), set.len()), reason, raw })
}

/// Whether the entry sets `key`: present, and neither null nor `false`.
fn set(config: &Map<String, Value>, key: &str) -> bool {
    match config.get(key) {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::String(text)) => text != "false",
        Some(_) => true,
    }
}

/// Whether any of `answers` that holds more than whitespace follows `instruction`, as `IFEval`
/// asks; the measure is the first such answer's.
fn followed(config: &Map<String, Value>, instruction: (&str, Check), answers: &[String]) -> Result<Followed, String> {
    let (key, check) = instruction;
    let read = answers.iter().filter(|answer| !answer.trim().is_empty());
    let results = read.map(|answer| check(config, key, answer)).collect::<Result<Vec<Followed>, String>>()?;
    let follows = results.iter().any(|(follows, _)| *follows);
    Ok((follows, results.into_iter().next().map_or(Value::Null, |(_, measured)| measured)))
}

/// `IFEval`'s loose readings: the answer, without its first line, its last line or both (each
/// trimmed), and each of those without markdown `*`.
fn loosened(answer: &str) -> Vec<String> {
    let lines: Vec<&str> = answer.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    let cut = |kept: Range<usize>| lines.get(kept).unwrap_or_default().join("\n").trim().to_owned();
    let readings = [answer.to_owned(), cut(1..lines.len()), cut(0..last), cut(1..last)];
    let starless: Vec<String> = readings.iter().map(|reading| reading.replace('*', "")).collect();
    readings.into_iter().chain(starless).collect()
}

/// Which instructions were missed, each with what was measured, never the answer.
fn reason(missed: &[(&str, Value)], of: usize) -> String {
    if missed.is_empty() {
        return format!("met each of the {of} constraint(s)");
    }
    let named: Vec<String> = missed
        .iter()
        .map(|(key, measured)| if measured.is_null() { format!("`{key}`") } else { format!("`{key}` ({measured})") })
        .collect();
    format!("met {} of {of} constraint(s); missed {}", of - missed.len(), named.join(", "))
}

#[cfg(test)]
#[path = "constraints_tests.rs"]
mod tests;
