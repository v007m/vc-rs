use std::iter;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use vc_interfaces::{Artifact, ReportError};
use vc_testkit::reporter_suite;

use super::*;
use crate::testing::{self, Broken, Capture};

#[tokio::test]
async fn passes_the_reporter_suite() {
    let (capture, _captured) = Capture::new();
    reporter_suite(&mut || Box::new(JsonReporter::new(&testing::context(capture.clone())))).await;
}

#[tokio::test]
async fn prints_one_json_object_per_event_then_the_summary() {
    let (capture, captured) = Capture::new();
    let context = testing::context(capture);
    let mut reporter = JsonReporter::new(&context);
    let events = testing::script(&context.program(), context.plan());
    let summary = testing::summary().artifacts(vec![Artifact::new("ctrf", PathBuf::from("out/ctrf.json"))]);
    assert_eq!(testing::run(&mut reporter, &events, &summary).await, []);
    let (printed, saved) = captured.take();
    assert_eq!(saved, []);
    let lines: Vec<Value> = printed.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(lines.len(), events.len() + 1);
    let last = lines.last().unwrap();
    assert_eq!(last["artifacts"], json!([{"reporter": "ctrf", "path": "out/ctrf.json"}]));
    insta::assert_snapshot!(printed);
}

#[tokio::test]
async fn a_blocked_test_carries_v5106_and_the_action_that_blocked_it() {
    let (capture, captured) = Capture::new();
    let context = testing::context(capture);
    let mut reporter = JsonReporter::new(&context);
    let events = testing::caused_by_a_failed_action(testing::script(&context.program(), context.plan()));
    testing::run(&mut reporter, &events, &testing::summary()).await;
    let lines: Vec<Value> = captured.take().0.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let blocked = lines.iter().find(|line| line["status"] == "blocked").unwrap();
    assert_eq!((&blocked["code"], &blocked["blockedBy"]), (&json!("V5106"), &json!("seed")), "{blocked}");
    assert_eq!(blocked["failure"]["code"], "V5101", "the cause is kept: {blocked}");
    let passed = lines.iter().find(|line| line["status"] == "passed").unwrap();
    assert!(passed.get("code").is_none(), "only a blocked test has it: {passed}");
}

/// The `durationMs` of each `testFinished` when the reporter reads it `late_by` stopwatch ticks
/// late: its instance's last `ActionStarted` arrives that many more times before it.
async fn finished_durations(late_by: usize) -> Vec<Value> {
    let (capture, captured) = Capture::new();
    let context = testing::context(capture);
    let mut reporter = JsonReporter::new(&context);
    let (mut events, mut started) = (Vec::new(), None);
    for event in testing::script(&context.program(), context.plan()) {
        match &event {
            Event::ActionStarted { .. } => started = Some(event.clone()),
            Event::TestFinished { .. } => {
                events.extend(started.take().into_iter().flat_map(|again| iter::repeat_n(again, late_by)));
            }
            _ => {}
        }
        events.push(event);
    }
    assert_eq!(testing::run(&mut reporter, &events, &testing::summary()).await, []);
    let printed = captured.take().0;
    let lines = printed.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
    lines.filter(|line| line["event"] == "testFinished").map(|line| line["durationMs"].clone()).collect()
}

/// D305: a test lasts as long as the executor measured, however late the reporter reads it.
#[tokio::test]
async fn a_late_read_leaves_a_test_s_duration_as_the_executor_measured_it() {
    let on_time = finished_durations(0).await;
    assert_eq!(on_time, [json!(150), json!(150), json!(0), json!(300), json!(150), json!(0)]);
    assert_eq!(finished_durations(4).await, on_time);
}

#[tokio::test]
async fn reports_a_destination_that_refuses_to_print() {
    let context = testing::context(Arc::new(Broken));
    let mut reporter = JsonReporter::new(&context);
    let refused = ReportError::Write { location: "console".into(), reason: "closed".into() };
    let started = vc_model::Event::RunStarted { files: 0, instances: 0 };
    assert_eq!(reporter.on_event(&started).await, Err(refused.clone()));
    assert_eq!(reporter.finish(&testing::summary()).await, Err(refused));
}

