use serde_json::json;

use super::sentence;
use crate::score::testing::near;

fn precisions(answer: &str, reference: &str) -> (f64, Vec<f64>, f64) {
    let (score, raw) = sentence(answer, reference).unwrap_or_default();
    let precisions = raw["precisions"].as_array().map(|all| all.iter().filter_map(serde_json::Value::as_f64).collect());
    (score, precisions.unwrap_or_default(), raw["brevityPenalty"].as_f64().unwrap_or(-1.0))
}

#[test]
fn an_order_with_no_match_halves_its_smoothed_precision_again() {
    let (score, precisions, penalty) =
        precisions("refunds take thirty days, as the policy says.", "refunds take 30 days.");
    let expected = [0.4, 0.111_111, 0.0625, 0.035_714];
    assert_eq!(precisions.len(), 4);
    assert!(precisions.iter().zip(expected).all(|(got, want)| near(*got, want)), "{precisions:?}");
    assert!(near(penalty, 1.0) && near(score, 0.099_801), "{score} {penalty}");
}

#[test]
fn a_short_answer_counts_only_its_own_orders_and_pays_the_brevity_penalty() {
    let (score, precisions, penalty) = precisions("the cat", "the cat is on the mat.");
    assert_eq!(precisions.len(), 2);
    assert!(near(penalty, 0.082_085) && near(score, 0.082_085), "{score} {penalty}");
}

#[test]
fn an_empty_answer_or_one_with_no_word_in_the_reference_scores_zero() {
    let (score, raw) = sentence("", "the cat").unwrap_or_default();
    assert!(near(score, 0.0), "{score}");
    assert_eq!((&raw["precisions"], &raw["brevityPenalty"]), (&json!([]), &json!(0.0)));
    let (score, _, _) = precisions("nothing in common", "completely different words here");
    assert!(near(score, 0.0));
}
