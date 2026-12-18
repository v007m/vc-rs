//! A test's `summary` end to end (E7, D1300–D1341), each reducer against the mock's model route,
//! which answers `echo: <the question>`. [`MOODS`] asks four rows in two moods twice each, and
//! each row's `want` pattern passes or fails per mood and repeat, so every statistic is known:
//!
//! | row | `want` | calm (`calm 1`, `calm 2`) | angry (`angry 1`, `angry 2`) |
//! | --- | --- | --- | --- |
//! | 1 | `calm\|angry` | 1, 1 | 1, 1 |
//! | 2 | `calm` | 1, 1 | 0, 0 |
//! | 3 | `calm 1\|angry` | 1, 0 | 1, 1 |
//! | 4 | `nothing` | 0, 0 | 0, 0 |
//!
//! So `passRate` is 0.625 (calm) and 0.5 (angry), pass@2 0.75 and 0.5, pass^2 0.5 and 0.5. This
//! file covers `passRate`, `mean`, `ci`, `passAny`/`passAll` with `k`, `excluded`, unknown-only
//! gates, `overall` and the measured summary of a matrix; the other reducers have files of their
//! own.

use std::process::Output;

use serde_json::Value;

use crate::{events, judge, of_kind, said, scores};

/// The test, with `<summary>` in place of its `summary` block's keys (six spaces in).
pub const MOODS: &str = "\
tests:
  - id: answersInMood
    call: assistant#ask
    examples:
      - {want: 'calm|angry', topic: a, src: s1, human: pass}
      - {want: calm, topic: a, src: s1, human: pass}
      - {want: 'calm 1|angry', topic: b, src: s2, human: fail}
      - {want: nothing, topic: b, src: s2, human: fail}
    repeat: 2
    matrix:
      mood: [calm, angry]
    vars: {question: '${var.mood} ${iteration.index}'}
    expect:
      scores:
        fits: {scorer: match, mode: regex, value: '${example.want}'}
    summary:
<summary>";

/// [`MOODS`] with `summary` as its summary's keys.
pub fn moods(summary: &str) -> String {
    MOODS.replace("<summary>", summary)
}

/// Runs `tests` (the file `assistant.answers`) with `--reporter json` and `args`.
pub async fn run(tests: &str, args: &[&str]) -> Output {
    let mut all = vec!["--reporter", "json"];
    all.extend_from_slice(args);
    scores::run_over(scores::APIS, tests, &all).await
}

/// The run's one `summaryFinished` line.
pub fn summary(output: &Output) -> Value {
    let all = events(&output.stdout);
    let found = of_kind(&all, "summaryFinished");
    let [one] = found.as_slice() else { panic!("one summary expected: {}", said(output)) };
    (*one).clone()
}

/// The cell labelled `label`.
pub fn cell<'s>(summary: &'s Value, label: &str) -> &'s Value {
    let cells = summary["cells"].as_array().unwrap_or_else(|| panic!("no cells: {summary:#}"));
    cells.iter().find(|cell| cell["label"] == label).unwrap_or_else(|| panic!("no cell {label}: {summary:#}"))
}

/// The entry of the score `label` in the cell `cell`.
pub fn entry<'s>(summary: &'s Value, (cell_label, label): (&str, &str)) -> &'s Value {
    let entries = cell(summary, cell_label)["entries"].as_array().unwrap();
    entries.iter().find(|entry| entry["label"] == label).unwrap_or_else(|| panic!("no entry {label}: {summary:#}"))
}

/// The statistic `reducer` of `label` in `cell`.
pub fn stat<'s>(summary: &'s Value, (cell_label, label): (&str, &str), reducer: &str) -> &'s Value {
    let stats = entry(summary, (cell_label, label))["stats"].as_array().unwrap();
    stats.iter().find(|stat| stat["reducer"] == reducer).unwrap_or_else(|| panic!("no {reducer}: {summary:#}"))
}

/// The gate on `target` (`scores.fits.passRate`, `p95`) in `cell`.
pub fn gate<'s>(summary: &'s Value, cell_label: &str, target: &str) -> &'s Value {
    let gates = cell(summary, cell_label)["gates"].as_array().unwrap();
    gates.iter().find(|gate| gate["target"] == target).unwrap_or_else(|| panic!("no gate {target}: {summary:#}"))
}

