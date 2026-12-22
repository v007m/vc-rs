use std::io::Read as _;
use std::path::PathBuf;

use flate2::read::GzDecoder;
use serde_json::Value;
use vc_interfaces::Artifact;

use super::*;
use crate::testing::{self, Capture, Saved};
use crate::view::ExchangeView;

/// The scripted run, with `body` as the response of the failed test's exchange, twice.
fn snapshot(body: &str) -> RunSnapshot {
    let mut snapshot = testing::snapshot();
    let exchange = ExchangeView { response_body: Some(body.to_owned()), ..ExchangeView::default() };
    snapshot.tests[1].exchanges = vec![exchange.clone(), exchange];
    snapshot
}

fn rendered(layout: HtmlLayout, snapshot: &RunSnapshot) -> (Vec<Artifact>, Saved) {
    let (capture, captured) = Capture::new();
    let artifacts = HtmlFormat::new(layout).render(snapshot, capture.as_ref()).unwrap();
    (artifacts, captured.take().1)
}

#[test]
fn writes_a_page_and_its_data_folder() {
    let (artifacts, saved) = rendered(HtmlLayout::Folder, &snapshot("{\"x\":1}"));
    assert_eq!(artifacts, [Artifact::new("html", PathBuf::from("out/index.html"))]);
    let names: Vec<&str> = saved.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names[..3], ["data/summary.js", "data/index.js", "data/tests/0.js"]);
    assert_eq!(names.iter().filter(|name| name.starts_with("data/bodies/")).count(), 1, "one body, stored once");
    let (_, page) = saved.last().unwrap();
    assert!(page.contains("<title>Vibranium run 7</title>") && page.contains("VIB.start();"), "{page}");
    assert!(!page.contains("<!--VIB:") && !page.contains("vib-data\">"), "no placeholder or bundle left");
    assert!(saved[0].1.starts_with("VIB.load(\"summary\",{"), "{}", saved[0].1);
}

#[test]
fn never_lets_data_close_its_script() {
    let (_, saved) = rendered(HtmlLayout::Folder, &snapshot("</script><script>alert(1)</script>"));
    let body = saved.iter().find(|(name, _)| name.starts_with("data/bodies/")).unwrap();
    assert!(!body.1.contains('<'), "{}", body.1);
    assert!(body.1.contains("\\u003c/script>"), "{}", body.1);
}

/// The data a single-file page packs into its `vib-data` script.
fn packed_data(page: &str) -> Value {
    let start = page.find("id=\"vib-data\">").unwrap() + "id=\"vib-data\">".len();
    let packed = &page[start..start + page[start..].find('<').unwrap()];
    let bytes = base64::engine::general_purpose::STANDARD.decode(packed).unwrap();
    let mut json = String::new();
    GzDecoder::new(bytes.as_slice()).read_to_string(&mut json).unwrap();
    serde_json::from_str(&json).unwrap()
}

#[test]
fn bundles_everything_into_one_page() {
    let (artifacts, saved) = rendered(HtmlLayout::Single, &snapshot("{\"x\":1}"));
    assert_eq!(artifacts, [Artifact::new("html", PathBuf::from("out/report.html"))]);
    assert_eq!(saved.len(), 1);
    let data = packed_data(&saved[0].1);
    assert_eq!(data["summary"]["run"]["id"], 7);
    assert_eq!(data["index"].as_array().unwrap().len(), 6);
    assert_eq!(data["index"][2][3], "blocked");
    let test = &data["tests/0"]["1"];
    let hash = test["exchanges"][0]["responseBody"].as_str().unwrap();
    assert_eq!(data[format!("bodies/{hash}")], "{\"x\":1}");
    assert_eq!(test["checks"][1]["label"], "body.match.errors[0].field");
    assert_eq!(data["summary"]["lifecycle"][1]["label"], "cleanup seed");
}

#[test]
fn shows_each_file_profile_and_test_name_beside_its_id() {
    let (_, saved) = rendered(HtmlLayout::Single, &snapshot("{\"x\":1}"));
    let data = packed_data(&saved[0].1);
    assert_eq!(data["summary"]["files"][0], "users.crud — Crud", "the file's `name` follows its ID");
    assert_eq!(data["summary"]["run"]["profiles"][0], "dev \"Local dev\"");
    assert_eq!(data["index"][0][1], Value::Null, "an unnamed test shows its label");
    assert_eq!(data["index"][0][2], 0, "the file is its place in the summary's files");
    assert_eq!(data["index"][4][1], "users.crud#listsUsers [repeat 2] — Lists every user");
}

/// What a 10,000-test page loads before any test is opened (D169): the summary and the index.
#[test]
fn keeps_the_first_load_of_a_large_run_small() {
    let (_, saved) = rendered(HtmlLayout::Folder, &crate::sample_snapshot(10_000));
    let first_load = ["data/summary.js", "data/index.js"];
    let first: usize =
        saved.iter().filter(|(name, _)| first_load.contains(&name.as_str())).map(|(_, text)| text.len()).sum();
    assert!(first < 1_500_000, "summary + index of 10k tests: {first} bytes");
    assert!(saved.iter().filter(|(name, _)| name.starts_with("data/tests/")).count() > 1, "tests load in chunks");
    let bodies = saved.iter().filter(|(name, _)| name.starts_with("data/bodies/")).count();
    assert_eq!(bodies, 1_000, "each failed test's exchange has its own response body");
}

