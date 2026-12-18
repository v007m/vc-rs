use std::path::PathBuf;

use serde_json::Value;
use vc_interfaces::{Artifact, ReportError};

use super::*;
use crate::testing::{self, Broken, Capture};
use crate::view::ExchangeView;

/// The document the scripted run writes.
fn written() -> Value {
    rendered(&testing::snapshot())
}

/// The document `snapshot` renders to.
fn rendered(snapshot: &RunSnapshot) -> Value {
    let (capture, captured) = Capture::new();
    let artifacts = CtrfFormat.render(snapshot, capture.as_ref()).unwrap();
    assert_eq!(artifacts, [Artifact::new("ctrf", PathBuf::from("out/ctrf.json"))]);
    let (printed, saved) = captured.take();
    assert!(printed.is_empty(), "the file reporter prints nothing");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].0, "ctrf.json");
    serde_json::from_str(&saved[0].1).unwrap()
}

#[test]
fn writes_the_scripted_run() {
    let document = written();
    insta::assert_snapshot!(serde_json::to_string_pretty(&document).unwrap());
}

/// The fields the CTRF schema (ctrf-io/ctrf, `schema/ctrf.schema.json`, spec 0.2.0) requires.
#[test]
fn has_every_field_ctrf_requires() {
    let document = written();
    assert_eq!(document["reportFormat"], "CTRF");
    assert_eq!(document["specVersion"], "0.2.0", "the ctrf-io/ctrf spec and schema version");
    let results = &document["results"];
    assert!(results["tool"]["name"].is_string());
    let summary = &results["summary"];
    for key in ["tests", "passed", "failed", "pending", "skipped", "other", "start", "stop"] {
        assert!(summary[key].is_u64(), "summary.{key} is a count: {summary}");
    }
}

#[test]
fn gives_each_test_the_fields_ctrf_requires() {
    let document = written();
    let (summary, tests) = (&document["results"]["summary"], document["results"]["tests"].as_array().unwrap());
    assert_eq!(summary["tests"].as_u64(), Some(6));
    assert_eq!(tests.len(), 6);
    for test in tests {
        assert!(test["name"].is_string(), "{test}");
        let status = test["status"].as_str().unwrap();
        assert!(["passed", "failed", "skipped", "pending", "other"].contains(&status), "{test}");
        assert!(test["duration"].is_u64(), "{test}");
        assert!(test["extra"].is_object(), "{test}");
    }
}

#[test]
fn counts_the_tests_in_the_summary() {
    let document = written();
    let (summary, tests) = (&document["results"]["summary"], document["results"]["tests"].as_array().unwrap());
    let counted = |status: &str| tests.iter().filter(|t| t["status"] == status).count();
    assert_eq!(summary["passed"].as_u64(), Some(u64::try_from(counted("passed")).unwrap()));
    assert_eq!(summary["failed"].as_u64(), Some(u64::try_from(counted("failed")).unwrap()));
    assert_eq!(summary["skipped"].as_u64(), Some(u64::try_from(counted("skipped")).unwrap()));
}

#[test]
fn keeps_vibranium_statuses_and_the_blocking_action() {
    let document = written();
    let tests = document["results"]["tests"].as_array().unwrap();
    let raw: Vec<&str> = tests.iter().map(|t| t["rawStatus"].as_str().unwrap()).collect();
    assert_eq!(raw, ["passed", "failed", "blocked", "flaky", "passed", "skipped"]);
    assert_eq!(tests[2]["extra"]["blockedBy"], "seed");
    assert_eq!(tests[1]["extra"]["blockedBy"], Value::Null);
    assert_eq!(tests[3]["flaky"], true);
    assert_eq!(tests[3]["retries"], 1);
    assert_eq!(tests[5]["message"], "rewrite pending");
    assert!(tests[0].get("message").is_none());
    assert_eq!(tests[2]["start"], 0, "a test that never ran has no start");
}

#[test]
fn reports_a_file_it_cannot_save() {
    let refused = ReportError::Write { location: "ctrf.json".into(), reason: "read-only".into() };
    assert_eq!(CtrfFormat.render(&testing::snapshot(), &Broken), Err(refused));
}

#[test]
fn names_the_project_as_the_app_and_vibranium_as_the_tool() {
    assert_eq!(written()["results"]["environment"]["appName"], "vibranium", "no `project` in the config");
    let mut snapshot = testing::snapshot();
    snapshot.project = Some("shop".to_owned());
    let (capture, captured) = Capture::new();
    CtrfFormat.render(&snapshot, capture.as_ref()).unwrap();
    let document: Value = serde_json::from_str(&captured.take().1[0].1).unwrap();
    assert_eq!(document["results"]["environment"]["appName"], "shop");
    assert_eq!(document["results"]["tool"]["name"], "vibranium");
}

/// D248: an allowed failure is CTRF's `other`, with Vibranium's status, its reason and its failure.
#[test]
fn counts_an_allowed_failure_as_other_with_its_reason() {
    let document = rendered(&testing::allowed_snapshot());
    let summary = &document["results"]["summary"];
    assert_eq!((summary["failed"].as_u64(), summary["other"].as_u64()), (Some(1), Some(1)), "{summary}");
    assert_eq!(document["results"]["extra"]["totals"]["allowedFailures"], 1, "{document}");
    let allowed = &document["results"]["tests"][1];
    assert_eq!(allowed["status"], "other");
    assert_eq!(allowed["rawStatus"], "allowedFailure");
    assert_eq!(allowed["message"], "expected 400, got 201");
    assert_eq!(allowed["extra"]["reason"], "upstream sandbox");
}

