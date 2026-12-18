use serde_json::{Value, json};

use super::super::{AiTurns, AnthropicTurns, GeminiTurns, OpenaiResponsesTurns};
use super::row as line_text;

fn rows(turns: &dyn AiTurns, conversation: &Value) -> Vec<String> {
    turns.lines(conversation.as_array().unwrap()).iter().map(line_text).collect()
}

/// The rows every format gives for the same exchange: a question, a call, its result, an answer.
const EXPECTED: [&str; 4] = [
    "user: Where is order 4411?",
    "assistant → lookupOrder {\"orderId\":\"4411\"}",
    "tool lookupOrder: {\"status\":\"shipped\"}",
    "assistant: It shipped yesterday.",
];

#[test]
fn anthropic_reads_text_tool_use_and_tool_result_blocks_and_skips_thinking() {
    let messages = json!([
        {"role": "user", "content": "Where is order 4411?"},
        {"role": "assistant", "content": [
            {"type": "thinking", "thinking": "look it up", "signature": "s"},
            {"type": "tool_use", "id": "tu1", "name": "lookupOrder", "input": {"orderId": "4411"}}
        ]},
        {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "tu1", "content": "{\"status\":\"shipped\"}"}]},
        {"role": "assistant", "content": [{"type": "text", "text": "It shipped yesterday."}]}
    ]);
    assert_eq!(rows(&AnthropicTurns, &messages), EXPECTED);
}

#[test]
fn gemini_reads_text_function_call_and_function_response_parts() {
    let contents = json!([
        {"role": "user", "parts": [{"text": "Where is order 4411?"}]},
        {"role": "model", "parts": [{"functionCall": {"name": "lookupOrder", "args": {"orderId": "4411"}}}]},
        {"role": "user", "parts": [{"functionResponse": {"name": "lookupOrder", "response": {"status": "shipped"}}}]},
        {"role": "model", "parts": [{"text": "It shipped yesterday."}]}
    ]);
    assert_eq!(rows(&GeminiTurns, &contents), EXPECTED);
}

#[test]
fn openai_responses_reads_messages_function_calls_and_their_outputs_and_skips_reasoning() {
    let input = json!([
        {"role": "user", "content": "Where is order 4411?"},
        {"type": "reasoning", "summary": []},
        {"type": "function_call", "call_id": "fc1", "name": "lookupOrder", "arguments": "{\"orderId\":\"4411\"}"},
        {"type": "function_call_output", "call_id": "fc1", "output": "{\"status\":\"shipped\"}"},
        {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "It shipped yesterday."}]}
    ]);
    assert_eq!(rows(&OpenaiResponsesTurns, &input), EXPECTED);
}