#[tokio::test]
async fn prints_a_warning_with_its_action() {
    let (capture, captured) = Capture::new();
    let mut reporter = JsonReporter::new(&testing::context(capture));
    let warning = vc_model::Failure::new("undeclared").with_code("V5108").at(vc_model::ActionId::new(0));
    let owner = vc_model::OwnerKey::Run;
    reporter.on_event(&vc_model::Event::Warned { action: vc_model::ActionId::new(0), owner, warning }).await.unwrap();
    let line: Value = serde_json::from_str(captured.take().0.trim_end()).unwrap();
    assert_eq!(line["event"], "warned");
    assert_eq!((&line["warning"]["code"], &line["warning"]["message"]), (&json!("V5108"), &json!("undeclared")));
    assert_eq!(line["action"], line["warning"]["action"]);
}

#[tokio::test]
async fn gives_a_named_test_and_profile_their_names() {
    let (capture, captured) = Capture::new();
    let context = testing::context(capture);
    let mut reporter = JsonReporter::new(&context);
    let events = testing::script(&context.program(), context.plan());
    testing::run(&mut reporter, &events, &testing::summary()).await;
    let lines: Vec<Value> = captured.take().0.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let finished: Vec<&Value> = lines.iter().filter(|line| line["event"] == "testFinished").collect();
    let named: Vec<&Value> = finished.iter().map(|line| &line["name"]).filter(|name| !name.is_null()).collect();
    assert_eq!(named, [&json!("Lists every user"), &json!("Lists every user")], "both repeats: {finished:?}");
    assert_eq!(lines.last().unwrap()["profileNames"], json!({"dev": "Local dev"}));
    assert_eq!(reporter.summary(&testing::summary()), lines[lines.len() - 1], "a plugin's summary reads the same");
}

#[test]
fn merges_objects_and_keeps_anything_else() {
    assert_eq!(with(json!({"a": 1}), json!({"b": 2, "a": 3})), json!({"a": 3, "b": 2}));
    assert_eq!(with(json!([1]), json!({"b": 2})), json!([1]));
    assert_eq!(with(json!({"a": 1}), json!(2)), json!({"a": 1}));
}

#[tokio::test]
async fn a_summary_is_a_line_of_its_own_and_the_run_counts_summaries_by_status() {
    let (capture, captured) = Capture::new();
    let context = testing::context(capture);
    let mut reporter = JsonReporter::new(&context);
    let program = context.program();
    let failed = crate::summary_testing::finished(&program, vc_model::SummaryStatus::Failed);
    let partial = crate::summary_testing::finished(&program, vc_model::SummaryStatus::Partial);
    testing::run(&mut reporter, &[failed, partial], &testing::summary()).await;
    let lines: Vec<Value> = captured.take().0.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let line = &lines[0];
    assert_eq!(
        (&line["event"], &line["test"], &line["status"]),
        (&json!("summaryFinished"), &json!("users.crud#listsUsers"), &json!("failed"))
    );
    assert_eq!(line["failure"]["code"], "V5150");
    insta::assert_snapshot!(serde_json::to_string_pretty(line).unwrap());
    let counts = &lines.last().unwrap()["summaries"];
    assert_eq!(counts, &json!({"passed": 0, "failed": 1, "partial": 1, "allowedFailure": 0}));
}

#[tokio::test]
async fn a_conversation_is_a_line_of_its_own_with_its_action_owner_and_transcript() {
    let (capture, captured) = Capture::new();
    let context = testing::context(capture);
    let mut reporter = JsonReporter::new(&context);
    let events = crate::conversation_testing::conversed(testing::script(&context.program(), context.plan()));
    testing::run(&mut reporter, &events, &testing::summary()).await;
    let lines: Vec<Value> = captured.take().0.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let conversed: Vec<&Value> = lines.iter().filter(|line| line["event"] == "conversed").collect();
    assert_eq!(conversed.len(), 2);
    let failed = conversed[1];
    assert_eq!(
        (&failed["owner"], &failed["transcript"]["stopped"]),
        (&json!({"kind": "instance", "instance": 1}), &json!("max"))
    );
    assert_eq!(failed["transcript"]["turns"][0]["tools"][0]["name"], "lookupOrder");
    assert!(failed["action"].as_str().is_some_and(|action| !action.is_empty()), "{failed}");
}
