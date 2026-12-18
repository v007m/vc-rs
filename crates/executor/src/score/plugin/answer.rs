//! A scorer plugin's `scorer/score` answer as a score (D1403, D1411): `{score?, verdict?, reason?,
//! categories?, raw?, cost?}`, where 1 is good. A `score` from 0 to 1 is the score whatever a
//! `pass` or `fail` beside it says, since the threshold in force decides; `pass` or `fail` alone
//! is 1 or 0; `unknown` holds and `error` fails, a score beside them or not. The reason is cut to 1000 characters and ends
//! ` (plugin <id>)`; the raw block is `{"plugin": {id, version, scorer, categories, verdict, raw,
//! cost, ms, cached}}`, the plugin's own `raw` cut to a note past 64 KiB. Anything else is not a
//! score: `error`, with V5157 in the reason.

use serde_json::{Map, Value, json};
use vc_model::Verdict;

use crate::score::model::cut;
use crate::score::{Scored, read};

/// The most categories an answer gives, and the longest each may be.
const MOST_CATEGORIES: usize = 64;

/// The longest `raw` kept, as JSON text; a longer one is kept as a note of its size.
const RAW_BYTES: usize = 64 * 1024;

/// The verdicts a plugin may answer.
const VERDICTS: [Verdict; 4] = [Verdict::Pass, Verdict::Fail, Verdict::Unknown, Verdict::Error];

/// Who answered, and how long it took.
#[derive(Clone, Copy, Debug)]
pub struct Answerer<'a> {
    /// The plugin's ID.
    pub plugin: &'a str,
    /// The plugin's version.
    pub version: &'a str,
    /// The scorer asked.
    pub scorer: &'a str,
    /// How long the answer took, in milliseconds.
    pub ms: u64,
}

/// An answer, read.
struct Answer {
    score: Option<f64>,
    verdict: Option<Verdict>,
    reason: Option<String>,
    categories: Vec<String>,
    raw: Value,
    cost: Option<f64>,
}

/// The score `result` gives, and the cost it reports, to spend on the run's budget.
pub fn scored(by: &Answerer<'_>, result: &Value) -> (Scored, Option<f64>) {
    match read(result) {
        Ok(answer) => (settled(by, &answer), answer.cost),
        Err(why) => {
            let plugin = by.plugin;
            (Scored::Error(format!("V5157: plugin `{plugin}`'s `scorer/score` answer is not a score: {why}")), None)
        }
    }
}

/// What an answer read says, as a score.
fn settled(by: &Answerer<'_>, answer: &Answer) -> Scored {
    let shown = answer.score.or_else(|| answer.verdict.and_then(binary));
    let said = answer.reason.clone().unwrap_or_else(|| default_reason(shown, answer.verdict));
    let reason = format!("{} (plugin {})", cut(&said), by.plugin);
    let raw = detail(by, answer);
    match (answer.verdict, shown) {
        (Some(Verdict::Unknown), _) => Scored::Unknown { reason, raw },
        (Some(Verdict::Error), _) | (_, None) => Scored::Error(reason),
        (_, Some(score)) => Scored::Value { score, reason, raw },
    }
}

/// 1 for `pass`, 0 for `fail`.
fn binary(verdict: Verdict) -> Option<f64> {
    [(Verdict::Pass, 1.0), (Verdict::Fail, 0.0)].into_iter().find(|(word, _)| *word == verdict).map(|(_, score)| score)
}

/// The reason of an answer that gives none.
fn default_reason(score: Option<f64>, verdict: Option<Verdict>) -> String {
    let honoured = verdict.filter(|verdict| matches!(verdict, Verdict::Unknown | Verdict::Error));
    let scored = || score.map(|score| format!("scored {score:.2}")).unwrap_or_default();
    honoured.map_or_else(scored, |verdict| verdict.key().to_owned())
}

