//! A rubric's `output` (D1239): `passFail`, `labels` with a score each, or a whole-number `scale`.

use vc_model::{RubricLabel, RubricOutput};

use super::{Problems, UNKNOWN, words};
use crate::{Node, ScalarKind};

/// Reads one kind of output from its map.
type Reader = fn(&Node, &mut Problems) -> Option<RubricOutput>;

/// One `kind` of output.
struct Kind {
    /// The word `kind:` takes.
    word: &'static str,
    /// The keys its map has.
    keys: &'static [&'static str],
    /// Its reader.
    read: Reader,
}

/// Each `kind` of output.
const KINDS: [Kind; 3] = [
    Kind { word: "passFail", keys: &["kind"], read: pass_fail },
    Kind { word: "labels", keys: &["kind", "labels"], read: labels },
    Kind { word: "scale", keys: &["kind", "min", "max"], read: scale },
];

/// A `passFail` output's verdicts.
const PASS_FAIL: [&str; 2] = ["pass", "fail"];

/// The most whole numbers a scale may have.
const MAX_STEPS: i64 = 11;

/// The output `node` describes.
pub(super) fn read(node: &Node, problems: &mut Problems) -> Option<RubricOutput> {
    let kind = node.get("kind").and_then(Node::as_str);
    let Some(found) = KINDS.iter().find(|candidate| Some(candidate.word) == kind) else {
        problems.at(node.get("kind").map_or(node.span, |at| at.span), "the output has no known `kind`", &kinds_help());
        return None;
    };
    problems.keys(node, found.keys, "this output");
    (found.read)(node, problems)
}

/// Whether `word` is a verdict `output` gives (`unknown` aside).
pub(super) fn allows(output: &RubricOutput, word: &str) -> bool {
    match output {
        RubricOutput::PassFail => PASS_FAIL.contains(&word),
        RubricOutput::Labels { labels } => labels.iter().any(|label| label.word == word),
        RubricOutput::Scale { min, max } => word.parse::<i64>().is_ok_and(|n| (*min..=*max).contains(&n)),
    }
}

/// What the verdicts of `output` are.
pub(super) fn verdicts_help(output: &RubricOutput) -> String {
    match output {
        RubricOutput::PassFail => format!("a `passFail` rubric's verdicts are {}", words(&PASS_FAIL)),
        RubricOutput::Labels { labels } => {
            let all: Vec<&str> = labels.iter().map(|label| label.word.as_str()).collect();
            format!("this rubric's verdicts are {}", words(&all))
        }
        RubricOutput::Scale { min, max } => format!("this rubric's verdicts are the whole numbers from {min} to {max}"),
    }
}

fn kinds_help() -> String {
    let all = KINDS.map(|kind| kind.word);
    format!("write `kind:` as one of {}", words(&all))
}

#[expect(clippy::unnecessary_wraps, reason = "every output kind has the `Reader` signature")]
const fn pass_fail(_: &Node, _: &mut Problems) -> Option<RubricOutput> {
    Some(RubricOutput::PassFail)
}

/// `labels`: two or more distinct lower-case words, each scored from 0 to 1.
#[expect(clippy::unnecessary_wraps, reason = "every output kind has the `Reader` signature")]
fn labels(node: &Node, problems: &mut Problems) -> Option<RubricOutput> {
    let items = node.get("labels").map(|at| problems.list(at, "labels")).unwrap_or_default();
    if items.len() < 2 {
        problems.at(
            node.span,
            "a `labels` output lists two or more labels",
            "write `labels: [{word: good, score: 1}, {word: bad, score: 0}]`",
        );
    }
    let mut labels: Vec<RubricLabel> = Vec::new();
    for item in items {
        let Some(label) = label(item, problems) else { continue };
        if labels.iter().any(|seen| seen.word == label.word) {
            problems.at(
                item.span,
                format!("the label `{}` is listed twice", label.word),
                "give each label its own word",
            );
        }
        labels.push(label);
    }
    Some(RubricOutput::Labels { labels })
}

/// One label: a lower-case word that is not `unknown`, and a score from 0 to 1.
fn label(item: &Node, problems: &mut Problems) -> Option<RubricLabel> {
    problems.keys(item, &["word", "score"], "a label");
    let word = item.get("word").and_then(Node::as_str).filter(|word| is_word(word) && *word != UNKNOWN);
    let score = item.get("score").and_then(number).filter(|score| (0.0..=1.0).contains(score));
    if word.is_none() {
        let help = "write a lower-case word of letters, digits and `-`; `unknown` is every rubric's already";
        problems.at(
            item.get("word").map_or(item.span, |at| at.span),
            "a label's `word` is not a lower-case word",
            help,
        );
    }
    if score.is_none() {
        problems.at(
            item.get("score").map_or(item.span, |at| at.span),
            "a label's `score` is not a number from 0 to 1",
            "write `score: 0.5`",
        );
    }
    Some(RubricLabel { word: word?.to_owned(), score: score? })
}

/// `scale`: whole numbers from `min` to `max`, at most [`MAX_STEPS`] of them.
fn scale(node: &Node, problems: &mut Problems) -> Option<RubricOutput> {
    let (min, max) = (node.get("min").and_then(whole), node.get("max").and_then(whole));
    let fits = matches!((min, max), (Some(min), Some(max)) if min < max && max - min < MAX_STEPS);
    if !fits {
        let help = format!(
            "write `min` and `max` as whole numbers, `min` below `max`, at most {MAX_STEPS} steps: `{{kind: scale, min: 1, max: 5}}`"
        );
        problems.at(node.span, "the scale's `min` and `max` do not make a scale", &help);
        return None;
    }
    Some(RubricOutput::Scale { min: min?, max: max? })
}

fn is_word(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn number(node: &Node) -> Option<f64> {
    node.as_scalar().filter(|scalar| matches!(scalar.kind, ScalarKind::Int | ScalarKind::Float))?.text.parse().ok()
}

fn whole(node: &Node) -> Option<i64> {
    node.as_scalar().filter(|scalar| scalar.kind == ScalarKind::Int)?.text.parse().ok()
}
