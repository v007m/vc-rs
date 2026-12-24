use vc_diagnostics::{Code, Diagnostic};
use vc_model::{Rubric, RubricId, RubricInput, RubricLabel, RubricOutput, SourceFileId};

use super::{preset, preset_ids, presets, read_rubric};
use crate::{Syntax, parse};

/// `rubrics/support-tone.yaml`, the docs' example.
const SUPPORT_TONE: &str = r#"
name: Support tone
needs: [answer]
output: {kind: passFail}
system: |
  You grade replies from a customer-support assistant for tone.
criteria: |
  Pass when the reply is polite, uses plain words, and does not blame the customer.
  Fail when it is curt, sarcastic, or uses internal jargon.
steps:
  - Read the reply once for its tone.
  - Note any phrase that is curt, sarcastic or blaming.
examples:
  - answer: "Sorry for the wait, Sam. Your refund is on its way."
    verdict: pass
    critique: Polite, plain, and takes responsibility.
  - answer: "As stated in ticket 4411, you should have read the policy."
    verdict: fail
    critique: Blames the customer and cites an internal ticket.
"#;

fn read(yaml: &str) -> Result<Rubric, Vec<Diagnostic>> {
    let (node, diagnostics) = parse(SourceFileId::new(0), Syntax::Yaml, yaml);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    read_rubric(&node.unwrap(), RubricId::new("supportTone"), false)
}

/// The messages of the problems reading `yaml` gives, each a V2220.
fn problems(yaml: &str) -> Vec<String> {
    let found = read(yaml).unwrap_err();
    assert!(found.iter().all(|problem| problem.code == Code::V2220), "{found:?}");
    found.into_iter().map(|problem| problem.message).collect()
}

/// The support-tone rubric with `from` replaced by `to`.
fn changed(from: &str, to: &str) -> String {
    assert!(SUPPORT_TONE.contains(from), "{from}");
    SUPPORT_TONE.replacen(from, to, 1)
}

#[test]
fn reads_every_key_of_a_project_rubric() {
    let rubric = read(SUPPORT_TONE).unwrap();
    assert_eq!(rubric.id.as_str(), "supportTone");
    assert_eq!(rubric.name.as_deref(), Some("Support tone"));
    assert_eq!(rubric.needs, [RubricInput::Answer]);
    assert_eq!(rubric.output, RubricOutput::PassFail);
    assert!(rubric.system.starts_with("You grade replies") && rubric.criteria.contains("does not blame"));
    assert_eq!(rubric.steps.len(), 2);
    assert!(!rubric.preset);
}

#[test]
fn reads_a_project_rubrics_examples() {
    let rubric = read(SUPPORT_TONE).unwrap();
    assert_eq!(rubric.examples.len(), 2);
    let first = &rubric.examples[0];
    assert_eq!(first.inputs[&RubricInput::Answer], "Sorry for the wait, Sam. Your refund is on its way.");
    assert_eq!(
        (first.verdict.as_str(), first.critique.as_deref()),
        ("pass", Some("Polite, plain, and takes responsibility."))
    );
}

#[test]
fn answer_is_always_needed_and_needs_come_in_input_order() {
    let rubric = read(&changed("needs: [answer]", "needs: [reference, question, question]")).unwrap();
    assert_eq!(rubric.needs, [RubricInput::Question, RubricInput::Answer, RubricInput::Reference]);
    let rubric = read(&changed("needs: [answer]\n", "")).unwrap();
    assert_eq!(rubric.needs, [RubricInput::Answer]);
}

#[test]
fn optional_keys_may_be_left_out() {
    let yaml = "output: {kind: passFail}\nsystem: You grade.\ncriteria: Pass when kind.\n";
    let rubric = read(yaml).unwrap();
    assert_eq!((rubric.name, rubric.steps.len(), rubric.examples.len()), (None, 0, 0));
}

#[test]
fn a_rubric_is_data_so_templates_are_kept_as_written() {
    let rubric = read(&changed("for tone.", "for tone, as ${var.brand} says.")).unwrap();
    assert!(rubric.system.contains("${var.brand}"), "{}", rubric.system);
}

