//! `choice` (D1206): the option a multiple-choice answer picks, read as Inspect's `choice` and
//! simple-evals' `ANSWER_PATTERN_MULTICHOICE` read it.

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{ScoreInput, Scored, Scorer, read};

/// The options when the entry lists none.
const DEFAULT: [&str; 4] = ["A", "B", "C", "D"];

/// The most options an entry may list: one per letter.
const MOST: usize = 26;

/// One way an option is found: its name, the pattern around the options, and whether the last
/// hit counts rather than the first.
type Rule = (&'static str, fn(&str) -> String, bool);

/// An option found: the rule's name and the option as the entry writes it.
type Found<'o> = (&'static str, &'o str);

/// Where an option is found, in order, the first that finds one winning.
const RULES: [Rule; 3] = [("answer", answer, false), ("line", line, false), ("last", last, true)];

/// The `choice` scorer.
#[derive(Debug)]
pub struct Choice;

impl Scorer for Choice {
    fn score(&self, input: &ScoreInput<'_>) -> Scored {
        scored(input).unwrap_or_else(Scored::Error)
    }
}

fn scored(input: &ScoreInput<'_>) -> Result<Scored, String> {
    let answer = read::text(input.of)?;
    let options = options(input.config)?;
    let values = read::texts(input.config, "value")?;
    let [value] = values.as_slice() else { return Err("`value` names one option".to_owned()) };
    let expected = option(&options, value).ok_or_else(|| format!("`value` {value:?} is not one of the options"))?;
    let Some((pattern, extracted)) = extracted(&answer, &options)? else {
        let raw = json!({"extracted": null, "pattern": null});
        return Ok(Scored::binary(false, "no option found".to_owned(), raw));
    };
    let picked = extracted == expected;
    let not = if picked { "" } else { " not" };
    let reason = format!("the answer does{not} pick option {expected}");
    Ok(Scored::binary(picked, reason, json!({"extracted": extracted, "pattern": pattern})))
}

/// The entry's `options`, or A to D.
fn options(config: &Map<String, Value>) -> Result<Vec<String>, String> {
    if !config.contains_key("options") {
        return Ok(DEFAULT.map(str::to_owned).to_vec());
    }
    let options = read::texts(config, "options")?;
    if options.len() > MOST {
        return Err(format!("`options` lists {}; at most {MOST}", options.len()));
    }
    Ok(options)
}

/// The option `text` names, ignoring case, as the entry writes it.
fn option<'o>(options: &'o [String], text: &str) -> Option<&'o str> {
    let text = text.to_lowercase();
    options.iter().find(|option| option.to_lowercase() == text).map(String::as_str)
}

/// The rule that found an option in `answer`, and the option.
fn extracted<'o>(answer: &str, options: &'o [String]) -> Result<Option<Found<'o>>, String> {
    let alternatives: Vec<String> = options.iter().map(|option| regex::escape(option)).collect();
    let alternatives = alternatives.join("|");
    for (name, pattern, last) in RULES {
        let pattern = Regex::new(&pattern(&alternatives)).map_err(|error| error.to_string())?;
        let mut found = pattern.captures_iter(answer).filter_map(|hit| hit.get(1));
        let hit = if last { found.last() } else { found.next() };
        if let Some(option) = hit.and_then(|hit| option(options, hit.as_str())) {
            return Ok(Some((name, option)));
        }
    }
    Ok(None)
}

/// `Answer: B`, `the answer is (B)`, any case.
fn answer(options: &str) -> String {
    format!(r"(?i)answer\s*(?:is|:)\s*:?\s*\(?({options})\b")
}

/// A line that is only the option: `B`, `(B)`, `B.` or `B)`, any case.
fn line(options: &str) -> String {
    format!(r"(?im)^\s*\(?({options})[).]?\s*$")
}

/// The option standing alone as a word, as written: case counts here, so the article `a` is not
/// option `A`.
fn last(options: &str) -> String {
    format!(r"\b({options})\b")
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
