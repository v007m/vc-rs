use serde_json::Number;
use vc_diagnostics::Code;
use vc_model::{CheckKind, Matcher, Part, Path, Program, ScoreSpec, ScorerName, Segment, TemplateValue};

use crate::testing::feed;

/// The `ask` api, an `ai` one unless `ai` is empty, with two scores.
fn apis(ai: &str) -> String {
    format!(
        "\
baseUrl: ${{var.apiUrl}}
apis:
  - id: ask
    method: POST
    path: /chat
{ai}    expect:
      scores:
        citesPolicy:
          scorer: match
          mode: contains
          value: refund
          threshold: 1
        closeToReference:
          scorer: similarity
          of: ${{response.body.answer}}
          value: Refunds take 30 days.
"
    )
}

const AI: &str = "    ai: {format: openai-chat}\n";

/// A test calling `ask` that writes `scores` after `replace`, when that is not empty.
fn tests(replace: &str) -> String {
    format!(
        "\
tests:
  - id: citesRefundPolicy
    call: feed#ask
    vars: {{policyId: R-30}}
    expect:
{replace}      scores:
        citesPolicy:
          scorer: match
          value: ${{var.policyId}}
          threshold: 0.5
          weight: 2
        usesOrderTool:
          scorer: toolCalls
          expected:
            - name: lookupOrder
              args: {{orderId: [A1]}}
          allowExtra: true
"
    )
}

/// Each score the test's call checks, by label, from the compiled `apis` and `tests`.
fn scores(apis: &str, tests: &str) -> Vec<(String, ScoreSpec)> {
    let compiled = feed(apis, tests);
    let program: &Program = compiled.program.as_deref().unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let action = program.actions.iter().find(|action| !action.expect.checks.is_empty()).unwrap();
    let score = |check: &vc_model::Check| match (&check.target, &check.matcher) {
        (Some(Path { segments }), Matcher::Score(spec)) => match segments.as_slice() {
            [Segment::Key(label)] => Some((label.clone(), (**spec).clone())),
            _ => None,
        },
        _ => None,
    };
    let kinds = action.expect.checks.iter().filter(|check| check.kind == CheckKind::Score);
    kinds.map(|check| score(check).unwrap()).collect()
}

fn labels(found: &[(String, ScoreSpec)]) -> Vec<&str> {
    found.iter().map(|(label, _)| label.as_str()).collect()
}

/// The `response` field a template value reads, when it is one whole reference.
fn reads(value: &TemplateValue) -> Option<String> {
    let TemplateValue::String(template) = value else { return None };
    let [Part::Ref(reference)] = template.parts.as_slice() else { return None };
    let names = reference.path.segments.iter().map(|segment| match segment {
        Segment::Key(name) => name.clone(),
        Segment::Index(_) | Segment::All => String::new(),
    });
    Some(format!("{:?}.{}", reference.ns, names.collect::<Vec<_>>().join(".")))
}

#[test]
fn a_test_s_label_replaces_the_api_s_and_other_labels_are_added() {
    let found = scores(&apis(AI), &tests(""));
    assert_eq!(
        labels(&found),
        ["citesPolicy", "closeToReference", "usesOrderTool"],
        "D858 order: in place, then added"
    );
    let (_, cites) = &found[0];
    assert_eq!((cites.threshold.clone(), cites.weight.clone()), (Number::from_f64(0.5), Number::from(2)));
    assert!(!cites.config.contains_key("mode"), "the test's entry replaces the api's whole, `mode` and all");
    assert_eq!(reads(&cites.config["value"]), Some("Var.policyId".to_owned()));
    assert!(cites.gates());
}

#[test]
fn replace_drops_the_api_s_scores() {
    let found = scores(&apis(AI), &tests("      replace: true\n"));
    assert_eq!(labels(&found), ["citesPolicy", "usesOrderTool"]);
}

#[test]
fn of_defaults_to_the_answer_s_text_or_tool_calls_and_a_written_one_is_kept() {
    let found = scores(&apis(AI), &tests(""));
    let of: Vec<_> = found.iter().map(|(_, spec)| reads(&spec.of)).collect();
    let want = ["Response.ai.text", "Response.body.answer", "Response.ai.toolCalls"].map(|read| Some(read.to_owned()));
    assert_eq!(of, want);
    assert_eq!(found[2].1.scorer, ScorerName::ToolCalls);
}

#[test]
fn an_entry_keeps_its_scorer_s_keys_with_their_types_and_without_a_threshold_is_measured_only() {
    let found = scores(&apis(AI), &tests(""));
    let (_, close) = &found[1];
    assert_eq!(
        (close.scorer, close.threshold.clone(), close.weight.clone()),
        (ScorerName::Similarity, None, Number::from(1))
    );
    assert!(!close.gates(), "D1151: no threshold, so measured only");
    let (_, calls) = &found[2];
    assert_eq!(calls.config.keys().collect::<Vec<_>>(), ["expected", "allowExtra"]);
    assert_eq!(calls.config["allowExtra"], TemplateValue::Bool(true));
    let TemplateValue::List(expected) = &calls.config["expected"] else { panic!("{:?}", calls.config["expected"]) };
    assert!(matches!(&expected[..], [TemplateValue::Map(call)] if call.contains_key("args")), "{expected:?}");
}

#[test]
fn an_api_without_ai_compiles_scores_whose_of_is_written() {
    let api = apis("").replace(
        "          mode: contains\n          value: refund\n",
        "          of: ${response.body.text}\n          value: refund\n",
    );
    let found = scores(&api, "tests:\n  - id: asks\n    call: feed#ask\n");
    assert_eq!(labels(&found), ["citesPolicy", "closeToReference"]);
    assert_eq!(reads(&found[0].1.of), Some("Response.body.text".to_owned()));
}

#[test]
fn a_misspelt_key_in_an_entry_is_unknown_with_the_right_one_suggested() {
    let api = apis(AI).replace("          threshold: 1\n", "          treshold: 1\n");
    let compiled = feed(&api, "tests: []\n");
    let found: Vec<_> = compiled.diagnostics.iter().map(|found| (found.code, found.message.clone())).collect();
    assert_eq!(found, [(Code::V1004, "unknown key `treshold` in an `expect.scores` entry".to_owned())]);
    let fixed = compiled.diagnostics.iter().flat_map(|found| &found.fixes).flat_map(|fix| &fix.edits);
    assert_eq!(fixed.map(|edit| edit.new_text.as_str()).collect::<Vec<_>>(), ["threshold"]);
}

#[test]
fn a_scorer_the_compiler_does_not_know_is_not_a_value_of_scorer() {
    let api = apis(AI).replace("scorer: similarity", "scorer: bleu");
    let compiled = feed(&api, "tests: []\n");
    let codes: Vec<_> = compiled.diagnostics.iter().map(|found| found.code).collect();
    assert_eq!(codes, [Code::V2302]);
}
