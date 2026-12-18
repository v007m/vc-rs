use vc_model::{AiFormatName, AiSpec, Part, Path, Program, Segment, Template};

use crate::testing::{feed_api as api, feed_program as compiled};

/// An `openai-chat` file default: an api that inherits it, one that prices it by name, one that
/// switches to `anthropic`, one that turns it off, and a `websocket` api it does not reach.
const DEFAULTED: &str = "\
baseUrl: ${var.apiUrl}
vars: {model: claude-sonnet-4-5}
ai: {format: openai-chat}
apis:
  - id: chat
    method: POST
    path: /v1/chat/completions
  - id: priced
    method: POST
    path: /v1/chat/completions
    ai: {price: gpt-4o-mini}
  - id: claude
    type: sse
    method: POST
    path: /v1/messages
    ai: {format: anthropic, price: '${var.model}'}
  - id: models
    path: /v1/models
    ai: false
  - id: live
    type: websocket
    path: /live
";

/// A `custom` api with every path, and one with only `text`.
const CUSTOM: &str = "\
baseUrl: ${var.apiUrl}
apis:
  - id: ask
    method: POST
    path: /ask
    ai:
      format: custom
      price: o3-mini
      paths:
        text: answer
        finishReason: status
        contexts: sources[*].text
        model: meta.model
        toolCalls: {each: 'steps[*]', name: tool, args: input, id: callId}
        usage:
          inputTokens: meta.in
          outputTokens: meta.out
          cachedTokens: meta.cached
          cacheWriteTokens: meta.cacheWrite
          reasoningTokens: meta.reasoning
  - id: plain
    method: POST
    path: /plain
    ai: {format: custom, paths: {text: '$.data[0].text'}}
";

fn format(program: &Program, id: &str) -> Option<AiFormatName> {
    api(program, id).ai.as_ref().map(|ai| ai.format)
}

fn literal(template: Option<&Template>) -> &str {
    let [Part::Literal(text)] = template.unwrap().parts.as_slice() else { panic!("{template:?}") };
    text
}

fn keys(words: &[&str]) -> Path {
    Path { segments: words.iter().map(|word| key(word)).collect() }
}

fn key(word: &str) -> Segment {
    if word == "*" { Segment::All } else { Segment::Key((*word).to_owned()) }
}

#[test]
fn an_api_reads_its_files_block_under_its_own_keys() {
    let program = compiled(DEFAULTED);
    let chat = api(&program, "chat").ai.as_ref().unwrap();
    assert_eq!(*chat, AiSpec { format: AiFormatName::OpenaiChat, price: None, paths: None, plugin: None });
    let priced = api(&program, "priced").ai.as_ref().unwrap();
    assert_eq!(priced.format, AiFormatName::OpenaiChat, "the file's format, under the api's price");
    assert_eq!(literal(priced.price.as_ref()), "gpt-4o-mini");
    let claude = api(&program, "claude").ai.as_ref().unwrap();
    assert_eq!(claude.format, AiFormatName::Anthropic, "the api's format wins");
    assert!(
        claude
            .price
            .as_ref()
            .is_some_and(|price| price.parts.len() == 1 && !matches!(price.parts[0], Part::Literal(_)))
    );
}

#[test]
fn ai_false_and_a_type_that_reads_no_answer_leave_it_unset() {
    let program = compiled(DEFAULTED);
    assert_eq!(format(&program, "models"), None);
    assert_eq!(format(&program, "live"), None, "a `websocket` api does not read its file's block");
}

#[test]
fn an_api_without_any_block_has_none() {
    let program = compiled("baseUrl: ${var.apiUrl}\napis:\n  - id: chat\n    path: /chat\n");
    assert_eq!(format(&program, "chat"), None);
}

#[test]
fn custom_paths_are_read_as_body_match_paths() {
    let program = compiled(CUSTOM);
    let ask = api(&program, "ask").ai.as_ref().unwrap();
    assert_eq!(ask.format, AiFormatName::Custom);
    assert_eq!(literal(ask.price.as_ref()), "o3-mini");
    let paths = ask.paths.as_ref().unwrap();
    assert_eq!(paths.text, keys(&["answer"]));
    assert_eq!(paths.finish_reason, Some(keys(&["status"])));
    assert_eq!(paths.contexts, Some(keys(&["sources", "*", "text"])));
    assert_eq!(paths.model, Some(keys(&["meta", "model"])));
}

#[test]
fn custom_tool_call_and_usage_paths_are_read() {
    let program = compiled(CUSTOM);
    let paths = api(&program, "ask").ai.as_ref().unwrap().paths.clone().unwrap();
    let calls = paths.tool_calls.as_ref().unwrap();
    assert_eq!((&calls.each, &calls.name, &calls.args), (&keys(&["steps", "*"]), &keys(&["tool"]), &keys(&["input"])));
    assert_eq!(calls.id, Some(keys(&["callId"])));
    let usage = &paths.usage;
    assert_eq!(usage.input_tokens, Some(keys(&["meta", "in"])));
    assert_eq!(usage.output_tokens, Some(keys(&["meta", "out"])));
    assert_eq!(usage.cached_tokens, Some(keys(&["meta", "cached"])));
    assert_eq!(usage.cache_write_tokens, Some(keys(&["meta", "cacheWrite"])));
    assert_eq!(usage.reasoning_tokens, Some(keys(&["meta", "reasoning"])));
}

#[test]
fn a_custom_path_may_start_with_the_root_and_leaves_the_rest_unset() {
    let program = compiled(CUSTOM);
    let paths = api(&program, "plain").ai.as_ref().unwrap().paths.clone().unwrap();
    let data = Path { segments: vec![key("data"), Segment::Index(0), key("text")] };
    assert_eq!(paths.text, data, "`$` is the body itself (D860)");
    assert_eq!((paths.finish_reason, paths.contexts, paths.model, paths.tool_calls), (None, None, None, None));
    assert_eq!(paths.usage, vc_model::UsagePaths::default());
}

#[test]
fn a_files_custom_paths_reach_only_the_apis_that_keep_custom() {
    let apis = "\
baseUrl: ${var.apiUrl}
ai: {format: custom, paths: {text: answer}}
apis:
  - id: ask
    method: POST
    path: /ask
  - id: chat
    method: POST
    path: /chat
    ai: {format: openai-chat}
";
    let program = compiled(apis);
    let ask = api(&program, "ask").ai.as_ref().unwrap();
    assert_eq!(ask.paths.as_ref().map(|paths| &paths.text), Some(&keys(&["answer"])));
    let chat = api(&program, "chat").ai.as_ref().unwrap();
    assert_eq!((chat.format, chat.paths.as_ref()), (AiFormatName::OpenaiChat, None));
}
