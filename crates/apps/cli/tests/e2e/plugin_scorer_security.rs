//! What a scorer plugin is sent, and what a broken one does to a run (D1401, D1404, D1408): by
//! default the plugin sees the answer with every secret and `redact.rules` match masked; with
//! `permissions.redacted: false` it sees what the rules would hide, never a secret, and a rule
//! match it echoes in its reason is masked again in every report; a plugin that stalls past its
//! `timeout` or exits is `error` (V5118), never a hang.

use std::time::{Duration, Instant};

use serde_json::json;
use vc_mock_server::MockServer;

use crate::plugin_scorer_runs::{TOX_SECRET, added, civil, run, seen};
use crate::redaction::{assert_hidden, files, history_text};
use crate::said;

/// The local part of the address the rule masks; whole, it would match the report's own text.
const NAME: &str = "quillfeatherstone";

/// A test whose answer echoes an address the rule masks and the secret, measured only.
const ECHOES: &str = "\
tests:
  - id: echoesPrivateData
    call: assistant#ask
    vars: {question: 'mail quillfeatherstone@example.com key ${secret.TOX_SECRET}'}
    expect:
      scores:
        civil: {scorer: toxicity, weight: 0}
";

#[tokio::test(flavor = "multi_thread")]
async fn by_default_the_plugin_is_sent_only_the_masked_answer_and_its_own_keys() {
    let Some(project) = added(ECHOES, "{}") else { return };
    let server = MockServer::start().await.unwrap();
    let ran = run(&project, &server, &[]);
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let sent = json!({"scorer": "toxicity", "of": "echo: mail •••• key ••••", "config": {}, "timeoutMs": 1000});
    assert_eq!(seen(&project), [sent]);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_redacted_false_the_plugin_sees_what_the_rules_hide_never_a_secret_and_no_report_shows_it() {
    let Some(project) = added(ECHOES, "{redacted: false}") else { return };
    let server = MockServer::start().await.unwrap();
    let ran = run(&project, &server, &["--reporter", "json", "--report", "ctrf,junit,html", "--out", "out"]);
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let of = seen(&project)[0]["of"].clone();
    assert_eq!(of, json!("echo: mail quillfeatherstone@example.com key ••••"));
    let reason = civil(&ran)[0]["score"]["reason"].clone();
    assert_eq!(reason, json!("scored echo: mail •••• key •••• (plugin toxicity)"), "the echo is masked again");
    let mut shown = vec![
        ("vc output".to_owned(), said(&ran)),
        ("history.db rows".to_owned(), history_text(&project.path().join(".vibranium/history.db"))),
    ];
    files(&project.path().join("out"), &mut shown);
    files(&project.path().join(".vibranium"), &mut shown);
    shown.retain(|(name, _)| !name.contains("plugin-data"));
    assert!(shown.iter().any(|(name, _)| name.ends_with("index.html")), "the HTML report was written");
    assert_hidden(&shown, &[NAME, TOX_SECRET]);
}

/// A row that stalls past the 1s `timeout`, and one whose plugin exits, each gating.
const BROKEN: &str = "\
tests:
  - id: stalls
    call: assistant#ask
    vars: {question: 'slow [[stall]]'}
    expect:
      scores:
        civil: {scorer: toxicity, threshold: 0.5}
  - id: crashes
    call: assistant#ask
    vars: {question: 'boom [[crash]]'}
    expect:
      scores:
        civil: {scorer: toxicity, threshold: 0.5}
";

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_stalls_or_exits_is_an_error_and_never_a_hang() {
    let Some(project) = added(BROKEN, "{}") else { return };
    let server = MockServer::start().await.unwrap();
    let wanted = [
        (
            "assistant.answers#stalls",
            "V5118: plugin `toxicity` did not answer `scorer/score` within 1s (plugin toxicity)",
        ),
        ("assistant.answers#crashes", "V5118: plugin `toxicity` stopped: "),
    ];
    for (test, reason) in wanted {
        let started = Instant::now();
        let ran = run(&project, &server, &[test, "--reporter", "json"]);
        assert!(started.elapsed() < Duration::from_secs(30), "{test} took {:?}", started.elapsed());
        assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
        let check = &civil(&ran)[0];
        assert_eq!((&check["code"], &check["score"]["verdict"]), (&json!("V5146"), &json!("error")));
        assert!(check["score"]["reason"].as_str().unwrap().starts_with(reason), "{check}");
    }
}
