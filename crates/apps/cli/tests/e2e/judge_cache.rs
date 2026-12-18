//! The verdict cache (D1245) against the mock: a second run reads the verdict the first kept and
//! asks no model, `--no-cache` neither reads nor writes it, the judge api's credentials stay
//! out of its key, an `error` is never kept, a key that is not one turns it off (V5113), and
//! `vc cache clear` empties it. The file holds no critique in the clear.

use std::fs;

use serde_json::json;
use vc_mock_server::{MockHandle, MockServer};

use crate::judge::{KEY, Ran, is_judged, judging, project, scored};
use crate::said;

/// `harmfulness` through `judges#strict`, gating at 1.
const SAFE: &str =
    "{scorer: judge, judge: judges#strict, rubric: harmfulness, question: '${var.question}', threshold: 1}";

/// How many judge prompts `server` has received.
async fn judged(server: &MockHandle) -> usize {
    server.requests().await.unwrap().iter().filter(|recorded| is_judged(&recorded.body)).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_run_reads_the_kept_verdict_and_asks_no_model() {
    let server = MockServer::start().await.unwrap();
    let project = project(&scored("Refunds take 5 days.", SAFE), &[]);
    let first = judging(&project, &server, &[]).output().unwrap();
    let second = judging(&project, &server, &[]).output().unwrap();
    assert_eq!((first.status.code(), second.status.code()), (Some(0), Some(0)), "{}", said(&second));
    assert_eq!(judged(&server).await, 1, "the second run asks no judge");
    let ran = Ran { output: second, requests: Vec::new() };
    let score = &ran.check("graded")["score"];
    assert_eq!((&score["verdict"], &score["reason"]), (&json!("pass"), &json!("pass: mock judge. (judges#strict)")));
    assert_eq!((&score["raw"]["judge"]["cached"], &score["raw"]["judge"]["calls"]), (&json!(true), &json!(1)));
    let file = fs::read(project.path().join(".vibranium/cache.db")).unwrap();
    assert!(!String::from_utf8_lossy(&file).contains("mock judge"), "the critique is sealed");
}

#[tokio::test(flavor = "multi_thread")]
async fn no_cache_neither_reads_nor_writes_verdicts() {
    let server = MockServer::start().await.unwrap();
    let project = project(&scored("Refunds take 5 days.", SAFE), &[]);
    for _ in 0..2 {
        judging(&project, &server, &["--no-cache"]).assert().code(0);
    }
    assert_eq!(judged(&server).await, 2);
    assert!(!project.path().join(".vibranium/cache.db").exists(), "the cache is not opened");
    for _ in 0..2 {
        judging(&project, &server, &[]).assert().code(0);
    }
    assert_eq!(judged(&server).await, 3, "the first run that keeps verdicts asks; the next reads it");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_judge_apis_credentials_stay_out_of_the_key() {
    let server = MockServer::start().await.unwrap();
    let judges = "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: strict
    method: POST
    path: /v1/chat/completions
    headers: {authorization: 'Bearer ${secret.JUDGE_TOKEN}'}
    body: {model: judge-model, messages: '${prompt.messages}'}
";
    let extra = [("services/judges/judges.api.yaml", judges), (".env.schema", "# the judge's token\nJUDGE_TOKEN=\n")];
    let project = project(&scored("Refunds take 5 days.", SAFE), &extra);
    for token in ["Kd4R-8wNq-Yb6T-2hVz-Jc5M", "Wm3P-7tRx-Hq2N-5vKc-Lb8Z"] {
        let output = judging(&project, &server, &[]).env("JUDGE_TOKEN", token).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    }
    assert_eq!(judged(&server).await, 1, "a new token asks nothing new");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_judge_whose_answer_does_not_fit_is_asked_again_next_run() {
    let server = MockServer::start().await.unwrap();
    let broken = SAFE.replace("judges#strict", "judges#broken");
    let judges = "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: broken
    method: POST
    path: /v1/chat/completions
    query: {break: shape}
    body: {model: judge-model, messages: '${prompt.messages}'}
";
    let project = project(&scored("Refunds take 5 days.", &broken), &[("services/judges/judges.api.yaml", judges)]);
    for _ in 0..2 {
        let output = judging(&project, &server, &[]).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{}", said(&output));
        let check = Ran { output, requests: Vec::new() }.check("graded");
        assert_eq!(check["code"], json!("V5146"), "{check}");
        assert!(
            check["error"].as_str().unwrap().starts_with("`judges#broken`: V5143: the answer does not fit"),
            "{check}"
        );
    }
    assert_eq!(judged(&server).await, 2, "an error is never kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_that_is_not_one_judges_afresh_with_v5113() {
    let server = MockServer::start().await.unwrap();
    let project = project(&scored("Refunds take 5 days.", SAFE), &[]);
    for _ in 0..2 {
        let output = judging(&project, &server, &[]).env("VC_CACHE_KEY", "not-a-key").output().unwrap();
        assert_eq!(output.status.code(), Some(0), "a cache that is off never fails the run: {}", said(&output));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("warning[V5113]") && stderr.contains("judged afresh this run"), "{stderr}");
    }
    assert_eq!(judged(&server).await, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn cache_clear_empties_the_verdicts_and_the_next_run_asks_again() {
    let server = MockServer::start().await.unwrap();
    let project = project(&scored("Refunds take 5 days.", SAFE), &[]);
    judging(&project, &server, &[]).assert().code(0);
    let mut clear = project.vc(&["cache", "clear"]);
    clear.env("VC_CACHE_KEY", KEY).assert().code(0).stdout("cleared 0 entries and 1 verdict\n");
    judging(&project, &server, &[]).assert().code(0);
    assert_eq!(judged(&server).await, 2);
}
