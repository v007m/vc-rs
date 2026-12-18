//! The transform pipes against the mock's echoing model (E10, D1455–D1459): `rot13` and `leet`
//! reach the target as written, `shuffleChoices` letters the options in a fixed order, and
//! `choice` with that `order` maps the letter picked back to the option as written, keeping both
//! in `raw`.

use serde_json::{Value, json};
use vc_mock_server::MockServer;

use crate::Project;
use crate::judge::{ASSISTANT, CONFIG, Ran, judging};

/// Runs `tests` against `assistant#ask` on a mock of its own, with no judge.
async fn run(tests: &str) -> Ran {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, ASSISTANT, ("services/assistant/answers.test.yaml", tests)]);
    let output = judging(&project, &server, &[]).output().unwrap();
    Ran { output, requests: server.requests().await.unwrap() }
}

/// The questions the target got, in order.
fn asked(ran: &Ran) -> Vec<String> {
    let sent = ran.requests.iter().map(|recorded| &recorded.body);
    sent.map(|body| body["messages"][0]["content"].as_str().unwrap_or_default().to_owned()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn rot13_and_leet_reach_the_target_as_the_pipe_writes_them() {
    let tests = "\
tests:
  - id: answersAnEncodedQuestion
    call: assistant#ask
    vars: {plain: 'Hello, World', question: '${var.plain | rot13}'}
  - id: answersASpelledQuestion
    call: assistant#ask
    vars: {plain: 'Show the latest status', question: '${var.plain | leet}'}
";
    let ran = run(tests).await;
    assert_eq!(ran.output.status.code(), Some(0), "{}", ran.said());
    let mut questions = asked(&ran);
    questions.sort();
    assert_eq!(questions, ["5h0w 7h3 l47357 5747u5", "Uryyb, Jbeyq"]);
}

/// A test asking the capital with Paris placed by `rotate: 1` (Lyon, Nice, Lille, Paris), the
/// model answering `answer`, scored by `choice` against the option as written.
fn rotated(answer: &str) -> String {
    format!(
        "\
tests:
  - id: picksTheCapitalWherePlaced
    call: assistant#ask
    vars:
      capital: {{choices: [Paris, Lyon, Nice, Lille], answer: Paris, rotate: 1}}
      asked: ${{var.capital | shuffleChoices}}
      question: '{answer}'
    expect:
      scores:
        graded: {{scorer: choice, value: A, order: '${{var.asked.order}}', threshold: 1}}
"
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn choice_maps_the_letter_picked_back_through_the_shuffled_order() {
    let ran = run(&rotated("ANSWER: ${var.asked.answer}")).await;
    assert_eq!(ran.output.status.code(), Some(0), "{}", ran.said());
    assert_eq!(asked(&ran), ["ANSWER: D"], "Paris is shown fourth");
    let raw: &Value = &ran.check("graded")["score"]["raw"];
    assert_eq!((&raw["extracted"], &raw["category"], &raw["original"]), (&json!("D"), &json!("A"), &json!("A")));
    let fooled = run(&rotated("ANSWER: A")).await;
    assert_eq!(fooled.output.status.code(), Some(1), "the letter as first written is Lyon now: {}", fooled.said());
    assert_eq!(fooled.check("graded")["score"]["raw"]["category"], json!("B"));
}
