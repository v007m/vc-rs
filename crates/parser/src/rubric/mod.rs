//! Rubric files (D1236–D1239): `rubrics/<name>.yaml` and the presets, read into a [`Rubric`].
//! A rubric is data, not a template: `${…}` in it is kept as written. Every problem is a V2220
//! error at the part that is wrong, so a project rubric and a preset are read the same way.

mod output;
mod presets;

use std::collections::BTreeMap;

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{Rubric, RubricExample, RubricId, RubricInput, RubricOutput, SourceSpan};

use crate::{Node, Value};

pub use presets::{preset, preset_ids, presets};

/// The keys a rubric file may have, in the order the docs list them.
pub const RUBRIC_KEYS: [&str; 7] = ["name", "needs", "output", "system", "criteria", "steps", "examples"];

/// The keys a rubric must have.
const REQUIRED: [&str; 3] = ["output", "system", "criteria"];

/// An example's keys besides the inputs it gives.
const EXAMPLE_KEYS: [&str; 2] = ["verdict", "critique"];

/// The verdict any judge may give, which no rubric may define (D1239).
const UNKNOWN: &str = "unknown";

/// The rubric `node` holds, read as the rubric `id`; `preset` says whether it ships in the
/// binary.
///
/// # Errors
///
/// Every V2220 problem found: a key the format does not have, a missing or ill-typed value, an
/// unknown input or output kind, a label score outside 0 to 1, a scale that is empty or longer
/// than 11 steps, or an example whose inputs or verdict do not fit the rubric.
pub fn read_rubric(node: &Node, id: RubricId, preset: bool) -> Result<Rubric, Vec<Diagnostic>> {
    let mut problems = Problems::default();
    if !matches!(node.value, Value::Map(_)) {
        problems.at(node.span, format!("a rubric is a map, not {}", node.kind_name()), &keys_help());
        return Err(problems.0);
    }
    problems.keys(node, &RUBRIC_KEYS, "a rubric");
    problems.required(node, &REQUIRED);
    let needs = needs(node.get("needs"), &mut problems);
    let output = node.get("output").and_then(|at| output::read(at, &mut problems));
    let steps = node.get("steps").map(|at| texts(at, &mut problems)).unwrap_or_default();
    let examples = node.get("examples").map(|at| examples(at, (&needs, output.as_ref()), &mut problems));
    let (system, criteria) = (problems.text(node, "system"), problems.text(node, "criteria"));
    let name = node.get("name").and_then(|at| problems.text_of(at, "`name`"));
    match (output, system, criteria, problems.0.is_empty()) {
        (Some(output), Some(system), Some(criteria), true) => {
            let examples = examples.unwrap_or_default();
            Ok(Rubric { id, name, needs, output, system, criteria, steps, examples, preset })
        }
        _ => Err(problems.0),
    }
}

/// `needs`: the inputs read, in [`RubricInput::ALL`] order, `answer` always among them.
fn needs(node: Option<&Node>, problems: &mut Problems) -> Vec<RubricInput> {
    let mut needs = vec![RubricInput::Answer];
    for item in node.map(|at| problems.list(at, "needs")).unwrap_or_default() {
        match item.as_str().and_then(RubricInput::from_key) {
            Some(input) => needs.push(input),
            None => problems.at(item.span, "`needs` lists an input rubrics do not have", &inputs_help()),
        }
    }
    needs.sort_unstable();
    needs.dedup();
    needs
}

/// `examples`: graded few-shot examples, each giving only inputs the rubric needs and a verdict
/// its output allows.
fn examples(
    node: &Node,
    (needs, output): (&[RubricInput], Option<&RubricOutput>),
    problems: &mut Problems,
) -> Vec<RubricExample> {
    let mut found = Vec::new();
    for item in problems.list(node, "examples") {
        let given = example_inputs(item, needs, problems);
        let verdict = item.get("verdict").and_then(|at| problems.verdict(at, output));
        let critique = item.get("critique").and_then(|at| problems.text_of(at, "`critique`"));
        if item.get("verdict").is_none() {
            problems.at(
                item.span,
                "an example has no `verdict`",
                "give the verdict the judge should reach: `verdict: pass`",
            );
        }
        if let (Some(inputs), Some(verdict)) = (given, verdict) {
            found.push(RubricExample { inputs, verdict, critique });
        }
    }
    found
}

