//! `shuffleChoices` (D1457, D1458): a multiple-choice question's options in a fixed order keyed
//! by their content, not by `--seed`, so a row gets the same order on every machine, at any
//! concurrency and in every matrix cell.

use serde_json::{Map, Value};

use crate::pipe_fns::PipeArgs;
use crate::render::to_text;
use crate::select::preview;
use crate::splitmix::{SPLITMIX_GAMMA, SplitMix, fnv1a};

/// The letters choices are shown under, one per choice.
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// How the choices are put in order: the n-th fixed shuffle (0 keeps them as written) or a
/// cyclic shift.
#[derive(Clone, Copy)]
enum Arrange {
    Shuffle(u64),
    Rotate(i64),
}

/// `shuffleChoices`: `{choices, answer?, order?, rotate?}` → `{choices, letters, text, answer,
/// answerIndex, order, seed}`, where `order[p]` is the original index of the choice now at `p`.
pub fn shuffle_choices(value: &Value, _: &PipeArgs<'_>) -> Result<Value, String> {
    let map = value.as_object().ok_or_else(|| "it takes a map with `choices`".to_owned())?;
    let choices = choices(map)?;
    let arrange = arrange(map)?;
    let answer = map.get("answer").map(|answer| answer_index(answer, choices)).transpose()?;
    let key = fnv1a(&Value::Array(choices.clone()).to_string());
    let (order, seed) = permutation(choices.len(), key, arrange);
    Ok(Value::Object(shown(choices, answer, (&order, seed))))
}

/// The written choices: 2 to 26 texts or numbers.
fn choices(map: &Map<String, Value>) -> Result<&Vec<Value>, String> {
    let choices = map.get("choices").and_then(Value::as_array).ok_or_else(|| "`choices` must be a list".to_owned())?;
    if !(2..=LETTERS.len()).contains(&choices.len()) {
        return Err(format!("it takes 2 to 26 choices, not {}", choices.len()));
    }
    if choices.iter().any(|choice| !(choice.is_string() || choice.is_number())) {
        return Err("each choice must be text or a number".to_owned());
    }
    Ok(choices)
}

/// `order` (default 1) or `rotate`, never both.
fn arrange(map: &Map<String, Value>) -> Result<Arrange, String> {
    match (map.get("order"), map.get("rotate")) {
        (Some(_), Some(_)) => Err("write `order` or `rotate`, not both".to_owned()),
        (_, Some(rotate)) => {
            rotate.as_i64().map(Arrange::Rotate).ok_or_else(|| "`rotate` must be a whole number".to_owned())
        }
        (order, None) => order
            .map_or(Some(1), Value::as_u64)
            .map(Arrange::Shuffle)
            .ok_or_else(|| "`order` must be a whole number ≥ 0".to_owned()),
    }
}

/// The original index `answer` names: a choice's own value first, then a letter, then a 0-based
/// index.
fn answer_index(answer: &Value, choices: &[Value]) -> Result<usize, String> {
    if let Some(at) = choices.iter().position(|choice| choice == answer) {
        return Ok(at);
    }
    let letter = answer.as_str().filter(|text| text.len() == 1).and_then(|text| LETTERS.find(text));
    let index = letter.or_else(|| answer.as_u64().and_then(|index| usize::try_from(index).ok()));
    index.filter(|at| *at < choices.len()).ok_or_else(|| format!("`answer` {} names no choice", preview(answer)))
}

/// The original index at each position, and the seed: the content key, mixed with the shuffle's
/// number when there is one.
fn permutation(count: usize, key: u64, arrange: Arrange) -> (Vec<usize>, u64) {
    let mut order: Vec<usize> = (0..count).collect();
    match arrange {
        Arrange::Rotate(by) => {
            let count = i64::try_from(count).unwrap_or(1);
            order.rotate_left(usize::try_from(by.rem_euclid(count)).unwrap_or(0));
            (order, key)
        }
        Arrange::Shuffle(0) => (order, key),
        Arrange::Shuffle(nth) => {
            let seed = key ^ nth.wrapping_mul(SPLITMIX_GAMMA);
            let mut stream = SplitMix::new(seed);
            for last in (1..order.len()).rev() {
                order.swap(last, stream.below(last + 1).min(last));
            }
            (order, seed)
        }
    }
}

/// The pipe's output map, from the order and its seed.
fn shown(choices: &[Value], answer: Option<usize>, (order, seed): (&[usize], u64)) -> Map<String, Value> {
    let placed: Vec<Value> = order.iter().filter_map(|at| choices.get(*at).cloned()).collect();
    let letters: Vec<String> = LETTERS.chars().take(order.len()).map(String::from).collect();
    let lines: Vec<String> =
        letters.iter().zip(&placed).map(|(letter, choice)| format!("{letter}. {}", to_text(choice))).collect();
    let mut map = Map::new();
    map.insert("choices".to_owned(), Value::Array(placed));
    map.insert("text".to_owned(), Value::String(lines.join("\n")));
    if let Some(at) = answer.and_then(|answer| order.iter().position(|original| *original == answer)) {
        map.insert("answer".to_owned(), letters.get(at).cloned().map_or(Value::Null, Value::String));
        map.insert("answerIndex".to_owned(), Value::from(at));
    }
    map.insert("letters".to_owned(), letters.into_iter().map(Value::String).collect());
    map.insert("order".to_owned(), order.iter().map(|at| Value::from(*at)).collect());
    map.insert("seed".to_owned(), Value::String(format!("{seed:016x}")));
    map
}
