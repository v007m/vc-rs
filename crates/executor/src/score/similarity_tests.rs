//! Reference values from rouge-score 0.1.2 (`RougeScorer(["rougeL"])`), sacreBLEU 2.6.0
//! (`sentence_bleu(…, smooth_method="exp", lowercase=True)`) and rapidfuzz 3.14.7
//! (`fuzz.ratio` on lowercased text), to 6 places.

use serde_json::{Value, json};

use super::Similarity;
use crate::score::Scorer;
use crate::score::testing::{error, near, run, value};

fn scored(answer: &str, keys: &Value) -> (f64, String, Value) {
    value(run(&Similarity, &json!(answer), keys))
}

#[test]
fn rouge_l_is_the_f1_of_the_longest_common_token_subsequence() {
    let cases = [
        ("the cat was found under the bed", "the cat was under the bed", 0.857_143, 1.0, 0.923_077),
        ("police killed the gunman", "the gunman was shot down by police", 0.5, 0.285_714, 0.363_636),
        ("refunds take thirty days", "a refund takes thirty days to arrive", 0.5, 0.285_714, 0.363_636),
        ("nothing in common here", "completely different words", 0.0, 0.0, 0.0),
    ];
    for (answer, reference, precision, recall, f1) in cases {
        let (score, _, raw) = scored(answer, &json!({"value": reference}));
        assert!(near(score, f1), "{answer}: {score}");
        assert!(near(raw["precision"].as_f64().unwrap_or(-1.0), precision), "{answer}: {raw}");
        assert!(near(raw["recall"].as_f64().unwrap_or(-1.0), recall), "{answer}: {raw}");
        assert_eq!((raw["metric"].as_str(), raw["reference"].as_u64()), (Some("rougeL"), Some(0)));
    }
}

#[test]
fn bleu_follows_sacrebleu_sentence_bleu_with_exp_smoothing() {
    let cases = [
        ("the cat is on the mat.", "the cat is on the mat.", 1.0),
        ("the cat sat on the mat.", "the cat is on the mat.", 0.488_923),
        (
            "it is a guide to action which ensures that the military always obeys the commands of the party.",
            "it is a guide to action that ensures that the military will forever heed party commands.",
            0.404_727,
        ),
        ("the cat", "the cat is on the mat.", 0.082_085),
        ("refunds take thirty days, as the policy says.", "refunds take 30 days.", 0.099_801),
        ("nothing in common", "completely different words here", 0.0),
        ("The Cat is on the Mat.", "the cat is on the mat.", 1.0),
    ];
    for (answer, reference, expected) in cases {
        let (score, _, raw) = scored(answer, &json!({"value": reference, "metric": "bleu"}));
        assert!(near(score, expected), "{answer}: {score} {raw}");
        assert_eq!(raw["metric"], "bleu");
    }
}

#[test]
fn fuzzy_is_rapidfuzz_ratio_on_lowercased_text() {
    let cases = [
        ("this is a test", "this is a test!", 0.965_517),
        ("Paris", "paris", 1.0),
        ("kitten", "sitting", 0.615_385),
        ("Refunds take 30 days.", "Refunds are made in 30 days.", 0.775_510),
        ("café", "cafe", 0.75),
        ("", "", 1.0),
    ];
    for (answer, reference, expected) in cases {
        let (score, _, raw) = scored(answer, &json!({"value": reference, "metric": "fuzzy"}));
        assert!(near(score, expected), "{answer}: {score}");
        assert_eq!(raw, json!({"metric": "fuzzy", "reference": 0}));
    }
}

#[test]
fn the_best_reference_counts_and_the_reason_names_it_without_quoting_the_answer() {
    let keys = json!({"value": ["completely different words", "the cat was under the bed"]});
    let (score, reason, raw) = scored("the cat was found under the bed", &keys);
    assert!(near(score, 0.923_077), "{score}");
    assert_eq!(raw["reference"], 1);
    assert_eq!(reason, "the answer's rougeL against reference 2 is 0.92");
    let (_, reason, _) = scored("the cat", &json!({"value": "the cat", "metric": "fuzzy"}));
    assert_eq!(reason, "the answer's fuzzy against the reference is 1.00");
}

#[test]
fn each_metric_has_its_default_threshold() {
    let threshold = |keys: Value| match keys {
        Value::Object(keys) => Similarity.default_threshold(&keys),
        _ => -1.0,
    };
    let thresholds = [json!({}), json!({"metric": "bleu"}), json!({"metric": "fuzzy"}), json!({"metric": "rougeL"})];
    let expected = [0.75, 0.5, 0.8, 0.75];
    for (keys, expected) in thresholds.into_iter().zip(expected) {
        assert!(near(threshold(keys.clone()), expected), "{keys}");
    }
}

#[test]
fn a_side_over_the_caps_an_unknown_metric_or_a_list_answer_is_an_error() {
    let long = "a,".repeat(2049);
    let wide = "x".repeat(8193);
    let errors = [
        (json!(long), json!({"value": "word"})),
        (json!("word"), json!({"value": ["word", long]})),
        (json!(wide), json!({"value": "x", "metric": "fuzzy"})),
        (json!("word"), json!({"value": "word", "metric": "meteor"})),
        (json!(["word"]), json!({"value": "word"})),
    ];
    let messages: Vec<String> = errors.iter().map(|(of, keys)| error(run(&Similarity, of, keys))).collect();
    assert!(messages[0].starts_with("too long to compare: a side holds 4098 tokens"), "{}", messages[0]);
    assert!(messages[1].starts_with("too long to compare"), "{}", messages[1]);
    assert!(messages[2].starts_with("too long to compare: a side holds 8193 characters"), "{}", messages[2]);
    assert_eq!(messages[3], "`metric` is `meteor`; it takes rougeL, bleu, fuzzy");
    assert_eq!(messages[4], "`of` is a list; a text scorer reads text");
}
