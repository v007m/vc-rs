use serde_json::{Map, Value, json};

use super::INSTRUCTIONS;

/// Whether `answer` follows the instruction `key` set to `value`, and what was measured.
fn check(key: &str, value: &Value, answer: &str) -> (bool, Value) {
    let config: Map<String, Value> = std::iter::once((key.to_owned(), value.clone())).collect();
    let (_, check) = INSTRUCTIONS.into_iter().find(|(name, _)| *name == key).unwrap();
    check(&config, key, answer).unwrap()
}

fn follows(key: &str, value: &Value, answer: &str) -> bool {
    check(key, value, answer).0
}

fn error(key: &str, value: &Value) -> String {
    let config: Map<String, Value> = std::iter::once((key.to_owned(), value.clone())).collect();
    let (_, check) = INSTRUCTIONS.into_iter().find(|(name, _)| *name == key).unwrap();
    check(&config, key, "an answer").unwrap_err()
}

#[test]
fn words_count_runs_of_word_characters_as_ifeval_does() {
    assert_eq!(check("words", &json!(5), "Don't stop: it's 9am."), (false, json!(6)));
    assert!(follows("words", &json!({ "min": 6 }), "Don't stop: it's 9am."));
    assert!(follows("words", &json!({ "min": 2, "max": "6" }), "Don't stop: it's 9am."));
    assert!(!follows("words", &json!({ "max": 5 }), "Don't stop: it's 9am."));
}

#[test]
fn sentences_end_at_stops_but_not_after_abbreviations_or_initials() {
    let text = "Mr. Smith met J. Doe at 3.5 on Main St. today! Was it late? \"Yes.\" It was";
    assert_eq!(check("sentences", &json!(4), text), (true, json!(4)), "today!, late?, Yes., It was");
    assert_eq!(check("sentences", &json!(1), "...").1, json!(0));
    assert_eq!(check("sentences", &json!(1), "One line with no stop").1, json!(1));
}

#[test]
fn paragraphs_split_on_blank_lines_and_ifeval_stars() {
    assert_eq!(check("paragraphs", &json!(3), "One.\n\nTwo.\n  \n\nThree.").1, json!(3));
    assert_eq!(check("paragraphs", &json!(2), "***\nOne.\n***\nTwo.\n***").1, json!(2));
    assert_eq!(check("paragraphs", &json!(1), "One line\nand the next").1, json!(1));
}

#[test]
fn bullets_count_star_and_dash_lines_but_not_bold() {
    let list = "Here:\n* one\n  * nested\n- two\n**Bold** line\n";
    assert_eq!(check("bullets", &json!(3), list), (true, json!(3)));
}

#[test]
fn includes_finds_texts_in_any_case_and_measures_the_missing() {
    assert_eq!(
        check("includes", &json!(["Refund", "30 days", "receipt"]), "refunds take 30 DAYS"),
        (false, json!(["receipt"]))
    );
    assert!(follows("includes", &json!("refund"), "No REFUNDS"));
}

#[test]
fn excludes_matches_whole_words_in_any_case() {
    let forbidden = json!(["guarantee", "$5"]);
    assert!(follows("excludes", &forbidden, "It is guaranteed for 15 dollars"));
    assert_eq!(check("excludes", &forbidden, "A Guarantee, for $5."), (false, json!(["guarantee", "$5"])));
    assert!(follows("excludes", &json!(["cat"]), "concatenate the catalogue"));
}

#[test]
fn json_parses_after_ifeval_strips_the_fence() {
    assert!(follows("json", &json!(true), "```json\n{\"a\": [1, 2]}\n```"));
    assert!(follows("json", &json!("true"), "  [1, 2]  "));
    assert!(!follows("json", &json!(true), "Here it is: {\"a\": 1}"));
}

#[test]
fn starts_and_ends_compare_trimmed_in_any_case() {
    assert!(follows("startsWith", &json!("dear sir"), "  Dear Sir, thank you."));
    assert!(follows("endsWith", &json!("Any other questions? "), "Done. Any other questions?\n"));
    assert!(!follows("endsWith", &json!("questions?"), "Any other questions? Bye."));
}

#[test]
fn case_needs_a_letter_and_no_other_case() {
    assert!(follows("case", &json!("lower"), "all lower, 42 times."));
    assert!(!follows("case", &json!("lower"), "Not lower"));
    assert!(follows("case", &json!("upper"), "ALL CAPS!"));
    assert!(!follows("case", &json!("upper"), "123 !"));
}

#[test]
fn no_commas_measures_the_commas() {
    assert_eq!(check("noCommas", &json!(true), "a, b, c"), (false, json!(2)));
    assert_eq!(check("noCommas", &json!(true), "a b c"), (true, json!(0)));
}

#[test]
fn a_value_of_the_wrong_kind_is_an_error() {
    assert_eq!(error("words", &json!("many")), "`words` is not a count or `{min, max}`");
    assert_eq!(error("sentences", &json!({ "min": -1 })), "`sentences` is not a count or `{min, max}`");
    assert_eq!(error("case", &json!("title")), "`case` is `title`; it takes lower, upper");
    assert_eq!(error("json", &json!(1)), "`json` is not true or false");
    assert_eq!(error("includes", &json!([])), "`includes` is an empty list");
}
