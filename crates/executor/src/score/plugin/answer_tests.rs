use serde_json::{Value, json};

use super::{Answerer, scored};
use crate::score::Scored;

const BY: Answerer<'static> = Answerer { plugin: "guard", version: "1.2.0", scorer: "toxicity", ms: 42 };

fn answered(result: &Value) -> Scored {
    scored(&BY, result).0
}

/// Why `result` is not a score.
fn refused(result: &Value) -> String {
    match answered(result) {
        Scored::Error(reason) => reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_score_keeps_its_reason_with_the_plugin_and_the_raw_block_and_reports_its_cost() {
    let result =
        json!({"score": 0.12, "reason": "insult 0.88", "categories": ["insult"], "raw": {"p": 0.88}, "cost": 0.001});
    let (score, cost) = scored(&BY, &result);
    let raw = json!({"plugin": {
        "id": "guard", "version": "1.2.0", "scorer": "toxicity", "categories": ["insult"], "verdict": null,
        "raw": {"p": 0.88}, "cost": 0.001, "ms": 42, "cached": false
    }});
    assert_eq!(score, Scored::Value { score: 0.12, reason: "insult 0.88 (plugin guard)".to_owned(), raw });
    assert_eq!(cost, Some(0.001));
}

#[test]
fn a_pass_or_fail_beside_a_score_is_advisory_and_alone_is_one_or_zero() {
    let Scored::Value { score, raw, reason } = answered(&json!({"score": 0.3, "verdict": "pass"})) else { panic!() };
    assert_eq!((score, raw["plugin"]["verdict"].as_str()), (0.3, Some("pass")), "the threshold in force decides");
    assert_eq!(reason, "scored 0.30 (plugin guard)");
    let Scored::Value { score, reason, .. } = answered(&json!({"verdict": "fail"})) else { panic!() };
    assert_eq!((score, reason.as_str()), (0.0, "scored 0.00 (plugin guard)"));
    assert!(
        matches!(answered(&json!({"verdict": "pass"})), Scored::Value { score, .. } if (score - 1.0).abs() < f64::EPSILON)
    );
}

#[test]
fn unknown_holds_and_error_fails_a_score_beside_them_or_not() {
    let unknown = answered(&json!({"verdict": "unknown", "score": 0.9, "reason": "no text"}));
    assert!(matches!(&unknown, Scored::Unknown { reason, .. } if reason == "no text (plugin guard)"), "{unknown:?}");
    assert_eq!(answered(&json!({"verdict": "error", "score": 0.9})), Scored::Error("error (plugin guard)".to_owned()));
    assert_eq!(
        answered(&json!({"verdict": "error", "reason": "model missing"})),
        Scored::Error("model missing (plugin guard)".to_owned())
    );
}

#[test]
fn a_long_reason_is_cut_and_a_large_raw_is_a_note_of_its_size() {
    let long = "x".repeat(1200);
    let big = json!({"blob": "y".repeat(70 * 1024)});
    let Scored::Value { reason, raw, .. } = answered(&json!({"score": 1, "reason": long, "raw": big})) else {
        panic!()
    };
    assert_eq!(reason.chars().count(), 1001 + " (plugin guard)".len());
    assert_eq!(raw["plugin"]["raw"], json!({"truncated": true, "bytes": big.to_string().len()}));
}

#[test]
fn an_answer_that_is_not_a_score_is_an_error_with_v5157() {
    let cases = [
        (json!([0.5]), "it is a list, not an object"),
        (json!({"reason": "fine"}), "it has neither `score` nor `verdict`"),
        (json!({"score": 2}), "`score` is 2, not a number from 0 to 1"),
        (json!({"score": "0.5"}), "`score` is \"0.5\", not a number from 0 to 1"),
        (json!({"verdict": "ok"}), "`verdict` is \"ok\", not `pass`, `fail`, `unknown` or `error`"),
        (json!({"score": 1, "reason": 7}), "`reason` is 7, not text"),
        (json!({"score": 1, "cost": -1}), "`cost` is -1, not a number of at least 0"),
        (
            json!({"score": 1, "categories": "insult"}),
            "`categories` is not a list of at most 64 texts of at most 64 characters",
        ),
        (
            json!({"score": 1, "categories": ["z".repeat(65)]}),
            "`categories` is not a list of at most 64 texts of at most 64 characters",
        ),
        (
            json!({"score": 1, "categories": vec!["a"; 65]}),
            "`categories` is not a list of at most 64 texts of at most 64 characters",
        ),
    ];
    for (result, why) in cases {
        assert_eq!(
            refused(&result),
            format!("V5157: plugin `guard`'s `scorer/score` answer is not a score: {why}"),
            "{result}"
        );
        assert_eq!(scored(&BY, &result).1, None, "no cost from an answer that is not a score");
    }
}

#[test]
fn null_fields_are_left_out() {
    let Scored::Value { raw, .. } = answered(&json!({"score": 0.5, "reason": null, "categories": null, "cost": null}))
    else {
        panic!()
    };
    assert_eq!((raw["plugin"]["categories"].clone(), raw["plugin"]["cost"].clone()), (json!([]), Value::Null));
}
