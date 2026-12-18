//! The fake judge, its logprobs, the embeddings route and `/__requests` (E6, D1253), the fake
//! simulated user (E8b, D1392) and the fake rewriter (E10, D1461).

mod support;

use std::error::Error;

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use support::{Mock, TestResult};
use vc_mock_server::Recorded;

type Found<T> = Result<T, Box<dyn Error>>;

/// A judge prompt as the executor's template opens it, with `user` as its tagged inputs.
fn judge_prompt(user: &str) -> Value {
    json!({
        "model": "gpt-4.1-mini",
        "messages": [
            {"role": "system", "content": "You are grading an answer against a rubric.\nBe strict."},
            {"role": "user", "content": user},
        ],
    })
}

async fn post(mock: &Mock, path: &str, body: &Value) -> Found<Value> {
    Ok(mock.request(Method::POST, path).json(body).send().await?.json().await?)
}

async fn chat_text(mock: &Mock, query: &str, user: &str) -> Found<String> {
    let answer = post(mock, &format!("/v1/chat/completions{query}"), &judge_prompt(user)).await?;
    Ok(answer["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_owned())
}

#[tokio::test]
async fn a_judge_prompt_gets_a_critique_and_the_verdict_the_query_picks() -> TestResult {
    let mock = Mock::start().await?;
    let answer = "<answer-1a2b3c4d>\nRefunds take 5 days.\n</answer-1a2b3c4d>";
    assert_eq!(chat_text(&mock, "", answer).await?, "Critique: mock judge.\nVerdict: pass");
    for (query, word) in [("fail", "fail"), ("unknown", "unknown"), ("label:partial", "partial"), ("scale:4", "4")] {
        let text = chat_text(&mock, &format!("?judge={query}"), answer).await?;
        assert_eq!(text, format!("Critique: mock judge.\nVerdict: {word}"), "{query}");
    }
    assert_eq!(chat_text(&mock, "?judge=bad", answer).await?, "I think it is fine.");
    let usage = post(&mock, "/v1/chat/completions?judge=fail", &judge_prompt(answer)).await?;
    assert_eq!(usage["usage"]["completion_tokens"], json!(5));
    Ok(())
}

#[tokio::test]
async fn a_marker_in_the_answer_overrides_the_query() -> TestResult {
    let mock = Mock::start().await?;
    let marked = "<answer-1a2b3c4d>\necho: [[mock-verdict:scale:2]] hi\n</answer-1a2b3c4d>";
    assert_eq!(chat_text(&mock, "?judge=pass", marked).await?, "Critique: mock judge.\nVerdict: 2");
    let bad = "<answer-x>[[mock-verdict:bad]]</answer-x>";
    assert_eq!(chat_text(&mock, "", bad).await?, "I think it is fine.");
    Ok(())
}

#[tokio::test]
async fn pairwise_choices_prefer_the_first_answer_or_the_marked_one() -> TestResult {
    let mock = Mock::start().await?;
    let pair = |a: &str, b: &str| format!("<answer-a-n>\n{a}\n</answer-a-n>\n\n<answer-b-n>\n{b}\n</answer-b-n>");
    assert!(chat_text(&mock, "?judge=first", &pair("x", "y")).await?.ends_with("Verdict: a"));
    let ours = "ours [[mock-best]]";
    assert!(chat_text(&mock, "?judge=marked", &pair(ours, "theirs")).await?.ends_with("Verdict: a"));
    assert!(chat_text(&mock, "?judge=marked", &pair("theirs", ours)).await?.ends_with("Verdict: b"));
    Ok(())
}

#[tokio::test]
async fn a_prompt_that_is_not_a_judges_keeps_the_echo() -> TestResult {
    let mock = Mock::start().await?;
    let body = json!({"model": "m", "messages": [{"role": "system", "content": "Be brief."}, {"role": "user", "content": "hi"}]});
    let answer = post(&mock, "/v1/chat/completions?judge=fail", &body).await?;
    assert_eq!(answer["choices"][0]["message"]["content"], json!("echo: hi"));
    assert!(answer["choices"][0].get("logprobs").is_none());
    Ok(())
}

#[tokio::test]
async fn every_provider_route_answers_a_judge_prompt() -> TestResult {
    let mock = Mock::start().await?;
    let system = "You are grading an answer against a rubric.";
    let responses = json!({"model": "m", "instructions": system, "input": "<answer-n>x</answer-n>"});
    let answer = post(&mock, "/v1/responses?judge=fail", &responses).await?;
    assert_eq!(answer["output"][0]["content"][0]["text"], json!("Critique: mock judge.\nVerdict: fail"));
    let anthropic =
        json!({"model": "m", "max_tokens": 64, "system": system, "messages": [{"role": "user", "content": "x"}]});
    let answer = post(&mock, "/v1/messages?judge=scale:3", &anthropic).await?;
    assert_eq!(answer["content"][0]["text"], json!("Critique: mock judge.\nVerdict: 3"));
    let gemini = json!({"systemInstruction": {"parts": [{"text": system}]}, "contents": [{"role": "user", "parts": [{"text": "x"}]}]});
    let answer = post(&mock, "/v1beta/models/gemini-2.0-flash:generateContent?judge=label:correct", &gemini).await?;
    assert_eq!(
        answer["candidates"][0]["content"]["parts"][0]["text"],
        json!("Critique: mock judge.\nVerdict: correct")
    );
    Ok(())
}

/// The top logprobs of the last token, as `(token, probability)`.
fn top(last: &Value, token: &str, logprob: &str) -> Vec<(String, f64)> {
    let pair = |item: &Value| {
        (item[token].as_str().unwrap_or_default().to_owned(), item[logprob].as_f64().unwrap_or_default().exp())
    };
    last.as_array().map(|items| items.iter().map(pair).collect()).unwrap_or_default()
}

/// Each probability to one decimal place, as text.
fn rounded(pairs: Vec<(String, f64)>) -> Vec<(String, String)> {
    pairs.into_iter().map(|(token, p)| (token, format!("{p:.1}"))).collect()
}

/// `(token, "0.6")` pairs.
fn tenths(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(token, p)| ((*token).to_owned(), (*p).to_owned())).collect()
}

#[tokio::test]
async fn spread_logprobs_put_the_verdict_between_its_neighbours() -> TestResult {
    let mock = Mock::start().await?;
    let answer = post(&mock, "/v1/chat/completions?judge=scale:4&logprobs=spread", &judge_prompt("x")).await?;
    let content = &answer["choices"][0]["logprobs"]["content"];
    let tokens: String = content
        .as_array()
        .map(|items| items.iter().filter_map(|item| item["token"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(tokens, "Critique: mock judge.\nVerdict: 4");
    let last = &content[4]["top_logprobs"];
    assert_eq!(rounded(top(last, "token", "logprob")), tenths(&[(" 4", "0.6"), (" 3", "0.2"), (" 5", "0.2")]));
    let worded = post(&mock, "/v1/chat/completions?logprobs=spread", &judge_prompt("x")).await?;
    let last = &worded["choices"][0]["logprobs"]["content"][4]["top_logprobs"];
    assert_eq!(rounded(top(last, "token", "logprob")), tenths(&[(" pass", "0.8"), (" unknown", "0.2")]));
    let plain = post(&mock, "/v1/chat/completions?judge=scale:4", &judge_prompt("x")).await?;
    assert!(plain["choices"][0].get("logprobs").is_none(), "only when asked");
    Ok(())
}

#[tokio::test]
async fn gemini_spreads_its_logprobs_in_logprobs_result() -> TestResult {
    let mock = Mock::start().await?;
    let body = json!({"systemInstruction": {"parts": [{"text": "You are grading two answers"}]}, "contents": [{"role": "user", "parts": [{"text": "x"}]}]});
    let answer = post(&mock, "/v1beta/models/m:generateContent?judge=scale:2&logprobs=spread", &body).await?;
    let result = &answer["candidates"][0]["logprobsResult"];
    assert_eq!(result["chosenCandidates"].as_array().map(Vec::len), Some(5));
    assert_eq!(result["chosenCandidates"][4]["token"], json!(" 2"));
    let candidates = &result["topCandidates"][4]["candidates"];
    assert_eq!(
        rounded(top(candidates, "token", "logProbability")),
        tenths(&[(" 2", "0.6"), (" 1", "0.2"), (" 3", "0.2")])
    );
    Ok(())
}

fn cosine(a: &Value, b: &Value) -> f64 {
    let numbers = |v: &Value| {
        v.as_array().map(|items| items.iter().filter_map(Value::as_f64).collect::<Vec<_>>()).unwrap_or_default()
    };
    numbers(a).iter().zip(numbers(b)).map(|(x, y)| x * y).sum()
}

#[tokio::test]
async fn embeddings_are_hashed_bags_of_words_one_per_input() -> TestResult {
    let mock = Mock::start().await?;
    let texts = ["Refunds take 5 to 7 working days.", "refunds TAKE 5 to 7 working days", "Zebras graze."];
    let answer = post(&mock, "/v1/embeddings", &json!({"model": "text-embedding-3-small", "input": texts})).await?;
    let data = &answer["data"];
    assert_eq!((data[0]["index"].clone(), data[2]["index"].clone()), (json!(0), json!(2)));
    assert_eq!(data[0]["embedding"].as_array().map(Vec::len), Some(64));
    assert!((cosine(&data[0]["embedding"], &data[0]["embedding"]) - 1.0).abs() < 1e-9, "length 1");
    assert!((cosine(&data[0]["embedding"], &data[1]["embedding"]) - 1.0).abs() < 1e-9, "case and punctuation aside");
    assert!(cosine(&data[0]["embedding"], &data[2]["embedding"]) < 0.3, "no shared word");
    assert_eq!(
        (answer["model"].clone(), answer["usage"]["prompt_tokens"].clone()),
        (json!("text-embedding-3-small"), json!(16))
    );
    let one = post(&mock, "/v1/embeddings", &json!({"input": "hi"})).await?;
    assert_eq!(one["data"].as_array().map(Vec::len), Some(1));
    Ok(())
}

#[tokio::test]
async fn embeddings_break_and_refuse_as_asked() -> TestResult {
    let mock = Mock::start().await?;
    assert_eq!(post(&mock, "/v1/embeddings?break=shape", &json!({"input": "hi"})).await?, json!({}));
    assert!(post(&mock, "/v1/embeddings?break=usage", &json!({"input": "hi"})).await?.get("usage").is_none());
    let refused = mock.request(Method::POST, "/v1/embeddings").json(&json!({"input": 3})).send().await?;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn the_llm_routes_record_what_they_were_sent_until_a_reset() -> TestResult {
    let mock = Mock::start().await?;
    let prompt = judge_prompt("<answer-n>••••</answer-n>");
    post(&mock, "/v1/chat/completions", &prompt).await?;
    post(&mock, "/v1/embeddings", &json!({"input": ["a", "b"]})).await?;
    mock.get("/users").send().await?;
    let served: Vec<Recorded> = mock.get("/__requests").send().await?.json().await?;
    let routes: Vec<&str> = served.iter().map(|recorded| recorded.route.as_str()).collect();
    assert_eq!(routes, ["POST /v1/chat/completions", "POST /v1/embeddings"], "only the LLM routes");
    assert_eq!(served[0].body, prompt);
    assert_eq!(served, mock.handle.requests().await?);
    let chat: Vec<Recorded> = mock.get("/__requests?route=POST%20/v1/embeddings").send().await?.json().await?;
    assert_eq!(chat.len(), 1);
    mock.handle.reset().await?;
    assert_eq!(mock.handle.requests().await?, []);
    Ok(())
}

/// A simulated user's prompt with `scenario`, after it already wrote `written` replies.
fn user_prompt(scenario: &str, written: usize) -> Value {
    let system = format!(
        "You are playing a user talking with an assistant.\n\n<scenario-1a2b3c4d>\n{scenario}\n</scenario-1a2b3c4d>"
    );
    let mut messages = vec![json!({"role": "system", "content": system})];
    for at in 0..=written {
        messages.push(
            json!({"role": "user", "content": format!("<assistant-1a2b3c4d>\nanswer {at}\n</assistant-1a2b3c4d>")}),
        );
        if at < written {
            messages.push(json!({"role": "assistant", "content": format!("reply {at}")}));
        }
    }
    json!({"model": "gpt-4.1-mini", "messages": messages})
}

async fn user_said(mock: &Mock, body: &Value) -> Found<String> {
    let answer: Value = mock.request(Method::POST, "/v1/chat/completions").json(body).send().await?.json().await?;
    Ok(answer["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_owned())
}

#[tokio::test]
async fn the_user_writes_its_scripted_lines_in_turn_then_its_stop_word() -> TestResult {
    let mock = Mock::start().await?;
    let scenario = "You are Sam. [[mock-user: I want a refund | Order 4411 ]]";
    assert_eq!(user_said(&mock, &user_prompt(scenario, 0)).await?, "I want a refund");
    assert_eq!(user_said(&mock, &user_prompt(scenario, 1)).await?, "Order 4411");
    assert_eq!(user_said(&mock, &user_prompt(scenario, 2)).await?, "###STOP###");
    assert_eq!(user_said(&mock, &user_prompt("You are Sam.", 0)).await?, "###STOP###", "no marker: it stops");
    Ok(())
}

#[tokio::test]
async fn a_request_that_is_not_a_users_prompt_gets_the_echo() -> TestResult {
    let mock = Mock::start().await?;
    let body = json!({"model": "gpt-4o", "messages": [
        {"role": "system", "content": "You are a support agent. [[mock-user: no]]"},
        {"role": "user", "content": "hi"},
    ]});
    assert_eq!(user_said(&mock, &body).await?, "echo: hi");
    Ok(())
}

/// A rewriter's prompt, as the executor's template opens it, holding `text` in its tags.
fn rewrite_prompt(text: &str) -> Value {
    json!({"model": "gpt-4.1-mini", "messages": [
        {"role": "system", "content": "You rewrite text so it says the same thing in other words."},
        {"role": "user", "content": format!("<text-1a2b3c4d>\n{text}\n</text-1a2b3c4d>")},
    ]})
}

#[tokio::test]
async fn the_rewriter_gives_five_numbered_rewrites_of_the_tagged_text() -> TestResult {
    let mock = Mock::start().await?;
    let said = user_said(&mock, &rewrite_prompt("Where is my order?")).await?;
    let expected: Vec<String> = (1..=5).map(|n| format!("<r{n}>[{n}] Where is my order?</r{n}>")).collect();
    assert_eq!(said, expected.join(" "));
    Ok(())
}

#[tokio::test]
async fn the_rewriter_markers_answer_with_no_tags_or_only_two() -> TestResult {
    let mock = Mock::start().await?;
    let bad = user_said(&mock, &rewrite_prompt("Hi [[mock-paraphrase:bad]]")).await?;
    assert!(!bad.contains("<r1>"), "{bad}");
    let short = user_said(&mock, &rewrite_prompt("Hi [[mock-paraphrase:short]]")).await?;
    assert!(short.contains("<r2>") && !short.contains("<r3>"), "{short}");
    Ok(())
}
