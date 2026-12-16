//! `ai` apis (D1171–D1180) against the mock's model routes: `expect.ai` judges the answer's text,
//! tool calls, finish reason and usage, whole or streamed, `save` reads `response.ai`, a 2xx
//! answer the format cannot read fails with V5143 while any other status is left to the status
//! check, a stream's token timings and the output rate are read and checked (D1175), and a
//! secret the model repeats is masked in the output and the reports and kept from the history
//! with the bodies. An answer's `cost` is its usage at the built-in or the config's prices, and
//! one without a price warns V5144 (D1176).

use std::process::Output;

use vc_mock_server::MockServer;

use crate::redaction::{assert_hidden, files, history_text};
use crate::{CONFIG, Project, said};

/// `assistant#chat` (`openai-chat`, whole), `assistant#claude` (Anthropic, streamed),
/// `assistant#thinker` and `assistant#counter` (Anthropic, streamed 20ms apart; the first
/// reasons first, the second answers in 6 tokens), `assistant#broken` (`openai-chat`,
/// `?break=shape`) and `assistant#lost` (a route the mock lacks).
const APIS: &str = "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: chat
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4o-mini, messages: [{role: user, content: hello world}]}
  - id: claude
    type: sse
    method: POST
    path: /v1/messages
    ai: {format: anthropic}
    body: {model: claude-haiku-4-5, max_tokens: 64, stream: true, messages: [{role: user, content: hello there}]}
  - id: thinker
    type: sse
    method: POST
    path: /v1/messages
    query: {delay: '20'}
    ai: {format: anthropic}
    body: {model: claude-sonnet-4-5-thinking, max_tokens: 64, stream: true, messages: [{role: user, content: hello there}]}
  - id: counter
    type: sse
    method: POST
    path: /v1/messages
    query: {delay: '20'}
    ai: {format: anthropic}
    body: {model: claude-haiku-4-5, max_tokens: 64, stream: true, messages: [{role: user, content: count one two three four}]}
  - id: broken
    method: POST
    path: /v1/chat/completions
    query: {break: shape}
    body: {model: gpt-4o-mini, messages: [{role: user, content: hello}]}
  - id: lost
    method: POST
    path: /v1/missing
    body: {model: gpt-4o-mini, messages: [{role: user, content: hello}]}
";

/// Runs `tests` over [`APIS`] with `config` against a mock of its own; gives the output and the
/// project.
async fn run(config: (&str, &str), tests: &str, args: &[&str]) -> (Output, Project) {
    let server = MockServer::start().await.unwrap();
    let files = [config, ("services/assistant/assistant.api.yaml", APIS), ("services/assistant/ask.test.yaml", tests)];
    let project = Project::new(&files);
    let output = project.run(&server.base_url(), args).output().unwrap();
    (output, project)
}

