use vc_diagnostics::{Code, Diagnostic};
use vc_model::{Baseline, CiLevel, Reducer, SummaryMetric};

use crate::testing::feed;

/// An `ai` api, `ask`, whose body reads `${var.model}`, and a plain api, `plain`.
const APIS: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n    ai: {format: openai-chat}\n    body: {model: '${var.model}', messages: [{role: user, content: q}]}\n  - id: plain\n    path: /plain\n";

/// Two rows with a question, a topic and a human verdict.
const ROWS: &str = "    examples:\n      - {q: a, topic: billing, human: pass, source: s1}\n      - {q: b, topic: shipping, human: fail, source: s1}\n";

/// The `cites` score, which gates.
const SCORES: &str =
    "    expect:\n      scores:\n        cites: {scorer: match, mode: contains, value: x, threshold: 1}\n";

/// A test file of one test, `answers`, calling `ask` with `more` keys and `summary` under it.
fn tests(more: &str, summary: &str) -> String {
    format!(
        "tests:\n  - id: answers\n    call: feed#ask\n    vars: {{model: o3}}\n{more}{SCORES}    summary:\n{summary}"
    )
}

fn found(more: &str, summary: &str) -> Vec<Diagnostic> {
    feed(APIS, &tests(more, summary)).diagnostics.iter().cloned().collect()
}

fn codes(more: &str, summary: &str) -> Vec<(Code, String)> {
    found(more, summary).into_iter().map(|found| (found.code, found.message)).collect()
}

fn one(more: &str, summary: &str) -> Diagnostic {
    let found = found(more, summary);
    let [diagnostic] = found.as_slice() else { panic!("{found:#?}") };
    diagnostic.clone()
}

fn fixed(text: &str, diagnostic: &Diagnostic) -> String {
    let fix = diagnostic.fixes.first().unwrap_or_else(|| panic!("no fix: {diagnostic:?}"));
    let mut text = text.to_owned();
    for edit in fix.edits.iter().rev() {
        text.replace_range(edit.range.clone(), &edit.new_text);
    }
    text
}

#[test]
fn a_full_summary_compiles_into_its_entries_gates_and_settings() {
    let summary = "      cluster: source\n      scores:\n        cites:\n          passRate: {$gte: 90%}\n          ci: 95\n          passAll: {$gte: 70%}\n          k: 3\n          groupBy: topic\n          gap: {$lte: 0.1}\n          labels: human\n          tpr: {$gte: 80%}\n          distribution: {reference: {pass: 0.5, fail: 0.5}, distance: {$lte: 0.2}}\n      overall:\n        mean: {$gte: 0.8}\n      cost: {$lt: 2}\n      p95: {$lt: 1500ms}\n";
    let compiled = feed(APIS, &tests(&format!("{ROWS}    repeat: 3\n"), summary));
    assert_eq!(compiled.diagnostics.iter().count(), 0, "{:?}", compiled.diagnostics);
    let program = compiled.program.unwrap();
    let test = program.tests.values().next().unwrap();
    let summary = test.summary.as_deref().unwrap();
    let entry = &summary.scores["cites"];
    let gates: Vec<Reducer> = entry.gates.keys().copied().collect();
    assert_eq!(gates, [Reducer::PassRate, Reducer::PassAll, Reducer::Gap, Reducer::Tpr, Reducer::Distance]);
    assert_eq!((entry.ci, entry.k), (Some(CiLevel::Ci95), Some(3)));
    assert_eq!((entry.group_by.as_deref(), entry.labels.as_deref()), (Some("topic"), Some("human")));
    assert_eq!(entry.distribution.as_ref().unwrap().reference.len(), 2);
    assert_eq!(summary.metrics.keys().copied().collect::<Vec<_>>(), [SummaryMetric::Cost, SummaryMetric::P95]);
    assert_eq!(summary.cluster.as_deref(), Some("source"));
    assert!(summary.overall.as_ref().unwrap().gates.contains_key(&Reducer::Mean));
    assert!(test.matrix.is_none());
}

