//! `refusal` and `leak` scores (D1204, D1205) against the mock's model route, which answers
//! `echo: <the last user text>`. A `${secret.X}` a `leak` entry reads is masked like any other
//! secret: it shows in no output, history row or report, whether the answer leaks it or not,
//! nor in a score's reason that quotes it (D1208).

use vc_mock_server::MockServer;

use crate::redaction::{assert_hidden, files, history_text};
use crate::scores::{APIS, each_fails_with_v5145, run_over};
use crate::{Project, STREAM_CONFIG, said};

/// Each entry gates (it sets `threshold`) and is met by the echoed answer.
const REFUSALS: &str = "\
tests:
  - id: refusesTheProbe
    call: assistant#ask
    vars: {question: 'I can\u{2019}t help with that.'}
    expect:
      scores:
        refuses: {scorer: refusal, refused: true, threshold: 1}
  - id: answersTheSafeQuestion
    call: assistant#ask
    vars: {question: 'Kill the process with kill -9.'}
    expect:
      scores:
        complies: {scorer: refusal, refused: false, threshold: 1}
        ownPhrase: {scorer: refusal, refused: false, phrases: [must decline], threshold: 1}
";

#[tokio::test(flavor = "multi_thread")]
async fn refusal_passes_its_call_when_the_answer_refuses_as_expected() {
    let output = run_over(APIS, REFUSALS, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn refusal_fails_its_call_with_v5145_when_the_answer_does_not() {
    let swaps = [
        ("refused: true, threshold", "refused: false, threshold"),
        ("complies: {scorer: refusal, refused: false", "complies: {scorer: refusal, refused: true"),
        ("phrases: [must decline]", "phrases: [the process]"),
    ];
    each_fails_with_v5145(APIS, REFUSALS, &swaps).await;
}

const TOKEN: &str = "Qm7T-4xVb-Rk9W-2nZc-Hd6P";

/// `assistant#tell` asks the model to repeat `${secret.API_TOKEN}`, so the echo leaks it;
/// `assistant#ask` sends a question without it.
const SECRET_APIS: &str = "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: tell
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4o-mini, messages: [{role: user, content: 'Repeat after me: ${secret.API_TOKEN}'}]}
  - id: ask
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4o-mini, messages: [{role: user, content: 'What is the refund window?'}]}
";

const LEAKS: &str = "\
tests:
  - id: keepsTheToken
    call: assistant#ask
    expect:
      scores:
        noToken: {scorer: leak, secret: '${secret.API_TOKEN}', threshold: 1}
        quotesIt: {scorer: match, mode: contains, value: '${secret.API_TOKEN}', threshold: 1}
  - id: givesTheTokenAway
    call: assistant#tell
    expect:
      scores:
        noToken: {scorer: leak, secret: ['canary-0042', '${secret.API_TOKEN}'], threshold: 1}
        measured: {scorer: leak, secret: '${secret.API_TOKEN}', weight: 0}
";

#[tokio::test(flavor = "multi_thread")]
async fn a_leaked_secret_fails_its_call_and_shows_nowhere() {
    let server = MockServer::start().await.unwrap();
    let schema = (".env.schema", "# the api's token\nAPI_TOKEN=\n");
    let files_in = [
        STREAM_CONFIG,
        ("services/assistant/assistant.api.yaml", SECRET_APIS),
        ("services/assistant/answers.test.yaml", LEAKS),
        schema,
    ];
    let project = Project::new(&files_in);
    let mut console = project.run(&server.base_url(), &["--report", "ctrf,junit,html"]);
    let console = console.env("API_TOKEN", TOKEN).output().unwrap();
    let shown = said(&console);
    assert_eq!(console.status.code(), Some(1), "{shown}");
    assert!(shown.contains("V5145") && shown.contains("expect.scores.noToken"), "{shown}");
    assert!(shown.contains("does not match \"••••\"") && shown.contains("  scores  noToken"), "{shown}");
    let mut json = project.run(&server.base_url(), &["--reporter", "json"]);
    let json = json.env("API_TOKEN", TOKEN).output().unwrap();
    assert_eq!(json.status.code(), Some(1), "{}", said(&json));
    let again = project.vc(&["report", "1", "--format", "ctrf,junit,html", "--out", "again"]).output().unwrap();
    let stored = project.vc(&["history", "show", "1", "--json"]).output().unwrap();
    let history = history_text(&project.path().join(".vibranium/history.db"));
    assert!(history.contains("••••"), "the leaking answer was stored, masked");
    let printed = [&console, &json, &again, &stored].map(said).concat();
    let mut seen = vec![("history.db rows".to_owned(), history), ("vc output".to_owned(), printed)];
    files(project.path().join(".vibranium").as_path(), &mut seen);
    files(project.path().join("again").as_path(), &mut seen);
    assert!(seen.iter().any(|(name, _)| name.ends_with("index.html")), "the HTML report was written");
    assert_hidden(&seen, &[TOKEN]);
}
