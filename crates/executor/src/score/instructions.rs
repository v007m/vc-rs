//! `IFEval`'s verifiable instructions (D1203), one check each: whether an answer follows one and
//! what was measured. A check reads the entry's value for its key and never quotes the answer.

use regex::Regex;
use serde_json::{Map, Value, json};

use super::read;

/// Whether an answer follows an instruction, and what was measured: a count, the entry's texts at
/// fault, or null.
pub type Followed = (bool, Value);

/// One instruction's check of an answer, given the entry's keys and the instruction's key.
pub type Check = fn(&Map<String, Value>, &str, &str) -> Result<Followed, String>;

/// Each instruction by its key, in the order a score lists them.
pub const INSTRUCTIONS: [(&str, Check); 11] = [
    ("words", words),
    ("sentences", sentences),
    ("paragraphs", paragraphs),
    ("includes", includes),
    ("excludes", excludes),
    ("json", json_format),
    ("bullets", bullets),
    ("startsWith", starts_with),
    ("endsWith", ends_with),
    ("case", case),
    ("noCommas", no_commas),
];

/// The words before a full stop that does not end a sentence, lowercased.
const ABBREVIATIONS: [&str; 10] = ["mr", "mrs", "ms", "dr", "st", "jr", "sr", "prof", "e.g", "i.e"];

/// The fences `IFEval` strips from a JSON answer.
const FENCES: [&str; 4] = ["```json", "```Json", "```JSON", "```"];

/// How a `case` reads the answer: it is in that case when this leaves it as it is.
type Cased = fn(&str) -> String;

/// A count's fewest and most, either left open.
type Bounds = (Option<usize>, Option<usize>);

/// Each `case` by name.
const CASES: [(&str, Cased); 2] = [("lower", str::to_lowercase), ("upper", str::to_uppercase)];

/// `IFEval`'s `number_words`: each run of word characters is a word.
fn words(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    within(config, key, pattern(r"\w+")?.find_iter(answer).count())
}

