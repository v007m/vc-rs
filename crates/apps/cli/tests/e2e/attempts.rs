//! A step that passes only on its third try is flaky with three attempts, in the console and in
//! the JSON `testFinished` event (D976).

use vc_mock_server::MockServer;

use crate::{CONFIG, Project, SCRIPTED, events, of_kind, said};

const FILE: (&str, &str) = (
    "services/scripted/retries.test.yaml",
    "tests:\n  - id: retriesStep\n    steps:\n      - call: scripted#flaky\n        query: {failTimes: '2'}\n\
     \x20       retry: {max: 3, delay: 10ms}\n",
);

#[tokio::test(flavor = "multi_thread")]
async fn a_retried_step_is_flaky_with_three_attempts() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, SCRIPTED, FILE]);
    let output = project.run(&server.base_url(), &[]).output().unwrap();
    assert!(said(&output).contains("flaky (3 attempts)"), "{}", said(&output));
    let again = MockServer::start().await.unwrap();
    let json = project.run(&again.base_url(), &["--reporter", "json"]).output().unwrap();
    let events = events(&json.stdout);
    let finished = of_kind(&events, "testFinished");
    assert_eq!(finished[0]["attempts"], 3, "{finished:?}");
}
