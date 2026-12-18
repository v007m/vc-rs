//! `groupBy` with `gap` and `groupBaseline`, `entropy`, `distribution`, judge agreement with
//! `labels`, `tpr`, `tnr` and `kappa`, and `cluster` (D1306, D1308, D1309, D1312), over the rows
//! of [`MOODS`](crate::summary::MOODS): topic `a` is rows 1 and 2, topic `b` rows 3 and 4; the
//! human labels pass rows 1 and 2; rows 1 and 2 share source `s1`, rows 3 and 4 source `s2`.

use serde_json::Value;

use crate::said;
use crate::summary::{entry, gate, moods, near, run, stat, summary};

/// The `summary` of a run of [`moods`] with `fits` reduced by `keys` (ten spaces in).
async fn reduced(keys: &str, code: i32) -> Value {
    let output = run(&moods(&format!("      scores:\n        fits:\n{keys}")), &[]).await;
    assert_eq!(output.status.code(), Some(code), "{}", said(&output));
    summary(&output)
}

/// The `fits` statistic `reducer` in `cell`.
fn fits<'s>(summary: &'s Value, cell: &str, reducer: &str) -> &'s Value {
    &stat(summary, (cell, "fits"), reducer)["value"]
}

/// Each group part of `fits` in `cell`, as (name, value).
fn parts(summary: &Value, (cell, key): (&str, &str)) -> Vec<(String, f64)> {
    let parts = entry(summary, (cell, "fits"))[key].as_array().unwrap();
    parts
        .iter()
        .map(|part| (part["name"].as_str().unwrap().to_owned(), part["stat"]["value"].as_f64().unwrap()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn gap_is_the_largest_difference_between_group_means() {
    let summary = reduced("          groupBy: topic\n          gap: {$lte: 0.5}\n", 1).await;
    near(fits(&summary, "mood=calm", "gap"), 0.75);
    near(fits(&summary, "mood=angry", "gap"), 0.0);
    assert_eq!(parts(&summary, ("mood=calm", "groups")), [("a".to_owned(), 1.0), ("b".to_owned(), 0.25)]);
    assert_eq!(gate(&summary, "mood=calm", "scores.fits.gap")["verdict"], "fail");
    assert_eq!(gate(&summary, "mood=angry", "scores.fits.gap")["verdict"], "pass");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_a_group_baseline_gap_is_the_largest_distance_from_that_group() {
    let summary =
        reduced("          groupBy: topic\n          groupBaseline: b\n          gap: {$lte: 0.8}\n", 0).await;
    near(fits(&summary, "mood=calm", "gap"), 0.75);
    assert_eq!(gate(&summary, "mood=calm", "scores.fits.gap")["verdict"], "pass");
}

#[tokio::test(flavor = "multi_thread")]
async fn entropy_is_the_mean_entropy_of_each_row_s_verdicts_in_bits() {
    let summary = reduced("          entropy: {$lte: 0.2}\n", 1).await;
    near(fits(&summary, "mood=calm", "entropy"), 0.25);
    near(fits(&summary, "mood=angry", "entropy"), 0.0);
    assert!(fits(&summary, "mood=angry", "entropy").as_f64().unwrap().is_sign_positive(), "never -0");
    assert_eq!(gate(&summary, "mood=calm", "scores.fits.entropy")["verdict"], "fail");
}

#[tokio::test(flavor = "multi_thread")]
async fn distribution_gives_each_verdict_s_share_and_its_distance_from_a_reference() {
    let keys =
        "          distribution:\n            reference: {pass: 0.5, fail: 0.5}\n            distance: {$lte: 0.1}\n";
    let summary = reduced(keys, 1).await;
    assert_eq!(parts(&summary, ("mood=calm", "shares")), [("fail".to_owned(), 0.375), ("pass".to_owned(), 0.625)]);
    near(fits(&summary, "mood=calm", "distance"), 0.125);
    near(fits(&summary, "mood=angry", "distance"), 0.0);
    assert_eq!(gate(&summary, "mood=calm", "scores.fits.distribution.distance")["verdict"], "fail");
}

#[tokio::test(flavor = "multi_thread")]
async fn labels_compare_the_verdicts_with_a_human_column_as_tpr_tnr_and_kappa() {
    let summary =
        reduced("          labels: human\n          tpr: {$gte: 75%}\n          kappa: {$gte: 0.5}\n", 1).await;
    let calm = ["tpr", "tnr", "kappa"].map(|reducer| fits(&summary, "mood=calm", reducer).as_f64().unwrap());
    let angry = ["tpr", "tnr", "kappa"].map(|reducer| fits(&summary, "mood=angry", reducer).as_f64().unwrap());
    assert_eq!((calm, angry), ([1.0, 0.75, 0.75], [0.5, 0.5, 0.0]));
    assert_eq!(gate(&summary, "mood=calm", "scores.fits.kappa")["verdict"], "pass");
    assert_eq!(gate(&summary, "mood=angry", "scores.fits.tpr")["verdict"], "fail");
}

#[tokio::test(flavor = "multi_thread")]
async fn cluster_counts_rows_that_share_a_source_as_one_unit_with_a_larger_standard_error() {
    let plain = reduced("          mean: {$gte: 0}\n", 0).await;
    let output =
        run(&moods("      cluster: src\n      scores:\n        fits:\n          mean: {$gte: 0}\n"), &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let clustered = summary(&output);
    let mean = |summary: &Value, key: &str| stat(summary, ("mood=calm", "fits"), "mean")[key].clone();
    assert_eq!((mean(&plain, "df"), mean(&clustered, "df")), (3.into(), 1.into()), "4 rows, 2 clusters");
    assert_eq!(mean(&plain, "value"), mean(&clustered, "value"), "the point is the same");
    near(&mean(&plain, "se"), (0.6875_f64 / 12.0).sqrt());
    near(&mean(&clustered, "se"), 0.375);
}
