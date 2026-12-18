//! A summary's metrics per cell (D1313): `cost`, the exact sum of each call's cost in USD; the
//! call latencies `p50` to `max`; and the token timings of an `sse` model api, each gated.

use std::process::Output;

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::summary::{cell, gate, moods, run, summary};
use crate::{CONFIG, Project, load_ai, said, scores};

/// The metric `name` of `cell`.
fn metric<'s>(summary: &'s Value, cell_label: &str, name: &str) -> &'s Value {
    let metrics = cell(summary, cell_label)["metrics"].as_array().unwrap();
    metrics.iter().find(|metric| metric["metric"] == name).unwrap_or_else(|| panic!("no {name}: {summary:#}"))
}

/// Runs `tests` over [`scores::APIS`] with `gpt-4o-mini` at $1 and $2 per million input and
/// output tokens.
async fn priced(tests: &str) -> Output {
    let server = MockServer::start().await.unwrap();
    let config = format!("{}ai:\n  prices:\n    gpt-4o-mini: {{input: 1, output: 2}}\n", CONFIG.1);
    let files = [
        ("vibranium.config.yaml", config.as_str()),
        ("services/assistant/assistant.api.yaml", scores::APIS),
        ("services/assistant/answers.test.yaml", tests),
    ];
    Project::new(&files).run(&server.base_url(), &["--reporter", "json"]).output().unwrap()
}

/// Each call asks two words (`calm 1`) and is answered three (`echo: calm 1`): $8e-6 a call.
#[tokio::test(flavor = "multi_thread")]
async fn cost_is_the_exact_sum_of_every_call_s_cost_in_each_cell() {
    let output = priced(&moods("      cost: {$lt: 0.00005}\n")).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    for cell in ["mood=calm", "mood=angry"] {
        let cost = metric(&summary, cell, "cost");
        assert_eq!((&cost["calls"], &cost["of"]), (&8.into(), &8.into()), "{cost}");
        assert_eq!(cost["value"], serde_json::json!(0.000_064), "8 calls at $8e-6");
        assert_eq!(gate(&summary, cell, "cost")["verdict"], "fail");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn latencies_are_nearest_rank_percentiles_of_the_calls_and_gate_in_milliseconds() {
    let keys = "      p50: {$lt: 10s}\n      p90: {$lt: 10s}\n      p95: {$lt: 10s}\n      p99: {$lt: 10s}\n      max: {$gt: 1h}\n";
    let output = run(&moods(keys), &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    let values: Vec<f64> = ["p50", "p90", "p95", "p99", "max"]
        .iter()
        .map(|name| metric(&summary, "mood=calm", name)["value"].as_f64().unwrap())
        .collect();
    assert!(values.windows(2).all(|pair| pair[0] <= pair[1]), "{values:?}");
    assert_eq!(gate(&summary, "mood=calm", "p95")["verdict"], "pass");
    let max = gate(&summary, "mood=calm", "max");
    assert_eq!((&max["verdict"], &max["code"]), (&"fail".into(), &"V5150".into()));
}

/// `chat.talk#counts`, twice, with the token timings of `chat#counter` (an Anthropic stream whose
/// tokens come 20 ms apart) gated.
const COUNTS: (&str, &str) = (
    "services/chat/talk.test.yaml",
    "tests:\n  - id: counts\n    call: chat#counter\n    repeat: 2\n    summary:\n\
     \x20     firstTokenP95: {$lt: 10s}\n      perTokenP95: {$gte: 15ms}\n      firstTokenP50: {$lt: 1ms}\n",
);

async fn streamed() -> Output {
    let server = MockServer::start().await.unwrap();
    Project::new(&[CONFIG, load_ai::APIS, COUNTS]).run(&server.base_url(), &["--reporter", "json"]).output().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stream_s_token_timings_are_summarised_per_cell() {
    let output = streamed().await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    let per_token = metric(&summary, "", "perTokenP95");
    assert_eq!((&per_token["calls"], &per_token["of"]), (&2.into(), &2.into()));
    assert_eq!(gate(&summary, "", "perTokenP95")["verdict"], "pass", "tokens 20 ms apart: {summary:#}");
    assert_eq!(gate(&summary, "", "firstTokenP95")["verdict"], "pass");
    assert_eq!(gate(&summary, "", "firstTokenP50")["verdict"], "fail");
}
