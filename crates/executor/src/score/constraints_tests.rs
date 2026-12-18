use serde_json::{Value, json};

use super::Constraints;
use crate::score::testing::{error, run, value};

fn score(answer: &str, keys: &Value) -> f64 {
    value(run(&Constraints, &json!(answer), keys)).0
}

#[test]
fn the_score_is_the_share_followed_and_the_reason_names_the_missed() {
    let keys = json!({ "words": { "max": 10 }, "includes": ["receipt"], "case": "lower", "noCommas": true });
    let (score, reason, raw) = value(run(&Constraints, &json!("echo: Refunds take thirty days."), &keys));
    assert_eq!(score, 0.5);
    assert_eq!(reason, "met 2 of 4 constraint(s); missed `includes` ([\"receipt\"]), `case`");
    assert_eq!(
        raw,
        json!({
            "met": ["words", "noCommas"],
            "missed": [{ "key": "includes", "measured": ["receipt"] }, { "key": "case", "measured": null }],
        })
    );
}

#[test]
fn an_answer_that_follows_each_scores_one() {
    let keys = json!({ "sentences": 2, "paragraphs": 1, "endsWith": "questions?", "excludes": ["sorry"] });
    let (score, reason, _) = value(run(&Constraints, &json!("Refunds take 30 days. Any questions?"), &keys));
    assert_eq!((score, reason.as_str()), (1.0, "met each of the 4 constraint(s)"));
}

#[test]
fn loose_reads_the_answer_as_ifeval_loose_does() {
    let cases = [
        ("Sure, here it is:\n{\"a\": 1}", json!({ "json": true })),
        ("**Dear** John,\nthanks", json!({ "startsWith": "dear john" })),
        ("all in lower case\nP.S. Thanks", json!({ "case": "lower" })),
    ];
    for (answer, mut keys) in cases {
        assert_eq!(score(answer, &keys), 0.0, "strict: {answer}");
        keys["loose"] = json!(true);
        assert_eq!(score(answer, &keys), 1.0, "loose: {answer}");
    }
}

#[test]
fn a_blank_answer_follows_nothing() {
    let (score, reason, _) = value(run(&Constraints, &json!("  \n"), &json!({ "excludes": ["x"], "loose": true })));
    assert_eq!((score, reason.as_str()), (0.0, "met 0 of 1 constraint(s); missed `excludes`"));
}

#[test]
fn a_false_flag_sets_no_constraint() {
    assert_eq!(score("a, b", &json!({ "json": false, "words": { "max": 3 } })), 1.0);
    assert_eq!(
        error(run(&Constraints, &json!("a"), &json!({ "json": false, "noCommas": "false" }))),
        "no constraint is set"
    );
}

#[test]
fn an_answer_or_key_of_the_wrong_kind_is_an_error() {
    assert_eq!(
        error(run(&Constraints, &json!(["a"]), &json!({ "words": 1 }))),
        "`of` is a list; a text scorer reads text"
    );
    assert_eq!(
        error(run(&Constraints, &json!("a"), &json!({ "words": 1, "loose": 2 }))),
        "`loose` is not true or false"
    );
    assert_eq!(
        error(run(&Constraints, &json!("a"), &json!({ "bullets": "few" }))),
        "`bullets` is not a count or `{min, max}`"
    );
}
