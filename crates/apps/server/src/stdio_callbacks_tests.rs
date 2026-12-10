use serde_json::{Value, json};

use super::tests::{Client, error_code};

const SEEDED: &str = "services/users/seeded.test.yaml";
const SEEDED_TEST: &str = "\
tests:
  - id: seedsAUser
    name: Seeds a user
    before:
      - function: callback:cb1
    call: users#list
";

/// Compiles the seeded overlay and gives its program handle.
async fn compiled(client: &mut Client) -> String {
    let reply = client.request(2, "engine/compile", json!({"overlay": {SEEDED: SEEDED_TEST}})).await;
    reply["result"]["program"].as_str().unwrap_or_else(|| panic!("no program: {reply}")).to_owned()
}

/// Reads messages until the answer to `id`, answering each `callback.invoke` with `answer`; the
/// requests it answered and every message before the answer.
async fn answering(client: &mut Client, id: &str, answer: &Value) -> (Vec<Value>, Vec<Value>) {
    let (mut invoked, mut seen) = (Vec::new(), Vec::new());
    loop {
        let message = client.next().await;
        if message["method"] == "callback.invoke" {
            let mut reply = json!({"jsonrpc": "2.0", "id": message["id"]});
            reply.as_object_mut().unwrap().extend(answer.as_object().unwrap().clone());
            client.send(&reply).await;
            invoked.push(message);
        } else if message["id"] == id {
            return (invoked, seen);
        } else {
            seen.push(message);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_sends_each_callback_to_the_sdk_and_its_error_fails_the_hook() {
    let mut client = Client::initialized().await;
    let program = compiled(&mut client).await;
    let run = json!({"jsonrpc": "2.0", "id": "run-1", "method": "engine/run", "params": {"program": program}});
    client.send(&run).await;
    let answer = json!({"error": {"code": -32_000, "message": "Error: no seed today"}});
    let (invoked, events) = answering(&mut client, "run-1", &answer).await;
    assert_eq!(invoked.len(), 1, "{invoked:?}");
    assert_eq!(invoked[0]["id"], "vc:1");
    assert_eq!(invoked[0]["params"]["id"], "cb1");
    assert!(invoked[0]["params"]["input"].is_object(), "the input a hook file's function gets");
    let events = json!(events).to_string();
    assert!(events.contains("V5115") && events.contains("no seed today"), "the throw fails the hook: {events}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plan_of_a_program_lists_its_instances_as_a_run_labels_them() {
    let mut client = Client::initialized().await;
    let program = compiled(&mut client).await;
    let reply = client.request(3, "engine/plan", json!({"program": program})).await;
    let planned = reply["result"]["planned"].as_array().cloned().unwrap_or_default();
    assert!(planned.iter().any(|instance| instance["test"] == "users.seeded#seedsAUser"), "{reply}");
    assert!(planned.iter().any(|instance| instance["label"] == "users.seeded#seedsAUser"), "{reply}");
    let gone = client.request(4, "engine/plan", json!({"program": "p-nope"})).await;
    assert_eq!((error_code(&gone), &gone["error"]["data"]["code"]), (-32_000, &json!("not_found")));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_export_leaves_the_runner_only_test_out_and_lists_it() {
    let mut client = Client::initialized().await;
    let program = compiled(&mut client).await;
    let reply = client.request(3, "engine/export", json!({"program": program})).await;
    let expected = json!({"runnerOnly": [
        {"path": SEEDED, "test": "users.seeded#seedsAUser", "callbacks": ["cb1"]},
        {"path": SEEDED, "callbacks": ["cb1"]},
    ]});
    assert_eq!(reply["result"], expected, "the file had no other test, so it is left out whole");
}