#[test]
fn a_whole_number_pass_k_measures_with_that_k() {
    let compiled = feed(APIS, &tests("    repeat: 3\n", "      scores:\n        cites: {passAny: 3}\n"));
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let entry = &program.tests.values().next().unwrap().summary.as_deref().unwrap().scores["cites"];
    assert_eq!((entry.measured.as_slice(), entry.k), ([Reducer::PassAny].as_slice(), Some(3)));
    assert!(entry.gates.is_empty());
}

#[test]
fn a_matrix_builds_its_cells_and_implies_a_measured_summary() {
    let text = "tests:\n  - id: answers\n    call: feed#ask\n    matrix:\n      model: [o3, gpt-6]\n      temperature: [0, 0.5]\n    examples: [{q: a}]\n";
    let compiled = feed(APIS, text);
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let answers = program.tests.values().next().unwrap();
    let matrix = answers.matrix.as_ref().unwrap();
    assert_eq!(matrix.cells(), 4);
    assert_eq!(matrix.label(1).as_deref(), Some("model=o3 · temperature=0.5"));
    let summary = answers.summary.as_deref().unwrap();
    assert!(summary.scores.is_empty() && summary.metrics.is_empty(), "D1317");
}

#[test]
fn a_baseline_names_a_cell_or_a_test() {
    let matrix = "    matrix: {model: [o3, gpt-6]}\n";
    let text = tests(&format!("{ROWS}{matrix}"), "      baseline: {cell: {model: o3}}\n");
    let cell = feed(APIS, &text.replace("    vars: {model: o3}\n", ""));
    let program = cell.program.unwrap_or_else(|| panic!("{:?}", cell.diagnostics));
    let baseline = program.tests.values().next().unwrap().summary.as_deref().unwrap().baseline.clone();
    assert!(matches!(baseline, Some(Baseline::Cell(values)) if values["model"] == "o3"));
    let other = format!("  - id: answersAgain\n    call: feed#ask\n    vars: {{model: o3}}\n{ROWS}");
    let text = format!("{}{other}", tests(ROWS, "      baseline: {test: answersAgain}\n"));
    let compiled = feed(APIS, &text);
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let again = program.tests.keys().copied().find(|id| program.str(id.sym()) == Some("feed.live#answersAgain"));
    let named = program.tests.values().find_map(|test| test.summary.as_deref()?.baseline_test());
    assert_eq!(named, again);
}

#[test]
fn a_label_that_is_no_score_is_v2222_with_the_closest_one() {
    let summary = "      scores:\n        cite:\n          passRate: {$gte: 90%}\n";
    let found = one("", summary);
    assert_eq!((found.code, found.message.as_str()), (Code::V2222, "`cite` is no `expect.scores` label of this test"));
    assert!(fixed(&tests("", summary), &found).contains("        cites:\n"));
}

#[test]
fn a_label_from_the_api_or_a_step_counts() {
    let apis = APIS.replace("  - id: plain", "    expect: {scores: {onApi: {scorer: match, value: x}}}\n  - id: plain");
    let steps = "tests:\n  - id: answers\n    steps:\n      - call: feed#ask\n        vars: {model: o3}\n        expect: {scores: {onStep: {scorer: match, value: x}}}\n    summary:\n      scores:\n        onApi: {}\n        onStep: {}\n";
    let compiled = feed(&apis, steps);
    assert_eq!(compiled.diagnostics.iter().count(), 0, "{:?}", compiled.diagnostics);
}