/// The raw block a plugin score keeps.
fn detail(by: &Answerer<'_>, answer: &Answer) -> Value {
    json!({"plugin": {
        "id": by.plugin,
        "version": by.version,
        "scorer": by.scorer,
        "categories": answer.categories,
        "verdict": answer.verdict.map(Verdict::key),
        "raw": answer.raw,
        "cost": answer.cost,
        "ms": by.ms,
        "cached": false,
    }})
}

/// `result` read field by field.
fn read(result: &Value) -> Result<Answer, String> {
    let object = result.as_object().ok_or_else(|| format!("it is {}, not an object", read::kind(result)))?;
    let answer = Answer {
        score: number(object, &SCORE)?,
        verdict: verdict(object)?,
        reason: text(object)?,
        categories: categories(object)?,
        raw: kept(object.get("raw").cloned().unwrap_or(Value::Null)),
        cost: number(object, &COST)?,
    };
    if answer.score.is_none() && answer.verdict.is_none() {
        return Err("it has neither `score` nor `verdict`".to_owned());
    }
    Ok(answer)
}

/// A number an answer may give: its key, which values fit, and what it must be, in words.
struct Bound {
    key: &'static str,
    fits: fn(f64) -> bool,
    rule: &'static str,
}

const SCORE: Bound = Bound { key: "score", fits: |score| (0.0..=1.0).contains(&score), rule: "a number from 0 to 1" };
const COST: Bound = Bound { key: "cost", fits: |cost| cost >= 0.0, rule: "a number of at least 0" };

/// The number at `bound`'s key, when the answer gives one that fits.
fn number(object: &Map<String, Value>, bound: &Bound) -> Result<Option<f64>, String> {
    let Bound { key, fits, rule } = bound;
    let Some(value) = object.get(*key).filter(|value| !value.is_null()) else { return Ok(None) };
    let read = value.as_f64().filter(|number| number.is_finite() && fits(*number));
    read.map(Some).ok_or_else(|| format!("`{key}` is {value}, not {rule}"))
}

/// The answer's `verdict`, when it gives one.
fn verdict(object: &Map<String, Value>) -> Result<Option<Verdict>, String> {
    let Some(value) = object.get("verdict").filter(|value| !value.is_null()) else { return Ok(None) };
    let word = value.as_str().and_then(|word| VERDICTS.into_iter().find(|verdict| verdict.key() == word));
    word.map(Some).ok_or_else(|| format!("`verdict` is {value}, not `pass`, `fail`, `unknown` or `error`"))
}

/// The answer's `reason`, when it gives one.
fn text(object: &Map<String, Value>) -> Result<Option<String>, String> {
    let Some(value) = object.get("reason").filter(|value| !value.is_null()) else { return Ok(None) };
    value.as_str().map(|reason| Some(reason.to_owned())).ok_or_else(|| format!("`reason` is {value}, not text"))
}

/// The answer's `categories`: at most 64 texts of at most 64 characters each.
fn categories(object: &Map<String, Value>) -> Result<Vec<String>, String> {
    let Some(value) = object.get("categories").filter(|value| !value.is_null()) else { return Ok(Vec::new()) };
    let wrong = || {
        format!("`categories` is not a list of at most {MOST_CATEGORIES} texts of at most {MOST_CATEGORIES} characters")
    };
    let items = value.as_array().filter(|items| items.len() <= MOST_CATEGORIES).ok_or_else(wrong)?;
    let short = |item: &Value| item.as_str().filter(|text| text.chars().count() <= MOST_CATEGORIES).map(str::to_owned);
    items.iter().map(|item| short(item).ok_or_else(wrong)).collect()
}

/// `raw`, or a note of its size when its JSON text is over [`RAW_BYTES`].
fn kept(raw: Value) -> Value {
    let bytes = raw.to_string().len();
    if bytes > RAW_BYTES { json!({"truncated": true, "bytes": bytes}) } else { raw }
}

#[cfg(test)]
#[path = "answer_tests.rs"]
mod tests;