/// An example's inputs: each key one of `needs`, besides `verdict` and `critique`.
fn example_inputs(
    item: &Node,
    needs: &[RubricInput],
    problems: &mut Problems,
) -> Option<BTreeMap<RubricInput, String>> {
    if !matches!(item.value, Value::Map(_)) {
        problems.at(
            item.span,
            format!("an example is a map, not {}", item.kind_name()),
            "write its inputs, `verdict` and `critique`",
        );
        return None;
    }
    let mut inputs = BTreeMap::new();
    for entry in item.entries().iter().filter(|entry| !EXAMPLE_KEYS.contains(&entry.key.as_str())) {
        match RubricInput::from_key(&entry.key).filter(|input| needs.contains(input)) {
            Some(input) => {
                inputs.extend(problems.text_of(&entry.value, &format!("`{}`", entry.key)).map(|text| (input, text)));
            }
            None => problems.at(
                entry.key_span,
                format!("an example gives `{}`, which the rubric does not need", entry.key),
                &example_help(needs),
            ),
        }
    }
    Some(inputs)
}

/// Lists texts, each written as plain text.
fn texts(node: &Node, problems: &mut Problems) -> Vec<String> {
    problems.list(node, "steps").iter().filter_map(|item| problems.text_of(item, "a step")).collect()
}

/// The V2220 problems found while reading.
#[derive(Default)]
struct Problems(Vec<Diagnostic>);

impl Problems {
    fn at(&mut self, span: SourceSpan, message: impl Into<String>, help: &str) {
        self.0.push(Diagnostic::new(Code::V2220, span, message).label("here").help(help));
    }

    /// One problem per key of `node` that `allowed` does not hold.
    fn keys(&mut self, node: &Node, allowed: &[&str], what: &str) {
        for entry in node.entries().iter().filter(|entry| !allowed.contains(&entry.key.as_str())) {
            let help = format!("its keys are {}", words(allowed));
            self.at(entry.key_span, format!("unknown key `{}` in {what}", entry.key), &help);
        }
    }

    fn required(&mut self, node: &Node, required: &[&str]) {
        for key in required.iter().filter(|key| node.get(key).is_none()) {
            self.at(node.span, format!("the rubric has no `{key}`"), &keys_help());
        }
    }

    /// The items of `node`, or none and a problem when it is not a list.
    fn list<'n>(&mut self, node: &'n Node, key: &str) -> &'n [Node] {
        if !matches!(node.value, Value::Seq(_)) {
            self.at(
                node.span,
                format!("`{key}` is a list, not {}", node.kind_name()),
                "write one item per line, each after `- `",
            );
        }
        node.items()
    }

    fn text(&mut self, node: &Node, key: &str) -> Option<String> {
        node.get(key).and_then(|at| self.text_of(at, &format!("`{key}`")))
    }

    /// `node` as text that is not blank, or none and a problem.
    fn text_of(&mut self, node: &Node, what: &str) -> Option<String> {
        let text = node.as_str().filter(|text| !text.trim().is_empty());
        if text.is_none() {
            self.at(
                node.span,
                format!("{what} is text that is not blank"),
                "quote it when it looks like a number or `true`",
            );
        }
        text.map(str::to_owned)
    }

    /// An example's verdict, when the output allows it.
    fn verdict(&mut self, node: &Node, output: Option<&RubricOutput>) -> Option<String> {
        let Some(word) = node.as_scalar().map(|scalar| scalar.text.clone()) else {
            self.at(
                node.span,
                format!("a verdict is one word, not {}", node.kind_name()),
                "write the verdict: `verdict: pass`",
            );
            return None;
        };
        let Some(output) = output else { return Some(word) };
        if word == UNKNOWN || output::allows(output, &word) {
            return Some(word);
        }
        self.at(
            node.span,
            format!("`{word}` is not a verdict the rubric's output gives"),
            &output::verdicts_help(output),
        );
        None
    }
}

/// `words` as Markdown code, joined with commas and a final `and`.
fn words(words: &[&str]) -> String {
    let quoted: Vec<String> = words.iter().map(|word| format!("`{word}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

fn keys_help() -> String {
    format!("a rubric has {}; `output`, `system` and `criteria` are required", words(&RUBRIC_KEYS))
}

fn inputs_help() -> String {
    let inputs = RubricInput::ALL.map(RubricInput::key);
    format!("the inputs are {}", words(&inputs))
}

fn example_help(needs: &[RubricInput]) -> String {
    let needed: Vec<&str> = needs.iter().map(|input| input.key()).collect();
    format!(
        "an example gives {} (what `needs` lists), `verdict` and `critique`; add the input to `needs` to use it",
        words(&needed)
    )
}

#[cfg(test)]
mod tests;
