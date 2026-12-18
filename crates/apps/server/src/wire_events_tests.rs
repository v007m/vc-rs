use std::time::Duration;

use vc_contracts::engine::v1 as wire;
use vc_engine::{Event, HostStats};

use super::{load_tick, wire_path};

#[test]
fn a_load_tick_carries_each_percentile_in_milliseconds() {
    let [p50, p90, p95, p99] = [2_000, 4_500, 6_000, 9_250].map(Duration::from_micros);
    let breaching = vec!["errorRate".to_owned(), "users.crud#getsCreatedUser: p90".to_owned()];
    let mut host = HostStats::default();
    (host.cpu_percent, host.memory_bytes, host.late) = (Some(130), Some(1 << 20), 4);
    let tick =
        load_tick(Event::LoadTick { second: 7, users: 5, rps: 9, p50, p90, p95, p99, errors: 3, breaching, host });
    assert_eq!((tick.second, tick.users, tick.rps, tick.errors), (7, 5, 9, 3));
    let late_iterations = 4;
    let host =
        wire::HostStats { cpu_percent: Some(130), memory_bytes: Some(1 << 20), connections: None, late_iterations };
    assert_eq!(tick.host, Some(host), "an untold figure stays unset");
    assert_eq!([tick.p50_ms, tick.p90_ms, tick.p95_ms, tick.p99_ms], [2.0, 4.5, 6.0, 9.25]);
    assert_eq!(tick.breaching, ["errorRate", "users.crud#getsCreatedUser: p90"]);
    assert_eq!(load_tick(Event::RunStarted { files: 1, instances: 1 }), wire::LoadTick::default());
}

#[test]
fn a_report_path_uses_forward_slashes_on_every_platform() {
    let path = std::path::Path::new("custom\\nested\\report.html");
    assert_eq!(wire_path(path), "custom/nested/report.html");
    assert_eq!(wire_path(std::path::Path::new("custom/report.html")), "custom/report.html");
}

fn transcript() -> vc_engine::Transcript {
    let tool = vc_engine::ToolRecord {
        id: "call_1".to_owned(),
        name: "lookupOrder".to_owned(),
        args: serde_json::json!({"orderId": "4411"}),
        result: serde_json::json!({"status": "processing"}),
        error: None,
        kind: Some(vc_engine::ToolKind::Result),
        exchange: None,
    };
    let turn = vc_engine::TranscriptTurn {
        exchange: 0,
        text: "Order 4411 is processing.".to_owned(),
        finish_reason: Some("stop".to_owned()),
        model: None,
        elapsed_ms: 40,
        first_token_ms: None,
        usage: serde_json::json!({"inputTokens": 12}),
        cost: None,
        tools: vec![tool],
        user: None,
    };
    vc_engine::Transcript {
        stopped: vc_engine::Stopped::Answered,
        elapsed_ms: 50,
        opening: Some("Where is 4411?".to_owned()),
        turns: vec![turn],
        usage: serde_json::json!({"inputTokens": 12}),
        cost: None,
        user: None,
    }
}

#[test]
fn a_transcript_carries_its_texts_only_when_every_body_is_kept() {
    let all = crate::wire_results::transcript(vc_engine::Bodies::All, &transcript());
    assert_eq!(all.opening.as_deref(), Some("Where is 4411?"));
    assert_eq!(all.turns[0].tools[0].result, r#"{"status":"processing"}"#);
    for bodies in [vc_engine::Bodies::Failures, vc_engine::Bodies::None] {
        let kept = crate::wire_results::transcript(bodies, &transcript());
        assert_eq!((kept.opening, kept.turns[0].text.as_str()), (None, ""), "{bodies:?}");
        let tool = &kept.turns[0].tools[0];
        assert_eq!((tool.name.as_str(), tool.args.as_str(), tool.result.as_str()), ("lookupOrder", "null", "null"));
        assert_eq!((kept.stopped.as_str(), kept.usage.as_str()), ("answered", r#"{"inputTokens":12}"#));
    }
}