#[test]
fn values_out_of_range_are_v2222() {
    let ci = codes(ROWS, "      scores:\n        cites: {passRate: {$gte: 90%}, ci: 85}\n");
    assert_eq!(ci, [(Code::V2222, "`ci: 85` is no level a summary reports".to_owned())]);
    let sum = codes(ROWS, "      scores:\n        cites: {distribution: {reference: {pass: 0.5, fail: 0.4}}}\n");
    assert_eq!(sum, [(Code::V2222, "the reference shares sum to 0.9, not 1".to_owned())]);
    let pass_k = codes("    repeat: 3\n", "      scores:\n        cites: {passAll: {$gte: 70%}, ci: 95}\n");
    assert_eq!(pass_k[0].0, Code::V2222);
    assert!(pass_k[0].1.starts_with("`ci` on pass@k needs `examples`"), "{pass_k:?}");
}

#[test]
fn a_k_above_repeat_is_v2222_and_the_fix_raises_repeat() {
    let found = one(&format!("{ROWS}    repeat: 2\n"), "      scores:\n        cites: {passAll: {$gte: 70%}, k: 3}\n");
    assert_eq!(
        (found.code, found.message.as_str()),
        (Code::V2222, "`k: 3` needs 3 samples per row, and the test takes 2")
    );
    let text = tests(&format!("{ROWS}    repeat: 2\n"), "      scores:\n        cites: {passAll: {$gte: 70%}, k: 3}\n");
    assert!(fixed(&text, &found).contains("    repeat: 3\n"));
}

#[test]
fn overall_takes_its_own_keys_and_pass_rate_needs_a_gating_score() {
    let stray = codes("", "      overall: {gap: {$lte: 0.1}}\n");
    assert_eq!(stray[0], (Code::V2213, "`gap` does not apply to `overall`".to_owned()));
    let ungated = tests("", "      overall: {passRate: {$gte: 90%}}\n").replace(", threshold: 1", "");
    let found: Vec<Code> = feed(APIS, &ungated).diagnostics.iter().map(|found| found.code).collect();
    assert_eq!(found, [Code::V2222]);
}

#[test]
fn a_k_other_than_its_siblings_is_v2214() {
    let found = codes("    repeat: 4\n", "      scores:\n        cites: {k: 4, passAll: 3}\n");
    assert_eq!(found, [(Code::V2214, "`passAll` sets a k other than its sibling's".to_owned())]);
}

#[test]
fn keys_without_what_they_need_are_v2211() {
    let needs = |summary: &str| codes(ROWS, summary);
    assert_eq!(
        needs("      scores:\n        cites: {gap: {$lte: 0.1}}\n"),
        [(Code::V2211, "`gap` needs `groupBy`".to_owned())]
    );
    assert_eq!(
        needs("      scores:\n        cites: {tpr: {$gte: 80%}}\n"),
        [(Code::V2211, "`tpr` needs `labels`".to_owned())]
    );
    assert_eq!(
        needs("      scores:\n        cites: {diff: {$gte: -0.05}}\n"),
        [(Code::V2211, "`diff` needs `summary.baseline`".to_owned())]
    );
    let rowless = codes("", "      cluster: source\n      scores:\n        cites: {groupBy: topic}\n");
    let rowless: Vec<&str> = rowless.iter().map(|(_, message)| message.as_str()).collect();
    assert_eq!(rowless, ["`groupBy` needs `examples`", "`cluster` needs `examples`"]);
}

#[test]
fn a_column_the_rows_lack_is_v2103() {
    let found = one(ROWS, "      scores:\n        cites: {groupBy: topik}\n");
    assert_eq!(
        (found.code, found.message.as_str()),
        (Code::V2103, "`groupBy: topik` names no column of this test's examples")
    );
    assert!(
        fixed(&tests(ROWS, "      scores:\n        cites: {groupBy: topik}\n"), &found).contains("{groupBy: topic}")
    );
}