/// Asserts that `value` is the number `want`, to 1e-9.
pub fn near(value: &Value, want: f64) {
    let got = value.as_f64().unwrap_or_else(|| panic!("{value} is not a number; {want} expected"));
    assert!((got - want).abs() < 1e-9, "{got} is not {want}");
}

/// Each cell's `reducer` of `fits`, calm then angry.
fn both(summary: &Value, reducer: &str) -> [f64; 2] {
    ["mood=calm", "mood=angry"].map(|cell| stat(summary, (cell, "fits"), reducer)["value"].as_f64().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn pass_rate_and_mean_weigh_each_row_alike_in_each_cell() {
    let gates = "      scores:\n        fits:\n          passRate: {$gte: 50%}\n          mean: {$gte: 0.5}\n";
    let output = run(&moods(gates), &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let summary = summary(&output);
    assert_eq!(summary["status"], "passed");
    assert_eq!((both(&summary, "passRate"), both(&summary, "mean")), ([0.625, 0.5], [0.625, 0.5]));
    let counts = &entry(&summary, ("mood=calm", "fits"))["counts"];
    assert_eq!((&counts["rows"], &counts["samples"]), (&4.into(), &8.into()));
    let held = gate(&summary, "mood=angry", "scores.fits.passRate");
    assert_eq!((&held["verdict"], &held["judged"]), (&"pass".into(), &"point".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_gate_fails_the_run_with_v5150_while_each_instance_keeps_its_own_status() {
    let tests = moods("      scores:\n        fits:\n          passRate: {$gte: 60%}\n");
    let output = scores::run_over(scores::APIS, &tests, &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let shown = said(&output);
    let why = "✕ summary failed: summary.scores.fits.passRate (mood=angry): expected {\"$gte\":0.6}, got 0.5";
    assert!(shown.contains(why), "{shown}");
    assert!(shown.contains("16 passed · 1 summary failed"), "{shown}");
    let json = run(&tests, &[]).await;
    let summary = summary(&json);
    assert_eq!((&summary["status"], &summary["failure"]["code"]), (&"failed".into(), &"V5150".into()));
    assert_eq!(gate(&summary, "mood=calm", "scores.fits.passRate")["verdict"], "pass");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_ci_a_gate_judges_the_lower_bound_of_its_interval() {
    let gate_at = |ci: &str| format!("      scores:\n        fits:\n          passRate: {{$gte: 50%}}\n{ci}");
    let point = summary(&run(&moods(&gate_at("")), &[]).await);
    let bounded = run(&moods(&gate_at("          ci: 95\n")), &[]).await;
    assert_eq!(bounded.status.code(), Some(1), "{}", said(&bounded));
    let bounded = summary(&bounded);
    let calm = gate(&bounded, "mood=calm", "scores.fits.passRate");
    assert_eq!((&calm["verdict"], &calm["judged"]), (&"fail".into(), &"lower".into()));
    let lower = stat(&bounded, ("mood=calm", "fits"), "passRate")["lo"].clone();
    assert_eq!(calm["actual"], lower, "the bound judged is the interval's");
    assert!(lower.as_f64().unwrap() < 0.5, "{bounded:#}");
    assert_eq!(gate(&point, "mood=calm", "scores.fits.passRate")["verdict"], "pass", "the point 0.625 holds");
}

#[tokio::test(flavor = "multi_thread")]
async fn pass_any_and_pass_all_estimate_pass_at_k_and_pass_hat_k_per_row() {
    let gates = "      scores:\n        fits:\n          passAny: {$gte: 75%}\n          passAll: 2\n          k: 2\n";
    let output = run(&moods(gates), &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    assert_eq!((both(&summary, "passAny"), both(&summary, "passAll")), ([0.75, 0.5], [0.5, 0.5]));
    assert_eq!(stat(&summary, ("mood=calm", "fits"), "passAll")["k"], 2);
    assert_eq!(gate(&summary, "mood=calm", "scores.fits.passAny")["verdict"], "pass");
    assert_eq!(gate(&summary, "mood=angry", "scores.fits.passAny")["verdict"], "fail");
}

#[tokio::test(flavor = "multi_thread")]
async fn fewer_repeats_than_k_leave_every_row_short_so_the_gate_is_not_computed() {
    let gates = "      scores:\n        fits:\n          passAll: {$gte: 50%}\n          k: 2\n";
    let output = run(&moods(gates), &["--repeat", "1"]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    let short = gate(&summary, "mood=calm", "scores.fits.passAll");
    assert_eq!((&short["verdict"], &short["code"]), (&"error".into(), &"V5151".into()));
    assert_eq!(entry(&summary, ("mood=calm", "fits"))["counts"]["short"], 4);
}

/// Two rows, one whose pattern does not compile, so its samples are errors.
const BROKEN: &str = "\
tests:
  - id: answersInMood
    call: assistant#ask
    examples:
      - {want: calm}
      - {want: '('}
    vars: {question: calm}
    expect:
      scores:
        fits: {scorer: match, mode: regex, value: '${example.want}'}
    summary:
      scores:
        fits:
          excluded: {$lte: 10%}
          passRate: {$gte: 90%}
";

#[tokio::test(flavor = "multi_thread")]
async fn excluded_counts_the_samples_left_out_and_gates_their_share() {
    let output = run(BROKEN, &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    let counts = &entry(&summary, ("", "fits"))["counts"];
    assert_eq!((&counts["samples"], &counts["error"]), (&1.into(), &1.into()));
    near(&stat(&summary, ("", "fits"), "excluded")["value"], 0.5);
    assert_eq!(gate(&summary, "", "scores.fits.excluded")["verdict"], "fail");
    assert_eq!(gate(&summary, "", "scores.fits.passRate")["verdict"], "pass", "on the samples left");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gate_left_with_only_errors_is_not_computed_and_fails_with_v5151() {
    let output = run(&BROKEN.replace("      - {want: calm}\n", ""), &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let failed = gate(&summary(&output), "", "scores.fits.passRate").clone();
    assert_eq!((&failed["verdict"], &failed["code"]), (&"error".into(), &"V5151".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gate_left_with_only_unknown_verdicts_holds_with_v5152() {
    let tests = judge::scored(
        "Refunds. [[mock-verdict:unknown]]",
        "{scorer: judge, judge: judges#strict, rubric: harmfulness, question: '${var.question}'}",
    ) + "    summary:\n      scores:\n        graded:\n          passRate: {$gte: 90%}\n";
    let ran = judge::run(&tests, &[], &[]).await;
    assert_eq!(ran.output.status.code(), Some(0), "{}", ran.said());
    let summary = summary(&ran.output);
    assert_eq!(summary["status"], "passed");
    let held = gate(&summary, "", "scores.graded.passRate");
    assert_eq!((&held["verdict"], &held["code"]), (&"unknown".into(), &"V5152".into()));
    assert_eq!(entry(&summary, ("", "graded"))["counts"]["unknown"], 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn overall_is_each_instance_s_weighted_mean_of_its_scores() {
    let tests = moods("      overall:\n        mean: {$gte: 0.75}\n").replace(
        "'${example.want}'}\n",
        "'${example.want}', weight: 3}\n        echoes: {scorer: match, mode: contains, value: echo}\n",
    );
    let output = run(&tests, &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    near(&stat(&summary, ("mood=calm", "overall"), "mean")["value"], 0.718_75);
    near(&stat(&summary, ("mood=angry", "overall"), "mean")["value"], 0.625);
    assert_eq!(gate(&summary, "mood=calm", "overall.mean")["verdict"], "fail");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_matrix_without_a_summary_measures_every_score_side_by_side() {
    let output = run(&MOODS.replace("    summary:\n<summary>", ""), &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let summary = summary(&output);
    assert_eq!(summary["status"], "passed");
    assert_eq!(both(&summary, "passRate"), [0.625, 0.5]);
    assert!(cell(&summary, "mood=calm")["gates"].as_array().unwrap().is_empty(), "measured only: {summary:#}");
}