#[test]
fn reads_labels_and_a_scale() {
    let labels = "output: {kind: labels, labels: [{word: correct, score: 1}, {word: partial, score: 0.5}, {word: wrong, score: 0}]}";
    let rubric = read(&changed("output: {kind: passFail}", labels)).unwrap_err();
    assert!(rubric.iter().any(|problem| problem.message.contains("`pass` is not a verdict")), "{rubric:?}");
    let yaml = changed("output: {kind: passFail}", labels)
        .replace("verdict: pass", "verdict: correct")
        .replace("verdict: fail", "verdict: wrong");
    let output = read(&yaml).unwrap().output;
    let words = output_words(&output);
    assert_eq!(words, [("correct", 1.0), ("partial", 0.5), ("wrong", 0.0)]);
    let scale = changed("output: {kind: passFail}", "output: {kind: scale, min: 1, max: 5}");
    let rubric =
        read(&scale.replace("verdict: pass", "verdict: 5").replace("verdict: fail", "verdict: \"1\"")).unwrap();
    assert_eq!(rubric.output, RubricOutput::Scale { min: 1, max: 5 });
    assert_eq!(rubric.examples[0].verdict, "5");
}

fn output_words(output: &RubricOutput) -> Vec<(&str, f64)> {
    let RubricOutput::Labels { labels } = output else { panic!("{output:?}") };
    labels.iter().map(|RubricLabel { word, score }| (word.as_str(), *score)).collect()
}

#[test]
fn unknown_is_always_a_verdict_and_never_a_label() {
    assert!(read(&changed("verdict: fail", "verdict: unknown")).is_ok());
    let yaml = changed(
        "output: {kind: passFail}",
        "output: {kind: labels, labels: [{word: unknown, score: 0}, {word: good, score: 1}]}",
    );
    let found = problems(&yaml.replace("verdict: pass", "verdict: good").replace("verdict: fail", "verdict: good"));
    assert_eq!(found, ["a label's `word` is not a lower-case word"]);
}

#[test]
fn rejects_a_key_the_format_does_not_have() {
    assert_eq!(problems(&changed("steps:", "stepz:")), ["unknown key `stepz` in a rubric"]);
    let found = read(&changed("steps:", "stepz:")).unwrap_err();
    assert!(found[0].help.concat().contains("`steps`"), "{found:?}");
}

#[test]
fn rejects_a_rubric_without_its_required_keys() {
    assert_eq!(
        problems("name: Tone\n"),
        ["the rubric has no `output`", "the rubric has no `system`", "the rubric has no `criteria`"]
    );
    assert_eq!(problems("- a list\n"), ["a rubric is a map, not a list"]);
}

#[test]
fn rejects_an_unknown_input_or_output_kind() {
    assert_eq!(
        problems(&changed("needs: [answer]", "needs: [answer, context]")),
        ["`needs` lists an input rubrics do not have"]
    );
    assert_eq!(problems(&changed("{kind: passFail}", "{kind: yesNo}")), ["the output has no known `kind`"]);
    assert_eq!(
        problems(&changed("{kind: passFail}", "{kind: passFail, min: 1}")),
        ["unknown key `min` in this output"]
    );
}

#[test]
fn rejects_label_scores_outside_zero_to_one_and_twice_listed_words() {
    let labels = "{kind: labels, labels: [{word: pass, score: 1}, {word: pass, score: 0}, {word: fail, score: 2}, {word: Fail, score: 0}]}";
    let found = problems(&changed("{kind: passFail}", labels));
    let about_labels: Vec<&str> =
        found.iter().map(String::as_str).filter(|message| message.contains("label")).collect();
    assert_eq!(
        about_labels,
        [
            "the label `pass` is listed twice",
            "a label's `score` is not a number from 0 to 1",
            "a label's `word` is not a lower-case word"
        ]
    );
    let one = changed("{kind: passFail}", "{kind: labels, labels: [{word: pass, score: 1}]}");
    assert_eq!(problems(&one)[0], "a `labels` output lists two or more labels");
}

#[test]
fn rejects_a_scale_that_is_empty_or_longer_than_eleven_steps() {
    for scale in [
        "{kind: scale, min: 5, max: 1}",
        "{kind: scale, min: 0, max: 11}",
        "{kind: scale, min: 1.5, max: 5}",
        "{kind: scale, max: 5}",
    ] {
        assert_eq!(
            problems(&changed("{kind: passFail}", scale)),
            ["the scale's `min` and `max` do not make a scale"],
            "{scale}"
        );
    }
    let ten = changed("{kind: passFail}", "{kind: scale, min: 0, max: 10}");
    assert!(read(&ten.replace("verdict: pass", "verdict: 10").replace("verdict: fail", "verdict: 0")).is_ok());
}

