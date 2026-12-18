//! `diff` against a `baseline` (D1310, D1320): a cell of the test's own matrix, or another test
//! over the same rows, paired row by row; a baseline that did not run in full is not judged.
//! Over [`MOODS`](crate::summary::MOODS) the angry rows' means less the calm ones' are 0, −1,
//! +0.5 and 0, so `diff` is −0.125 over 4 pairs.

use crate::said;
use crate::summary::{gate, moods, near, run, stat, summary};

#[tokio::test(flavor = "multi_thread")]
async fn diff_pairs_each_row_with_the_same_row_of_the_baseline_cell() {
    let keys = "      baseline: {cell: {mood: calm}}\n      scores:\n        fits:\n          diff: {$gte: 0}\n";
    let output = run(&moods(keys), &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    let diff = stat(&summary, ("mood=angry", "fits"), "diff");
    near(&diff["value"], -0.125);
    assert_eq!(diff["pairs"], 4);
    assert!(stat(&summary, ("mood=calm", "fits"), "diff")["value"].is_null(), "the baseline cell itself");
    assert_eq!(gate(&summary, "mood=angry", "scores.fits.diff")["verdict"], "fail");
    let cells = summary["cells"][0]["gates"].as_array().unwrap();
    assert!(cells.iter().all(|gate| gate["target"] != "scores.fits.diff"), "the baseline cell is not gated");
}

/// Two tests over the same rows: `answersCalm` and `answersAngry`, whose baseline it is.
const PAIRED: &str = "\
tests:
  - id: answersCalm
    call: assistant#ask
    examples: [{want: 'calm|angry'}, {want: calm}, {want: 'calm 1|angry'}, {want: nothing}]
    repeat: 2
    vars: {question: 'calm ${iteration.index}'}
    expect:
      scores:
        fits: {scorer: match, mode: regex, value: '${example.want}'}
  - id: answersAngry
    call: assistant#ask
    examples: [{want: 'calm|angry'}, {want: calm}, {want: 'calm 1|angry'}, {want: nothing}]
    repeat: 2
    vars: {question: 'angry ${iteration.index}'}
    expect:
      scores:
        fits: {scorer: match, mode: regex, value: '${example.want}'}
    summary:
      baseline: {test: answersCalm}
      scores:
        fits:
          diff: {$gte: -0.2}
";

#[tokio::test(flavor = "multi_thread")]
async fn diff_pairs_each_row_with_the_same_row_of_a_baseline_test() {
    let output = run(PAIRED, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let summary = summary(&output);
    assert_eq!(summary["test"], "assistant.answers#answersAngry");
    near(&stat(&summary, ("", "fits"), "diff")["value"], -0.125);
    assert_eq!(gate(&summary, "", "scores.fits.diff")["verdict"], "pass");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_baseline_test_picked_by_n_ran_in_part_so_diff_is_not_judged() {
    let picked = ["assistant.answers#answersAngry", "assistant.answers#answersCalm:1"];
    let output = run(PAIRED, &picked).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let summary = summary(&output);
    assert_eq!(summary["status"], "passed", "the target ran in full");
    assert!(stat(&summary, ("", "fits"), "diff")["value"].is_null(), "{summary:#}");
    assert_eq!(gate(&summary, "", "scores.fits.diff")["verdict"], "notJudged");
}
