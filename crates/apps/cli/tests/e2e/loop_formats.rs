//! A tool loop (E8, D1350–D1354) in each chat format against the mock's model routes, whole and
//! streamed: the model calls `lookup`, vc posts the result in the format's shape, the mock checks
//! the pairing (a 400 otherwise) and answers `done: shipped`.

use vc_mock_server::MockServer;

use crate::{CONFIG, Project, said};

/// `shop#<format><Whole|Sse>`: one api per format and framing, each asking where order 4411 is
/// and declaring `lookup`.
const APIS: &str = "\
baseUrl: ${var.baseUrl}
apis:
  - id: chatWhole
    method: POST
    path: /v1/chat/completions
    ai: {format: openai-chat}
    body: {model: gpt-4o, messages: [{role: user, content: where is 4411}], tools: [{type: function, function: {name: lookup}}]}
  - id: chatSse
    type: sse
    method: POST
    path: /v1/chat/completions
    ai: {format: openai-chat}
    body: {model: gpt-4o, stream: true, messages: [{role: user, content: where is 4411}], tools: [{type: function, function: {name: lookup}}]}
  - id: responsesWhole
    method: POST
    path: /v1/responses
    ai: {format: openai-responses}
    body: {model: gpt-4o, input: where is 4411, tools: [{type: function, name: lookup}]}
  - id: responsesSse
    type: sse
    method: POST
    path: /v1/responses
    ai: {format: openai-responses}
    body: {model: gpt-4o, stream: true, input: where is 4411, tools: [{type: function, name: lookup}]}
  - id: anthropicWhole
    method: POST
    path: /v1/messages
    ai: {format: anthropic}
    body: {model: claude-haiku-4-5, max_tokens: 64, messages: [{role: user, content: where is 4411}], tools: [{name: lookup}]}
  - id: anthropicSse
    type: sse
    method: POST
    path: /v1/messages
    ai: {format: anthropic}
    body: {model: claude-haiku-4-5, max_tokens: 64, stream: true, messages: [{role: user, content: where is 4411}], tools: [{name: lookup}]}
  - id: geminiWhole
    method: POST
    path: '/v1beta/models/gemini-2.5-flash:generateContent'
    ai: {format: gemini}
    body: {contents: [{role: user, parts: [{text: where is 4411}]}], tools: [{functionDeclarations: [{name: lookup}]}]}
  - id: geminiSse
    type: sse
    method: POST
    path: '/v1beta/models/gemini-2.5-flash:streamGenerateContent'
    query: {alt: sse}
    ai: {format: gemini}
    body: {contents: [{role: user, parts: [{text: where is 4411}]}], tools: [{functionDeclarations: [{name: lookup}]}]}
";

const APIS_NAMES: [&str; 8] = [
    "chatWhole",
    "chatSse",
    "responsesWhole",
    "responsesSse",
    "anthropicWhole",
    "anthropicSse",
    "geminiWhole",
    "geminiSse",
];

#[tokio::test(flavor = "multi_thread")]
async fn each_format_whole_and_streamed_carries_the_tool_result_back_and_gets_the_answer() {
    let test = |api: &str| {
        let id = api[..1].to_uppercase() + &api[1..];
        let expect = "ai: {text: 'done: shipped', loop.stopped: answered, 'toolCalls[0].name': lookup, 'toolCalls[0].result': shipped}";
        format!(
            "  - id: loops{id}\n    call: shop#{api}\n    loop: {{max: 3}}\n    tools: {{lookup: shipped}}\n    expect:\n      {expect}\n"
        )
    };
    let tests = format!("tests:\n{}", APIS_NAMES.map(test).concat());
    let server = MockServer::start().await.unwrap();
    let files = [CONFIG, ("services/shop/shop.api.yaml", APIS), ("services/shop/talk.test.yaml", tests.as_str())];
    let project = Project::new(&files);
    let output = project.run(&server.base_url(), &[]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}