#[tokio::test(flavor = "multi_thread")]
async fn expect_ai_judges_the_text_tool_calls_finish_and_usage_and_save_reads_the_answer() {
    let tests = "\
tests:
  - id: echoesTheAnswerBack
    steps:
      - call: assistant#chat
        expect:
          ai: {text: 'echo: hello world', finishReason: stop, usage.outputTokens: 3, usage.inputTokens: 2}
        save: {reply: '${response.ai.text}'}
      - call: assistant#chat
        body: {model: gpt-4o-mini, messages: [{role: user, content: '${var.reply}'}]}
        expect:
          ai: {text: 'echo: echo: hello world'}
  - id: callsTheTool
    call: assistant#chat
    body: {model: gpt-4o-mini, tools: [{type: function, function: {name: lookup}}], messages: [{role: user, content: weather}]}
    expect:
      ai: {'toolCalls[0].name': lookup, 'toolCalls[0].args.q': weather, text: '', finishReason: tool_calls}
  - id: streamsTheAnswer
    call: assistant#claude
    expect:
      ai: {text: 'echo: hello there', finishReason: stop, usage.outputTokens: 3}
";
    let (output, _) = run(CONFIG, tests, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let wrong = tests.replace("usage.outputTokens: 3, usage.inputTokens: 2", "usage.outputTokens: 4");
    let (output, _) = run(CONFIG, &wrong, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("expect.ai.usage.outputTokens"), "{shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_2xx_answer_that_does_not_fit_fails_with_v5143_and_another_status_is_left_to_the_status_check() {
    let tests =
        "tests:\n  - id: readsTheAnswer\n    call: assistant#broken\n    expect:\n      ai: {text: 'echo: hello'}\n";
    let (output, _) = run(CONFIG, tests, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("V5143"), "{shown}");
    assert!(shown.contains("does not fit `ai.format: openai-chat`: `body.choices[0].message`"), "{shown}");
    let missing = "tests:\n  - id: readsNoAnswer\n    call: assistant#lost\n    expect:\n      status: 404\n";
    let (output, _) = run(CONFIG, missing, &[]).await;
    assert_eq!(output.status.code(), Some(0), "a 404 is not read as an answer: {}", said(&output));
    let unexpected = missing.replace("    expect:\n      status: 404\n", "");
    let (output, _) = run(CONFIG, &unexpected, &[]).await;
    let shown = said(&output);
    assert!(shown.contains("V5101") && !shown.contains("V5143"), "the status check fails it: {shown}");
}

/// The token timings and rates of each api, checked; the thinker's first token is its
/// reasoning, the counter's 6 tokens come 20ms apart, and the whole answer's rate is its 3
/// tokens over `timing.total`.
const SPEEDS: &str = "\
tests:
  - id: reasonsBeforeAnswering
    call: assistant#thinker
    expect:
      timing: {firstToken: {$gt: 0ms}, firstAnswerToken: {$gte: 40ms}}
      cel: {reasonsFirst: 'response.timing.firstToken < response.timing.firstAnswerToken'}
      ai: {usage.outputTokens: 5}
  - id: streamsEachToken
    call: assistant#counter
    expect:
      timing: {firstToken: {$gt: 0ms}, perToken: {$between: [15ms, 60ms]}}
      rate: {outputTokens: {$gt: 0}}
      cel: {ratesTheGaps: 'response.rate.outputTokens * response.timing.perToken > 999.0 && response.rate.outputTokens * response.timing.perToken < 1001.0'}
  - id: answersInOneToken
    call: assistant#claude
    body: {model: claude-haiku-4-5, max_tokens: 64, stream: true, messages: [{role: user, content: ' '}]}
    expect:
      ai: {text: 'echo:', usage.outputTokens: 1}
      cel: {noGaps: 'response.timing.perToken == null && response.rate.outputTokens == null'}
  - id: ratesTheWholeAnswer
    call: assistant#chat
    expect:
      rate: {outputTokens: {$gt: 0}}
      cel:
        overTheTotal: 'response.rate.outputTokens * response.timing.total > 2999.0 && response.rate.outputTokens * response.timing.total < 3001.0'
        noTokenTimings: '!has(response.timing.firstToken)'
";

#[tokio::test(flavor = "multi_thread")]
async fn a_stream_s_token_timings_and_the_output_rate_are_read_and_checked() {
    let (output, _) = run(CONFIG, SPEEDS, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let slow = SPEEDS.replace(
        "rate: {outputTokens: {$gt: 0}}\n      cel: {ratesTheGaps",
        "rate: {outputTokens: {$gt: 100000}}\n      cel: {ratesTheGaps",
    );
    let (output, _) = run(CONFIG, &slow, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("expect.rate.outputTokens"), "{shown}");
}

const SECRET: &str = "Sx7Q-9vLk-Tz3W-8pRn-Mq2D";

/// A `redact.rules` regex that masks [`SECRET`], and the history keeping `bodies`.
fn masking(bodies: &str) -> String {
    format!(
        "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {{baseUrl: 'http://x'}}\n\
         redact: {{rules: [{{regex: 'Sx7Q-[0-9A-Za-z-]{{19}}'}}]}}\nhistory: {{bodies: {bodies}}}\n"
    )
}

/// The model repeats the secret; a failed `expect.ai.text` check quotes it.
const REPEATED: &str = "\
tests:
  - id: repeatsTheKey
    call: assistant#chat
    body: {model: gpt-4o-mini, messages: [{role: user, content: key Sx7Q-9vLk-Tz3W-8pRn-Mq2D}]}
    expect:
      ai: {text: nothing, finishReason: stop}
";

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_in_the_answer_is_masked_in_the_output_and_reports_and_gone_with_the_bodies() {
    let config = masking("all");
    let (output, project) = run(("vibranium.config.yaml", &config), REPEATED, &["--report", "ctrf,html"]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("echo: key ••••"), "the answer is masked: {shown}");
    let history = history_text(&project.path().join(".vibranium/history.db"));
    assert!(history.contains("echo: key ••••"), "the body is kept, masked");
    let mut seen = vec![("history.db rows".to_owned(), history), ("vc output".to_owned(), shown)];
    files(project.path().join(".vibranium").as_path(), &mut seen);
    assert_hidden(&seen, &[SECRET]);

    let config = masking("none");
    let passing = REPEATED.replace("text: nothing, ", "");
    let (output, project) = run(("vibranium.config.yaml", &config), &passing, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let history = history_text(&project.path().join(".vibranium/history.db"));
    assert!(!history.contains("echo: key"), "no body, no answer: {history}");
    assert_hidden(&[("history.db rows".to_owned(), history)], &[SECRET]);
}

/// Each answer's `cost`: `gpt-4o-mini`'s 2 input and 3 output tokens, and `claude-haiku-4-5`'s
/// 10 input tokens (3 fresh, 4 cached, 3 cache-written) and 11 output tokens, each at its rate.
const COSTS: &str = "\
tests:
  - id: pricesTheAnswer
    call: assistant#chat
    expect:
      ai: {cost: 0.0000021, usage.inputTokens: 2, usage.outputTokens: 3}
  - id: pricesTheCacheAtItsRates
    call: assistant#claude
    query: {cached: '4', cacheWrite: '3'}
    body: {model: claude-haiku-4-5, max_tokens: 64, stream: true, messages: [{role: user, content: one two three four five six seven eight nine ten}]}
    expect:
      ai: {cost: 0.00006215, usage.cachedTokens: 4, usage.cacheWriteTokens: 3, usage.outputTokens: 11}
";

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_s_cost_is_its_usage_at_its_model_s_prices_and_the_config_s_win() {
    let (output, _) = run(CONFIG, COSTS, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let config = format!("{}ai:\n  prices:\n    gpt-4o-mini: {{input: 1, output: 2}}\n", CONFIG.1);
    let (output, _) = run(("vibranium.config.yaml", &config), COSTS, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("expected 2.1e-6, got 8e-6"), "2 at $1 and 3 at $2 per 1M: {shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_without_a_price_has_a_null_cost_and_warns_v5144() {
    let tests = "\
tests:
  - id: answersFromAnUnpricedModel
    call: assistant#chat
    body: {model: acme-large, messages: [{role: user, content: hello}]}
    expect:
      ai: {text: 'echo: hello'}
      cel: {unpriced: 'response.ai.cost == null'}
";
    let (output, _) = run(CONFIG, tests, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(0), "a warning does not fail the call: {shown}");
    assert!(shown.contains("V5144") && shown.contains("no price for `acme-large`"), "{shown}");
}