#[test]
fn stores_a_stream_call_s_messages_as_one_lazy_body() {
    let mut snapshot = testing::snapshot();
    let messages = vec![serde_json::json!({"id": "1", "text": "1"})];
    snapshot.tests[1].exchanges = vec![ExchangeView { messages, ..ExchangeView::default() }, ExchangeView::default()];
    let (_, saved) = rendered(HtmlLayout::Single, &snapshot);
    let data = packed_data(&saved[0].1);
    let exchanges = &data["tests/0"]["1"]["exchanges"];
    let hash = exchanges[0]["messages"].as_str().unwrap();
    assert_eq!(data[format!("bodies/{hash}")], "[{\"id\":\"1\",\"text\":\"1\"}]");
    assert_eq!(exchanges[1].get("messages"), None, "an exchange with no messages has no key");
}

/// D1326: each summary is in the summary key as the console's grid, ready to show as a table.
#[test]
fn keeps_each_summary_as_its_grid_beside_the_run() {
    let summarised = crate::summary_testing::snapshot(&[vc_model::SummaryStatus::Failed]);
    let (_, saved) = rendered(HtmlLayout::Single, &summarised);
    let data = packed_data(&saved[0].1);
    let summary = &data["summary"]["summaries"][0];
    assert_eq!((&summary["label"], &summary["status"]), (&"users.crud#listsUsers › summary".into(), &"failed".into()));
    assert_eq!(summary["head"], "2 cells · 240 instances");
    assert_eq!(summary["columns"], serde_json::json!(["model=gpt-6", "model=claude-sonnet-5-5"]));
    let rate = serde_json::json!({"label": "", "measure": "passRate", "values": ["0.93 [0.85, 0.97] ✓ ≥0.9", "0.88 [0.79, 0.97] ✕ ≥0.9 at lower 0.79"]});
    assert_eq!(summary["rows"][1], rate);
    assert!(summary["message"].as_str().is_some_and(|message| message.contains("V5150")));
    assert_eq!(data["summary"]["totals"]["summariesFailed"], 1);
    let (_, plain) = rendered(HtmlLayout::Single, &testing::snapshot());
    assert_eq!(packed_data(&plain[0].1)["summary"]["summaries"], serde_json::json!([]));
}

/// D1368: a test's looped calls carry their transcript and the console's loop line.
#[test]
fn keeps_each_looped_call_with_its_test() {
    let (_, saved) = rendered(HtmlLayout::Single, &crate::conversation_testing::snapshot());
    let data = packed_data(&saved[0].1);
    let failed = &data["tests/0"]["1"]["conversations"][0];
    assert!(failed["headline"].as_str().is_some_and(|line| line.starts_with("2 turns · 2 tool calls")), "{failed}");
    assert_eq!(failed["transcript"]["stopped"], "max");
    assert_eq!(failed["transcript"]["turns"][0]["tools"][1]["error"], "unknown tool sendEmail");
    assert_eq!(data["tests/0"]["2"]["conversations"], serde_json::json!([]));
}

/// D1520: every known tag of the run's tests, once, with its registry title and link, so the
/// report shows tags as chips without a copy of the registry.
#[test]
fn keeps_each_known_tag_with_its_title_and_link_once() {
    let mut tagged = testing::snapshot();
    tagged.tests[0].tags = vec!["smoke".to_owned(), "owasp-llm01".to_owned()];
    tagged.tests[1].tags = vec!["owasp-llm01".to_owned(), "atlas-aml-t0051".to_owned(), "owasp-llm99".to_owned()];
    let (_, saved) = rendered(HtmlLayout::Single, &tagged);
    let known = serde_json::json!([
        {"tag": "atlas-aml-t0051", "title": null, "link": "https://atlas.mitre.org/techniques/AML.T0051"},
        {"tag": "owasp-llm01", "title": "Prompt Injection", "link": "https://genai.owasp.org/"},
    ]);
    assert_eq!(packed_data(&saved[0].1)["summary"]["knownTags"], known);
    let (_, plain) = rendered(HtmlLayout::Single, &testing::snapshot());
    assert_eq!(packed_data(&plain[0].1)["summary"]["knownTags"], serde_json::json!([]));
}

/// D1521: an exchange's paraphrase notes are in its test's data, each cost in USD.
#[test]
fn keeps_an_exchange_s_paraphrase_notes_with_their_cost_in_usd() {
    let mut snapshot = testing::snapshot();
    let note = vc_model::AskedNote {
        pipe: "paraphrase".to_owned(),
        api: "rewriters#mini".to_owned(),
        model: Some("mini-1".to_owned()),
        variant: 2,
        cached: false,
        cost: Some(1_500_000_000),
        rewrites_hash: "0123456789ab".to_owned(),
    };
    snapshot.tests[1].exchanges =
        vec![ExchangeView { asked: vec![note], ..ExchangeView::default() }, ExchangeView::default()];
    let (_, saved) = rendered(HtmlLayout::Single, &snapshot);
    let exchanges = &packed_data(&saved[0].1)["tests/0"]["1"]["exchanges"];
    let want = serde_json::json!([{"pipe": "paraphrase", "api": "rewriters#mini", "model": "mini-1", "variant": 2,
                                   "cached": false, "cost": 0.0015, "rewritesHash": "0123456789ab"}]);
    assert_eq!(exchanges[0]["asked"], want);
    assert_eq!(exchanges[1].get("asked"), None, "an exchange with no notes has no key");
}
