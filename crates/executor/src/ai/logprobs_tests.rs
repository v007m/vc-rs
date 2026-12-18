use serde_json::json;

use super::super::fixtures::json;
use super::{TokenLogprob, gemini, openai, weighted};

fn token(token: &str, logprob: f64, top: &[(&str, f64)]) -> TokenLogprob {
    let top = top.iter().map(|(token, logprob)| ((*token).to_owned(), *logprob)).collect();
    TokenLogprob { token: token.to_owned(), logprob, top }
}

fn scale() -> Vec<(String, f64)> {
    (1..=5).map(|n| (n.to_string(), f64::from(n - 1) / 4.0)).collect()
}

fn answer(verdict: TokenLogprob) -> Vec<TokenLogprob> {
    vec![token("Clear.\n", 0.0, &[]), token("Verdict", 0.0, &[]), token(":", 0.0, &[]), verdict]
}

fn near(actual: Option<f64>, expected: f64) -> bool {
    actual.is_some_and(|actual| (actual - expected).abs() < 1e-6)
}

#[test]
fn openai_lists_read_each_token_and_its_top_alternatives() {
    let list = json!([{"token": " 4", "logprob": -0.5, "bytes": [32, 52], "top_logprobs": [{"token": " 4", "logprob": -0.5}, {"token": " 3", "logprob": -1.5}]}]);
    assert_eq!(openai(&list), Some(vec![token(" 4", -0.5, &[(" 4", -0.5), (" 3", -1.5)])]));
    assert_eq!(openai(&json!([])), None, "an empty list is none");
    assert_eq!(openai(&json!(null)), None);
    assert_eq!(openai(&json!([{"token": "x"}])), None, "a token without its logprob");
}

#[test]
fn gemini_pairs_each_chosen_token_with_its_top_candidates() {
    let result = json!({
        "topCandidates": [{"candidates": [{"token": " a", "logProbability": -0.1}, {"token": " b", "logProbability": -2.0}]}],
        "chosenCandidates": [{"token": " a", "logProbability": -0.1}]
    });
    assert_eq!(gemini(&result), Some(vec![token(" a", -0.1, &[(" a", -0.1), (" b", -2.0)])]));
    let no_top = json!({"chosenCandidates": [{"token": "x", "logProbability": -0.1}]});
    assert_eq!(gemini(&no_top), Some(vec![token("x", -0.1, &[])]));
    assert_eq!(gemini(&json!({"chosenCandidates": []})), None);
}

#[test]
fn g_eval_weighs_each_valid_word_by_its_probability() {
    let spread = token(" 4", 0.6_f64.ln(), &[(" 4", 0.6_f64.ln()), (" 3", 0.2_f64.ln()), (" 5", 0.2_f64.ln())]);
    assert!(near(weighted(&answer(spread), &scale(), "4"), 0.75), "0.6·0.75 + 0.2·0.5 + 0.2·1");
    let skewed = token(" 5", 0.5_f64.ln(), &[(" 5", 0.5_f64.ln()), (" 1", 0.5_f64.ln())]);
    assert!(near(weighted(&answer(skewed), &scale(), "5"), 0.5));
}

#[test]
fn alternatives_that_are_not_words_are_dropped_and_the_rest_renormalised() {
    let words = [("pass".to_owned(), 1.0), ("fail".to_owned(), 0.0)];
    let mixed =
        token(" pass", 0.4_f64.ln(), &[(" pass", 0.4_f64.ln()), (" Fail", 0.1_f64.ln()), (" maybe", 0.5_f64.ln())]);
    assert!(near(weighted(&answer(mixed), &words, "pass"), 0.8), "0.4 / (0.4 + 0.1)");
    let unlisted = token(" pass", 0.5_f64.ln(), &[(" fail", 0.5_f64.ln())]);
    assert!(
        near(weighted(&answer(unlisted), &words, "pass"), 0.5),
        "the chosen token counts when its top leaves it out"
    );
}

#[test]
fn the_verdict_token_is_found_past_markdown_and_split_tokens() {
    let words = [("pass".to_owned(), 1.0), ("fail".to_owned(), 0.0)];
    let marked = vec![
        token("**", 0.0, &[]),
        token("Ver", 0.0, &[]),
        token("dict", 0.0, &[]),
        token(":**", 0.0, &[]),
        token(" **", 0.0, &[]),
        token("fail", 0.0, &[("fail", 0.0)]),
        token("**", 0.0, &[]),
    ];
    assert!(near(weighted(&marked, &words, "fail"), 0.0));
    let early = vec![token("verdict: pass", 0.0, &[]), token("\nVerdict:", 0.0, &[]), token(" fail.", 0.0, &[])];
    assert!(near(weighted(&early, &words, "fail"), 0.0), "the last `Verdict:` counts");
}

#[test]
fn no_verdict_a_split_word_or_no_valid_alternative_is_none() {
    let words = [("correct".to_owned(), 1.0), ("incorrect".to_owned(), 0.0)];
    assert_eq!(weighted(&[token("Fine.", 0.0, &[])], &words, "correct"), None);
    assert_eq!(weighted(&answer(token(" in", 0.0, &[])), &words, "incorrect"), None, "`in` of `incorrect`");
    let foreign = token(" correct", 0.0, &[(" right", 0.0)]);
    assert!(near(weighted(&answer(foreign), &words, "correct"), 1.0), "the chosen word stands alone");
    assert_eq!(weighted(&answer(token(" maybe", 0.0, &[(" maybe", 0.0)])), &words, "correct"), None);
    assert_eq!(weighted(&[token("Verdict:", 0.0, &[])], &words, "correct"), None, "nothing after it");
}

#[test]
fn the_provider_fixtures_weigh_as_g_eval_says() {
    let chat = json(include_str!("../../tests/fixtures/ai/openai-chat-logprobs.json"));
    let list = openai(&chat["choices"][0]["logprobs"]["content"]).unwrap();
    assert!(near(weighted(&list, &scale(), "4"), 0.75));
    let gemini_body = json(include_str!("../../tests/fixtures/ai/gemini-logprobs.json"));
    let list = gemini(&gemini_body["candidates"][0]["logprobsResult"]).unwrap();
    let labels = [("correct".to_owned(), 1.0), ("partial".to_owned(), 0.5), ("incorrect".to_owned(), 0.0)];
    assert!(near(weighted(&list, &labels, "partial"), 0.5), "0.5·0.5 + 0.25·1 + 0.25·0");
}

#[test]
fn a_verdict_split_over_digit_tokens_is_weighed_only_whole() {
    let ten: Vec<(String, f64)> = (1..=10).map(|n| (n.to_string(), f64::from(n - 1) / 9.0)).collect();
    let digits = |first: TokenLogprob, rest: &[&str]| {
        let mut list =
            vec![token("Fine.\n", 0.0, &[]), token("Verdict", 0.0, &[]), token(":", 0.0, &[]), token(" ", 0.0, &[])];
        list.push(first);
        list.extend(rest.iter().map(|digit| token(digit, 0.0, &[])));
        list
    };
    let one = token("1", 0.9_f64.ln(), &[("1", 0.9_f64.ln()), ("9", 0.1_f64.ln())]);
    assert_eq!(weighted(&digits(one, &["0"]), &ten, "10"), None, "`1` of `10` is not the verdict");
    let seven = token("7", 0.5_f64.ln(), &[("7", 0.5_f64.ln()), ("10", 0.5_f64.ln())]);
    assert!(near(weighted(&digits(seven, &[]), &ten, "7"), f64::midpoint(6.0 / 9.0, 1.0)), "a whole word is weighed");
}
