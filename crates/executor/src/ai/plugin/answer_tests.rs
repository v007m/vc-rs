use serde_json::{Value, json};

use super::answer;
use crate::ai::{AiAnswer, AiUsage};

fn read(result: &Value) -> Result<AiAnswer, (Option<String>, String)> {
    answer(("gemini-array", "geminiArray"), result).map_err(|failure| (failure.code, failure.message))
}

#[test]
fn every_field_of_an_answer_is_read_and_normalised_as_the_built_ins_are() {
    let result = json!({
        "text": "echo: hi",
        "toolCalls": [
            {"id": "c1", "name": "lookup", "args": "{\"q\": \"hi\"}"},
            {"name": "now", "args": ""},
            {"name": "raw", "args": {"n": 1}},
        ],
        "contexts": [{"doc": 1}],
        "finishReason": "STOP",
        "model": "gemini-2.5-flash",
        "usage": {"inputTokens": 3, "outputTokens": 2, "cachedTokens": null, "reasoningTokens": 1},
        "logprobs": [{"token": "echo", "logprob": -0.1, "top_logprobs": []}],
        "vectors": [[0.1, 0.2]],
        "cost": 99,
        "extra": true,
    });
    let answer = read(&result).unwrap();
    assert_eq!(answer.text, "echo: hi");
    let calls: Vec<_> =
        answer.tool_calls.iter().map(|call| (call.id.as_deref(), call.name.as_str(), &call.args)).collect();
    assert_eq!(
        calls,
        [(Some("c1"), "lookup", &json!({"q": "hi"})), (None, "now", &json!({})), (None, "raw", &json!({"n": 1}))]
    );
    assert_eq!(answer.contexts, [json!({"doc": 1})]);
    assert_eq!(answer.finish_reason.as_deref(), Some("stop"), "STOP is normalised");
    assert_eq!(answer.model.as_deref(), Some("gemini-2.5-flash"));
    let usage =
        AiUsage { input_tokens: Some(3), output_tokens: Some(2), reasoning_tokens: Some(1), ..AiUsage::default() };
    assert_eq!(answer.usage, usage);
    assert_eq!(answer.logprobs.as_ref().map(Vec::len), Some(1), "read as OpenAI's");
    assert_eq!(answer.vectors, [vec![0.1, 0.2]]);
    assert_eq!(read(&json!({})).unwrap(), AiAnswer::default(), "every field may be left out; `cost` is ignored");
}

#[test]
fn a_mismatch_is_v5143_in_the_built_in_formats_wording() {
    let mismatch = json!({"mismatch": {"path": "body[0].candidates", "expected": "a list of candidates", "message": "quota exceeded"}});
    assert_eq!(
        read(&mismatch).unwrap_err(),
        (
            Some("V5143".to_owned()),
            "The response does not fit `ai.format: gemini-array`: `body[0].candidates`: expected a list of \
             candidates; the provider said: quota exceeded"
                .to_owned()
        )
    );
    let plain = json!({"mismatch": {"path": "body", "expected": "a list"}});
    assert!(read(&plain).unwrap_err().1.ends_with("`body`: expected a list"));
}

#[test]
fn anything_that_is_not_an_answer_is_v5158_naming_the_field() {
    let cases = [
        (json!([1]), "it is a list, not an object"),
        (json!({"text": 3}), "`text` is a number, not text"),
        (json!({"toolCalls": [{"name": "a"}, {"args": {}}]}), "`toolCalls[1].name` is not text"),
        (json!({"toolCalls": [{"name": "a", "id": 4}]}), "`toolCalls[0].id` is a number, not text"),
        (json!({"toolCalls": {}}), "`toolCalls` is a map, not a list"),
        (json!({"contexts": "x"}), "`contexts` is text, not a list"),
        (json!({"usage": {"outputTokens": -1}}), "`usage.outputTokens` is not a whole number"),
        (json!({"usage": 2}), "`usage` is a number, not a map"),
        (json!({"vectors": [[0.1, "x"]]}), "`vectors[0]` is not a list of numbers"),
        (json!({"logprobs": "x"}), "`logprobs` is not a list of `{token, logprob, top_logprobs}`"),
        (json!({"finishReason": false}), "`finishReason` is a bool, not text"),
        (json!({"mismatch": {"expected": "x"}}), "`mismatch.path` is not text"),
        (json!({"mismatch": "x"}), "`mismatch` is text, not a map"),
    ];
    for (result, why) in cases {
        let (code, message) = read(&result).unwrap_err();
        assert_eq!(code.as_deref(), Some("V5158"), "{result}");
        assert_eq!(message, format!("plugin `geminiArray`'s `format/read` answer is not an answer: {why}"));
    }
}
