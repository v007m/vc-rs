//! Masking in a tool loop (D1367, D1382): a `${secret.X}` in a tool's result goes to the model as
//! it is, and the model's answer echoes it, yet it shows in no output: the console's transcript,
//! the JSON lines, the history and the CTRF, `JUnit` and HTML reports, as written and as `vc report`
//! writes them again. Nor does it when a conversation breaks off mid-way (the mock drops the
//! second turn), after a warning that names a tool called as the secret.

use vc_mock_server::MockServer;

use crate::loop_tools::{CONFIG, SUPPORT};
use crate::redaction::{assert_hidden, files, history_text};
use crate::{Project, events, of_kind, said};

const TOKEN: &str = "Zq7W-4mLp-8vRt-2nXc-Kd5H";

/// `brittle#agent`: declares one tool, named as the secret, and its second turn breaks off.
const BRITTLE: (&str, &str) = (
    "services/brittle/brittle.api.yaml",
    "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: agent
    method: POST
    path: /v1/chat/completions
    query: {break: again}
    body: {model: gpt-4o, messages: [{role: user, content: hi}], tools: [{type: function, function: {name: '${secret.TOOL_TOKEN}'}}]}
",
);

const TESTS: &str = "\
tests:
  - id: echoesTheToken
    call: support#agent
    loop: {max: 3}
    tools: {lookupOrder: {result: 'token ${secret.TOOL_TOKEN}'}}
    expect:
      ai: {text: nope}
  - id: breaksOff
    call: brittle#agent
    loop: {max: 3}
    tools: {lookupOrder: shipped}
";

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_in_a_tool_result_reaches_the_model_and_no_output() {
    let server = MockServer::start().await.unwrap();
    let schema = (".env.schema", "# @sensitive\nTOOL_TOKEN=\n");
    let project = Project::new(&[CONFIG, SUPPORT, BRITTLE, schema, ("services/support/talk.test.yaml", TESTS)]);
    let reports = ["--report", "ctrf,junit,html"];
    let console = project.run(&server.base_url(), &reports).env("TOOL_TOKEN", TOKEN).output().unwrap();
    assert_eq!(console.status.code(), Some(1), "{}", said(&console));
    let json = project.run(&server.base_url(), &["--reporter", "json"]).env("TOOL_TOKEN", TOKEN).output().unwrap();
    let again = project.vc(&["report", "1", "--format", "ctrf,junit,html", "--out", "again"]).output().unwrap();
    assert_eq!(again.status.code(), Some(0), "{}", said(&again));

    let sent = server.requests().await.unwrap();
    assert!(sent.iter().any(|recorded| recorded.body.to_string().contains(TOKEN)), "the model got the result as it is");
    let shown = said(&console);
    assert!(shown.contains("token ••••") && shown.contains("tool       lookupOrder ← token ••••"), "{shown}");
    let all = events(&json.stdout);
    let warned = of_kind(&all, "warned").into_iter().filter(|event| event["warning"]["code"] == "V5154").count();
    assert!(warned > 0, "the call of the tool named as the secret warned: {}", said(&json));
    let broke = of_kind(&all, "testFinished").into_iter().find(|event| event["test"] == "support.talk#breaksOff");
    assert_eq!(broke.map(|event| event["status"].clone()), Some("failed".into()), "{}", said(&json));
    let conversed = of_kind(&all, "conversed");
    assert!(conversed.iter().any(|event| event["transcript"]["stopped"] == "error"), "{}", said(&json));

    let history = history_text(&project.path().join(".vibranium/history.db"));
    let mut seen = vec![("history.db rows".to_owned(), history), ("vc output".to_owned(), shown + &said(&json))];
    files(project.path().join(".vibranium").as_path(), &mut seen);
    files(project.path().join("again").as_path(), &mut seen);
    assert!(seen.iter().any(|(name, _)| name.ends_with("index.html")), "the HTML report was written");
    assert!(seen.iter().any(|(name, _)| name.ends_with("junit.xml")), "the JUnit report was written");
    assert_hidden(&seen, &[TOKEN]);
}
