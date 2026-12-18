//! The profile gates a `call:` tool's writes (D1375): reads go, a change or delete goes only when
//! every active profile allows it, `ask` refuses, and a profile without `agents` denies.

use std::collections::BTreeMap;
use std::sync::Arc;

use vc_testkit::{FakeTransport, FakeVcs, MemorySources, RecordingTransport};

use super::refused_tools;
use crate::plan::Extra;
use crate::policy::Scope;
use crate::sample::builder;
use crate::{PlanRequest, RunRequest, interrupts};

/// `dev` allows changes, `prod` asks for them, `ci` has no `agents` block.
const PROFILES: &str = "\
syntaxVersion: 2
project: shop
profiles:
  - id: dev
    default: true
    agents: {call: {read: allow, change: allow}}
  - id: prod
    agents: {call: {read: allow, change: ask}}
  - id: ci
";

const APIS: &str = "\
baseUrl: http://shop.test
apis:
  - id: agent
    method: POST
    path: /v1/chat/completions
    ai: {format: openai-chat}
    body: {model: m, messages: [{role: user, content: hi}]}
  - {id: look, method: GET, path: /orders}
  - {id: cancel, method: POST, path: /orders/cancel}
  - {id: drop, method: DELETE, path: /orders}
";

const TESTS: &str = "\
tests:
  - id: talks
    call: shop#agent
    loop: {max: 3}
    tools:
      lookup: {call: shop#look}
      cancelOrder: {call: shop#cancel}
      dropAll: {call: shop#drop}
";

/// The apis refused under `profiles` (the default when empty), by name, over `config`.
fn refused(config: &str, profiles: &[&str]) -> BTreeMap<String, String> {
    let files: [(&str, &[u8]); 3] = [
        ("vibranium.config.yaml", config.as_bytes()),
        ("services/shop/shop.api.yaml", APIS.as_bytes()),
        ("services/shop/talk.test.yaml", TESTS.as_bytes()),
    ];
    let engine = builder(FakeVcs::default()).sources(Arc::new(MemorySources::new(&files))).build().unwrap();
    let request = PlanRequest { profiles: profiles.iter().map(|&p| p.to_owned()).collect(), ..PlanRequest::default() };
    let prepared = engine.prepare(&request, Extra::default()).unwrap();
    let program = &prepared.program;
    let active = Scope { program, ids: &prepared.profiles, names: &prepared.names };
    let named = |(api, rule): (vc_model::ApiId, String)| (program.str(api.sym()).unwrap_or("?").to_owned(), rule);
    refused_tools(&active).into_iter().map(named).collect()
}

fn rules(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(api, rule)| ((*api).to_owned(), (*rule).to_owned())).collect()
}

#[test]
fn a_profile_that_allows_changes_lets_a_tool_change_but_not_delete() {
    assert_eq!(refused(PROFILES, &[]), rules(&[("shop#drop", "dev: agents.call.delete is deny")]));
}

#[test]
fn a_profile_that_asks_refuses_since_a_run_cannot_ask() {
    let expected = rules(&[
        ("shop#cancel", "prod: agents.call.change is ask, and a run cannot ask"),
        ("shop#drop", "prod: agents.call.delete is deny"),
    ]);
    assert_eq!(refused(PROFILES, &["prod"]), expected);
}

#[test]
fn the_most_restrictive_active_profile_wins() {
    let both = refused(PROFILES, &["dev", "ci"]);
    assert_eq!(both.get("shop#cancel").map(String::as_str), Some("ci: agents.call.change is deny"));
    assert!(!both.contains_key("shop#look"), "a read goes under every profile");
}

#[test]
fn a_profile_without_an_agents_block_denies_every_write_and_lets_reads_go() {
    let expected =
        rules(&[("shop#cancel", "ci: agents.call.change is deny"), ("shop#drop", "ci: agents.call.delete is deny")]);
    assert_eq!(refused(PROFILES, &["ci"]), expected);
}

/// A 200 with `body` as JSON.
fn json(body: &serde_json::Value) -> vc_model::HttpResponse {
    let mut answer = vc_testkit::status(200);
    let json = http::HeaderValue::from_static("application/json");
    answer.headers.insert(http::header::CONTENT_TYPE, json);
    answer.body = bytes::Bytes::from(body.to_string());
    answer
}

/// The exit and the paths a run of `shop.talk#talks` under `profile` sent, the model asking to
/// cancel once; the cancel is answered when `sent`.
async fn sent_under(profile: &str, sent: bool) -> (u8, Vec<String>) {
    let message = serde_json::json!({"role": "assistant", "content": null, "tool_calls": [
        {"id": "c1", "type": "function", "function": {"name": "cancelOrder", "arguments": "{}"}}
    ]});
    let calling = serde_json::json!({"choices": [{"message": message, "finish_reason": "tool_calls"}]});
    let done =
        serde_json::json!({"choices": [{"message": {"role": "assistant", "content": "ok"}, "finish_reason": "stop"}]});
    let cancelled = sent.then(|| Ok(json(&serde_json::json!({"ok": true}))));
    let script = [Some(Ok(json(&calling))), cancelled, Some(Ok(json(&done)))].into_iter().flatten().collect();
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::scripted(script)));
    let files: [(&str, &[u8]); 3] = [
        ("vibranium.config.yaml", PROFILES.as_bytes()),
        ("services/shop/shop.api.yaml", APIS.as_bytes()),
        ("services/shop/talk.test.yaml", TESTS.as_bytes()),
    ];
    let sources = Arc::new(MemorySources::new(&files));
    let engine = builder(FakeVcs::default()).sources(sources).transport(Arc::new(transport)).build().unwrap();
    let plan = PlanRequest { profiles: vec![profile.to_owned()], ..PlanRequest::default() };
    let report = engine.run(&RunRequest { plan, unrecorded: true, ..RunRequest::default() }, interrupts().1).await;
    let paths = recordings.take().iter().map(|sent| sent.request.uri.path().to_owned()).collect();
    (report.unwrap().exit, paths)
}

#[tokio::test]
async fn a_run_never_sends_a_tool_call_the_profile_refuses_and_sends_one_it_allows() {
    let chat = "/v1/chat/completions";
    assert_eq!(
        sent_under("ci", false).await,
        (0, vec![chat.to_owned(), chat.to_owned()]),
        "refused, and the step goes on"
    );
    assert_eq!(sent_under("dev", true).await, (0, vec![chat.to_owned(), "/orders/cancel".to_owned(), chat.to_owned()]));
}