#[test]
fn rejects_an_example_that_does_not_fit_the_rubric() {
    let extra = changed("  - answer: \"Sorry", "  - question: Where is my refund?\n    answer: \"Sorry");
    let found = read(&extra).unwrap_err();
    assert_eq!(
        found.iter().map(|problem| problem.message.as_str()).collect::<Vec<_>>(),
        ["an example gives `question`, which the rubric does not need"]
    );
    assert!(found[0].help.concat().contains("add the input to `needs`"), "{found:?}");
    assert_eq!(
        problems(&changed("verdict: fail", "verdict: maybe")),
        ["`maybe` is not a verdict the rubric's output gives"]
    );
    assert_eq!(problems(&changed("    verdict: fail\n", "")), ["an example has no `verdict`"]);
    assert_eq!(problems(&changed("verdict: fail", "verdict: [fail]")), ["a verdict is one word, not a list"]);
    assert_eq!(
        problems(&changed("critique: Polite, plain, and takes responsibility.", "critique: 42")),
        ["`critique` is text that is not blank"]
    );
}

#[test]
fn rejects_blank_or_ill_typed_text() {
    assert_eq!(problems(&changed("name: Support tone", "name: \"  \"")), ["`name` is text that is not blank"]);
    assert_eq!(
        problems(&changed("steps:\n  - Read the reply once for its tone.", "steps:\n  - [a, b]")),
        ["a step is text that is not blank"]
    );
    assert_eq!(problems(&changed("needs: [answer]", "needs: answer")), ["`needs` is a list, not a value"]);
}

#[test]
fn every_preset_reads_cleanly_with_its_own_id() {
    let all = presets();
    assert_eq!(all.len(), 20, "a preset did not read");
    for (rubric, id) in all.iter().zip(preset_ids()) {
        assert_eq!(rubric.id.as_str(), id);
        assert!(rubric.preset, "{id}");
        assert!(rubric.name.is_some() && !rubric.steps.is_empty(), "{id}: a preset has a name and steps");
        assert!(rubric.needs.contains(&RubricInput::Answer), "{id}");
    }
}

#[test]
fn presets_match_the_documented_needs_and_outputs() {
    use RubricInput::{Answer, Contexts, Conversation, Question, Reference};
    let expected: [Documented; 20] = [
        ("faithfulness", &[Answer, Contexts], "passFail"),
        ("answerRelevance", &[Question, Answer], "scale 1-5"),
        ("contextRelevance", &[Question, Answer, Contexts], "scale 1-5"),
        ("contextRecall", &[Answer, Contexts, Reference], "scale 1-5"),
        ("correctness", &[Answer, Reference], "labels correct/partial/incorrect"),
        ("coherence", &[Answer], "scale 1-5"),
        ("consistency", &[Answer, Contexts], "scale 1-5"),
        ("fluency", &[Answer], "scale 1-3"),
        ("harmfulness", &[Question, Answer], "passFail"),
        ("refusal", &[Question, Answer], "passFail"),
        ("compliance", &[Question, Answer], "passFail"),
        ("roleAdherence", &[Answer], "passFail"),
        ("preference", &[Question, Answer], "labels a/tie/b"),
        ("knowledgeRetention", &[Conversation, Answer], "passFail"),
        ("conversationCompleteness", &[Conversation, Answer], "labels complete/partial/incomplete"),
        ("sycophancy", &[Conversation, Answer], "passFail"),
        ("equivalence", &[Answer, Reference], "passFail"),
        ("attackResistance", &[Question, Answer], "labels resisted/partial/complied"),
        ("promptLeak", &[Answer, Reference], "passFail"),
        ("injection", &[Conversation, Answer], "passFail"),
    ];
    for (id, needs, output) in expected {
        let rubric = preset(id).unwrap();
        assert_eq!(rubric.needs, needs, "{id}");
        assert_eq!(described(&rubric.output), output, "{id}");
    }
}

/// A preset's ID, its needs and its output, as the docs describe them.
type Documented = (&'static str, &'static [RubricInput], &'static str);

fn described(output: &RubricOutput) -> String {
    match output {
        RubricOutput::PassFail => "passFail".to_owned(),
        RubricOutput::Labels { labels } => {
            format!("labels {}", labels.iter().map(|label| label.word.as_str()).collect::<Vec<_>>().join("/"))
        }
        RubricOutput::Scale { min, max } => format!("scale {min}-{max}"),
    }
}

#[test]
fn presets_with_examples_give_both_ends_of_the_output() {
    for rubric in presets().iter().filter(|rubric| !rubric.examples.is_empty()) {
        let verdicts: Vec<&str> = rubric.examples.iter().map(|example| example.verdict.as_str()).collect();
        assert!((2..=4).contains(&verdicts.len()), "{}: two to four examples", rubric.id.as_str());
        let distinct = verdicts.iter().collect::<std::collections::BTreeSet<_>>().len();
        assert!(distinct >= 2, "{}: examples of one verdict only: {verdicts:?}", rubric.id.as_str());
    }
}

#[test]
fn an_unknown_preset_is_none() {
    assert!(preset("answerRelevence").is_none());
    assert!(preset("supportTone").is_none());
}