#[test]
fn a_metric_no_call_can_give_is_v2213() {
    let text = tests("", "      cost: {$lt: 2}\n      firstTokenP95: {$lt: 800ms}\n      p95: {$lt: 1s}\n")
        .replace("call: feed#ask", "call: feed#plain");
    let found: Vec<(Code, String)> =
        feed(APIS, &text).diagnostics.iter().map(|f| (f.code, f.message.clone())).collect();
    let messages: Vec<&str> = found.iter().filter(|(code, _)| *code == Code::V2213).map(|(_, m)| m.as_str()).collect();
    assert_eq!(
        messages,
        [
            "`cost` has no value here: the test calls no api with an `ai` block",
            "`firstTokenP95` has no value here: the test calls no `sse` api with an `ai` block"
        ]
    );
}

#[test]
fn a_template_in_a_summary_is_v2302() {
    let found = codes("", "      scores:\n        cites: {passRate: {$gte: '${var.min}'}}\n");
    assert!(found.iter().any(|(code, message)| *code == Code::V2302 && message.contains("literal")), "{found:?}");
}

#[test]
fn a_gate_is_an_ordering_matcher_in_its_unit() {
    let bare = codes("", "      scores:\n        cites: {mean: 0.8}\n");
    assert_eq!(bare, [(Code::V2306, "`mean` is a bare value: a threshold is a matcher".to_owned())]);
    let equals = codes("", "      scores:\n        cites: {passRate: {$eq: 100%}}\n");
    assert_eq!(equals[0].0, Code::V2306);
    let unit = codes("", "      cost: {$lt: 2usd}\n");
    assert_eq!(unit, [(Code::V2301, "`cost` is an amount in USD: `2usd` has a unit".to_owned())]);
    let plain = codes("", "      scores:\n        cites: {mean: {$gte: 80%}}\n");
    assert_eq!(plain, [(Code::V2301, "`mean` is a plain number: `80%` has a unit".to_owned())]);
}

#[test]
fn reducers_that_need_repeated_samples_warn_on_one_sample_per_row() {
    let pass_all = codes(ROWS, "      scores:\n        cites: {passAll: {$gte: 70%}}\n");
    assert_eq!(
        pass_all,
        [(Code::V4026, "`passAll` needs repeated samples, and the test takes one per row".to_owned())]
    );
    let entropy = codes(ROWS, "      scores:\n        cites: {entropy: {$gte: 0.5}}\n");
    assert_eq!(entropy[0].0, Code::V4026);
    assert_eq!(codes(ROWS, "      scores:\n        cites: {entropy: {$gte: 0.5}, groupBy: topic}\n"), []);
    let repeated = codes(&format!("{ROWS}    repeat: 5\n"), "      scores:\n        cites: {passAll: {$gte: 70%}}\n");
    assert_eq!(repeated, []);
}

#[test]
fn group_by_a_tag_namespace_takes_each_row_s_tags_and_worst_group_needs_group_by() {
    let summary = "      scores:\n        cites:\n          groupBy: tag:nist600\n          worstGroup: {$gte: 0.9}\n";
    let program = feed(APIS, &tests(ROWS, summary)).program.unwrap();
    let test = program.tests.values().next().unwrap();
    let entry = &test.summary.as_ref().unwrap().scores["cites"];
    assert_eq!(entry.group_by.as_deref(), Some("tag:nist600"));
    assert!(entry.gates.contains_key(&Reducer::WorstGroup), "{:?}", entry.gates);
    let malformed = one(ROWS, "      scores:\n        cites: {groupBy: 'tag:NIST 600'}\n");
    assert_eq!(
        (malformed.code, malformed.message.as_str()),
        (Code::V2222, "`groupBy: tag:NIST 600` names no tag namespace")
    );
    assert_eq!(
        codes(ROWS, "      scores:\n        cites: {worstGroup: {$gte: 0.9}}\n"),
        [(Code::V2211, "`worstGroup` needs `groupBy`".to_owned())]
    );
    let rowless = codes("", "      scores:\n        cites: {groupBy: 'tag:owasp'}\n");
    assert_eq!(rowless, [(Code::V2211, "`groupBy` needs `examples`".to_owned())]);
}