/// `IFEval`'s `number_sentences`: a sentence ends at `.`, `!` or `?` before a space or the end,
/// unless the word before it is an abbreviation or an initial.
fn sentences(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    let ends = pattern(r#"[.!?]+["')\]]*(?:\s+|$)"#)?;
    let (mut count, mut start) = (0, 0);
    for end in ends.find_iter(answer) {
        if abbreviated(&answer[start..end.start()]) {
            continue;
        }
        count += usize::from(worded(&answer[start..end.end()]));
        start = end.end();
    }
    within(config, key, count + usize::from(worded(&answer[start..])))
}

/// Whether `before`, the text up to a full stop, ends in an abbreviation or an initial.
fn abbreviated(before: &str) -> bool {
    let last = before.split_whitespace().next_back().unwrap_or_default().to_lowercase();
    ABBREVIATIONS.contains(&last.as_str()) || (last.chars().count() == 1 && last.chars().all(char::is_alphabetic))
}

fn worded(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

/// `IFEval`'s `number_paragraphs`, which also splits on blank lines: the parts between `***`s and
/// blank lines that hold more than whitespace.
fn paragraphs(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    let breaks = pattern(r"\n\s*\n|\*\*\*")?;
    within(config, key, breaks.split(answer).filter(|part| !part.trim().is_empty()).count())
}

/// `IFEval`'s `number_bullet_lists`: lines starting `*` (not `**`) or `-`.
fn bullets(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    let starred = pattern(r"(?m)^\s*\*[^*].*$")?.find_iter(answer).count();
    within(config, key, starred + pattern(r"(?m)^\s*-.*$")?.find_iter(answer).count())
}

/// `IFEval`'s `existence`: each text appears, in any case; the measure is the texts missing.
fn includes(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    let lower = answer.to_lowercase();
    let texts = read::texts(config, key)?;
    let missing: Vec<String> = texts.into_iter().filter(|text| !lower.contains(&text.to_lowercase())).collect();
    Ok((missing.is_empty(), json!(missing)))
}

/// `IFEval`'s `forbidden_words`: no text appears as a whole word, in any case; the measure is the
/// texts found.
fn excludes(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    let lower = answer.to_lowercase();
    let texts = read::texts(config, key)?;
    let found: Vec<String> = texts.into_iter().filter(|text| whole(&lower, &text.to_lowercase())).collect();
    Ok((found.is_empty(), json!(found)))
}

/// Whether `word` appears in `text` with no word character joined to either of its word ends.
fn whole(text: &str, word: &str) -> bool {
    let (first, last) = (word.chars().next(), word.chars().next_back());
    !word.is_empty()
        && text.match_indices(word).any(|(at, _)| {
            apart(text[..at].chars().next_back(), first) && apart(text[at + word.len()..].chars().next(), last)
        })
}

/// Whether `beside` leaves `end`, a word's end, apart: both must be word characters to join.
fn apart(beside: Option<char>, end: Option<char>) -> bool {
    !(beside.is_some_and(word_character) && end.is_some_and(word_character))
}

fn word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// `IFEval`'s `json_format`: the answer, its code fence stripped, parses as JSON.
fn json_format(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    read::flag(config, key, true)?;
    let trimmed = answer.trim();
    let opened = FENCES.iter().find_map(|fence| trimmed.strip_prefix(fence)).unwrap_or(trimmed);
    let body = opened.strip_suffix("```").unwrap_or(opened).trim();
    Ok((serde_json::from_str::<Value>(body).is_ok(), Value::Null))
}

/// The answer starts with the text, both trimmed, in any case.
fn starts_with(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    let start = answer.trim().to_lowercase();
    Ok((phrases(config, key)?.iter().any(|phrase| start.starts_with(phrase)), Value::Null))
}

/// `IFEval`'s `end_checker`: the answer ends with the text, both trimmed, in any case.
fn ends_with(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    let end = answer.trim().to_lowercase();
    Ok((phrases(config, key)?.iter().any(|phrase| end.ends_with(phrase)), Value::Null))
}

fn phrases(config: &Map<String, Value>, key: &str) -> Result<Vec<String>, String> {
    Ok(read::texts(config, key)?.iter().map(|text| text.trim().to_lowercase()).collect())
}

/// `IFEval`'s `english_lowercase` and `english_capital`: the answer has a letter with a case and
/// is all in the one named.
fn case(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    let word = read::word(config, key, "")?;
    let (_, cased) = CASES.into_iter().find(|(name, _)| *name == word).ok_or_else(|| {
        let names: Vec<&str> = CASES.iter().map(|(name, _)| *name).collect();
        format!("`{key}` is `{word}`; it takes {}", names.join(", "))
    })?;
    let lettered = answer.chars().any(|character| character.is_lowercase() || character.is_uppercase());
    Ok((lettered && cased(answer) == answer, Value::Null))
}

/// `IFEval`'s `no_comma`; the measure is the commas found.
fn no_commas(config: &Map<String, Value>, key: &str, answer: &str) -> Result<Followed, String> {
    read::flag(config, key, true)?;
    let commas = answer.matches(',').count();
    Ok((commas == 0, json!(commas)))
}

/// Whether `count` is the entry's count for `key`, or within its `{min, max}`; the measure is it.
fn within(config: &Map<String, Value>, key: &str, count: usize) -> Result<Followed, String> {
    let (min, max) = bounds(config, key)?;
    let holds = min.is_none_or(|min| count >= min) && max.is_none_or(|max| count <= max);
    Ok((holds, json!(count)))
}

/// The entry's count for `key`, as its fewest and most.
fn bounds(config: &Map<String, Value>, key: &str) -> Result<Bounds, String> {
    let wrong = || format!("`{key}` is not a count or `{{min, max}}`");
    let bound = |range: &Map<String, Value>, end: &str| range.get(end).map(|end| count(end).ok_or_else(wrong));
    match config.get(key) {
        Some(Value::Object(range)) => Ok((bound(range, "min").transpose()?, bound(range, "max").transpose()?)),
        Some(value) => count(value).map(|count| (Some(count), Some(count))).ok_or_else(wrong),
        None => Err(wrong()),
    }
}

fn count(value: &Value) -> Option<usize> {
    match value {
        Value::Number(number) => number.as_u64().and_then(|number| usize::try_from(number).ok()),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn pattern(source: &str) -> Result<Regex, String> {
    Regex::new(source).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "instructions_tests.rs"]
mod tests;
