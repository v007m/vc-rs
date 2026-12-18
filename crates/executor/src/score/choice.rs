//! `choice` (D1206): the option a multiple-choice answer picks, read as Inspect's `choice` and
//! simple-evals' `ANSWER_PATTERN_MULTICHOICE` read it.

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{ScoreInput, Scored, Scorer, read};

/// The options when the entry lists none and has no `order`.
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
    let order = order(input.config)?;
    let options = options(input.config, order.as_ref().map(Vec::len))?;
    if let Some(order) = &order {
        permutation(order, options.len())?;
    }
    let values = read::texts(input.config, "value")?;
    let [value] = values.as_slice() else { return Err("`value` names one option".to_owned()) };
    let expected = option(&options, value).ok_or_else(|| format!("`value` {value:?} is not one of the options"))?;
    let Some((pattern, extracted)) = extracted(&answer, &options)? else {
        let raw = json!({"extracted": null, "pattern": null, "category": null});
        return Ok(Scored::binary(false, "no option found".to_owned(), raw));
    };
    let original = written_as(&options, order.as_deref(), extracted);
    let picked = original == expected;
    let not = if picked { "" } else { " not" };
    let reason = format!("the answer does{not} pick option {expected}");
    let mut raw = Map::from_iter([
        ("extracted".to_owned(), json!(extracted)),
        ("pattern".to_owned(), json!(pattern)),
        ("category".to_owned(), json!(original)),
    ]);
    if order.is_some() {
        raw.insert("original".to_owned(), json!(original));
    }
    Ok(Scored::binary(picked, reason, Value::Object(raw)))
}

/// The entry's `order` (D1459): the original index of the option shown at each position, as
/// `shuffleChoices` gives it.
fn order(config: &Map<String, Value>) -> Result<Option<Vec<usize>>, String> {
    let Some(order) = config.get("order") else { return Ok(None) };
    let whole = |at: &Value| at.as_u64().and_then(|at| usize::try_from(at).ok());
    let order = order.as_array().and_then(|order| order.iter().map(whole).collect::<Option<Vec<usize>>>());
    order.map(Some).ok_or_else(|| "`order` must be a list of whole numbers".to_owned())
}

/// An error unless `order` holds each position below `count` once.
fn permutation(order: &[usize], count: usize) -> Result<(), String> {
    let mut sorted = order.to_vec();
    sorted.sort_unstable();
    if sorted.into_iter().eq(0..count) {
        return Ok(());
    }
    Err(format!("`order` {order:?} is not an order of the {count} options"))
}

/// The option `extracted` is as the entry writes it: the one shown at its position, mapped back
/// through `order` when there is one.
fn written_as<'o>(options: &'o [String], order: Option<&[usize]>, extracted: &'o str) -> &'o str {
    let Some(order) = order else { return extracted };
    let shown = options.iter().position(|option| option == extracted);
    let original = shown.and_then(|at| order.get(at)).and_then(|at| options.get(*at));
    original.map_or(extracted, String::as_str)
}

/// The entry's `options`; else the first `count` letters with an `order`, else A to D.
fn options(config: &Map<String, Value>, count: Option<usize>) -> Result<Vec<String>, String> {
    if !config.contains_key("options") {
        let count = count.unwrap_or(DEFAULT.len());
        if count > MOST {
            return Err(format!("`order` lists {count}; at most {MOST}"));
        }
        return Ok(('A'..='Z').take(count).map(String::from).collect());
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

/// `Answer: B`, `the answer is (B)`, any case, the option closed by `)`, `.`, `:` or the line's
/// end, so the article in `the answer is a judgement call` is no option.
fn answer(options: &str) -> String {
    format!(r"(?im)answer\s*(?:is|:)\s*:?\s*\(?({options})(?:[).:]|[ \t\r]*$)")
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