#[test]
fn keeps_the_names_of_tests_files_and_profiles_and_the_runs_seed() {
    let results = &written()["results"];
    let tests = results["tests"].as_array().unwrap();
    assert_eq!(tests[4]["name"], "users.crud#listsUsers [repeat 2]", "the name a dashboard tracks stays the ID");
    assert_eq!(tests[4]["extra"]["name"], "Lists every user");
    assert_eq!(tests[4]["extra"]["fileName"], "Crud");
    assert_eq!(tests[0]["extra"]["name"], Value::Null, "getsUser has no `name`");
    assert_eq!(results["extra"]["profileNames"], serde_json::json!({"dev": "Local dev"}));
    assert_eq!(results["extra"]["seed"], Value::Null, "the scripted run has no seed");
    let mut snapshot = testing::snapshot();
    snapshot.run.seed = Some(42);
    let (capture, captured) = Capture::new();
    CtrfFormat.render(&snapshot, capture.as_ref()).unwrap();
    let document: Value = serde_json::from_str(&captured.take().1[0].1).unwrap();
    assert_eq!(document["results"]["extra"]["seed"], 42);
}

#[test]
fn lists_a_test_s_stream_messages_under_its_extra() {
    let mut snapshot = testing::snapshot();
    let messages = vec![serde_json::json!({"text": "1"})];
    let streamed = ExchangeView {
        action: "call feed#ticks".to_owned(),
        url: "http://x/events".to_owned(),
        messages,
        ..ExchangeView::default()
    };
    snapshot.tests[1].exchanges = vec![ExchangeView::default(), streamed];
    let document = rendered(&snapshot);
    let tests = &document["results"]["tests"];
    let want = serde_json::json!([{"action": "call feed#ticks", "url": "http://x/events", "messages": [{"text": "1"}], "truncated": false}]);
    assert_eq!(tests[1]["extra"]["streams"], want);
    assert_eq!(tests[0]["extra"].get("streams"), None, "a test with no stream has no key");
}

#[test]
fn a_summarised_test_adds_a_summary_case_counted_with_the_rest() {
    use vc_model::SummaryStatus;
    let statuses =
        [SummaryStatus::Failed, SummaryStatus::Partial, SummaryStatus::AllowedFailure, SummaryStatus::Passed];
    let document = rendered(&crate::summary_testing::snapshot(&statuses));
    let (summary, tests) = (&document["results"]["summary"], document["results"]["tests"].as_array().unwrap());
    let cases: Vec<&Value> = tests.iter().filter(|test| test["name"] == "users.crud#listsUsers › summary").collect();
    let word = |case: &Value, key: &str| case[key].as_str().unwrap_or_default().to_owned();
    let statuses: Vec<String> =
        cases.iter().map(|case| format!("{}/{}", word(case, "status"), word(case, "rawStatus"))).collect();
    assert_eq!(statuses, ["failed/failed", "skipped/partial", "other/allowedFailure", "passed/passed"]);
    let failed = cases[0];
    assert_eq!(failed["extra"]["summary"]["cells"][1]["gates"][0]["code"], "V5150");
    assert!(failed["message"].as_str().is_some_and(|message| message.contains("at the 95% lower bound")));
    let counted = |status: &str| tests.iter().filter(|t| t["status"] == status).count();
    for status in ["passed", "failed", "skipped", "other"] {
        assert_eq!(summary[status].as_u64(), Some(u64::try_from(counted(status)).unwrap()), "{status}");
    }
    assert_eq!(summary["tests"].as_u64(), Some(u64::try_from(tests.len()).unwrap()));
    let counts = &document["results"]["extra"]["summaries"];
    assert_eq!(counts, &serde_json::json!({"passed": 1, "failed": 1, "partial": 1, "allowedFailure": 1}));
}

#[test]
fn a_looped_call_s_conversation_is_under_its_test_s_extra() {
    let document = rendered(&crate::conversation_testing::snapshot());
    let tests = document["results"]["tests"].as_array().unwrap();
    let conversations = |at: usize| tests[at]["extra"]["conversations"].clone();
    let failed = &conversations(1)[0];
    assert_eq!((&failed["owner"]["kind"], &failed["owner"]["instance"]), (&"instance".into(), &1.into()), "{failed}");
    assert!(failed["action"].as_str().is_some_and(|action| !action.is_empty()), "{failed}");
    assert_eq!(failed["transcript"]["stopped"], "max");
    assert_eq!(failed["transcript"]["turns"][1]["text"], "Your order 4411 is processing.");
    assert_eq!(conversations(0)[0]["transcript"]["turns"][1]["text"], "", "a passed test keeps no texts");
    assert_eq!(conversations(2), Value::Null, "a test with no loop has none");
    assert_eq!(document["results"]["extra"]["conversations"], Value::Null, "no lifecycle loop");
}
