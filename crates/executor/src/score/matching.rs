//! `match` (D1198): the answer equals, holds or matches a value, or any of a list of them.

use regex::RegexBuilder;
use serde_json::json;

use super::{ScoreInput, Scored, Scorer, read, text};

/// Whether the answer passes one expected value, and whether case counts.
type Test = fn(&str, &str, bool) -> Result<bool, String>;

/// Each `mode` by name.
const MODES: [(&str, Test); 4] = [
    ("exact", |answer, value, case| Ok(exact(answer, value, case))),
    ("normalised", normalised),
    ("contains", |answer, value, case| Ok(contains(answer, value, case))),
    ("regex", regex),
];

/// The `match` scorer.
#[derive(Debug)]
pub struct Matching;

impl Scorer for Matching {
    fn score(&self, input: &ScoreInput<'_>) -> Scored {
        scored(input).unwrap_or_else(Scored::Error)
    }
}

fn scored(input: &ScoreInput<'_>) -> Result<Scored, String> {
    let answer = read::text(input.of)?;
    let values = read::texts(input.config, "value")?;
    let (mode, test) = mode(read::word(input.config, "mode", "exact")?)?;
    let case = read::flag(input.config, "caseSensitive", true)?;
    let mut matched = None;
    for (at, value) in values.iter().enumerate() {
        if test(&answer, value, case)? {
            matched = Some(at);
            break;
        }
    }
    let not = if matched.is_some() { "" } else { " not" };
    let reason = format!("the answer does{not} match {} (`mode: {mode}`)", read::quoted(&values));
    Ok(Scored::binary(matched.is_some(), reason, json!({"mode": mode, "matched": matched})))
}

fn mode(word: &str) -> Result<(&'static str, Test), String> {
    MODES.into_iter().find(|(name, _)| *name == word).ok_or_else(|| {
        let names: Vec<&str> = MODES.iter().map(|(name, _)| *name).collect();
        format!("`mode` is `{word}`; it takes {}", names.join(", "))
    })
}

fn folded(text: &str, case: bool) -> String {
    if case { text.to_owned() } else { text.to_lowercase() }
}

fn exact(answer: &str, value: &str, case: bool) -> bool {
    folded(answer, case) == folded(value, case)
}

/// `SQuAD` normalisation folds case itself, so `caseSensitive` does not apply.
fn normalised(answer: &str, value: &str, _case: bool) -> Result<bool, String> {
    Ok(text::normalised(answer)? == text::normalised(value)?)
}

fn contains(answer: &str, value: &str, case: bool) -> bool {
    folded(answer, case).contains(&folded(value, case))
}

/// A pattern rendered at run time; Rust's `regex` runs in linear time, as `$regex` does.
fn regex(answer: &str, value: &str, case: bool) -> Result<bool, String> {
    let pattern = RegexBuilder::new(value)
        .case_insensitive(!case)
        .build()
        .map_err(|error| format!("`value` is not a valid regex: {error}"))?;
    Ok(pattern.is_match(answer))
}

#[cfg(test)]
#[path = "matching_tests.rs"]
mod tests;
