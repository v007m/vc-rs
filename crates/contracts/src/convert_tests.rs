use std::time::Duration;

use prost::Message as _;

use crate::engine::v1::{RunEvent, RunReport, RunStarted, run_event};
use crate::results::v1 as wire;

#[test]
fn totals_and_statuses_take_their_wire_form() {
    let totals = vc_model::Totals {
        passed: 3,
        failed: 1,
        blocked: 0,
        flaky: 2,
        skipped: usize::MAX,
        allowed_failures: 4,
        summaries_failed: 2,
    };
    let sent = wire::Totals::from(totals);
    assert_eq!((sent.passed, sent.failed, sent.flaky, sent.skipped), (3, 1, 2, u32::MAX));
    assert_eq!((sent.allowed_failures, sent.summaries_failed), (4, 2));
    assert_eq!(wire::TestStatus::from(vc_model::TestStatus::Flaky), wire::TestStatus::Flaky);
    let allowed = wire::TestStatus::from(vc_model::TestStatus::AllowedFailure);
    assert_eq!(allowed, wire::TestStatus::AllowedFailure);
    assert_eq!(wire::RunStatus::from(vc_model::RunStatus::Cancelled), wire::RunStatus::Cancelled);
    assert_eq!(wire::CheckKind::from(vc_model::CheckKind::Cel), wire::CheckKind::Cel);
    assert_eq!(wire::Protocol::from(vc_model::HttpVersion::Http2), wire::Protocol::Http2);
}

#[test]
fn a_score_takes_its_wire_form_with_its_detail_as_json_text() {
    let number = |n: f64| serde_json::Number::from_f64(n);
    let score = vc_model::Score {
        scorer: "similarity".to_owned(),
        value: number(0.42),
        verdict: vc_model::Verdict::Fail,
        reason: "ROUGE-L 0.42 against reference 1".to_owned(),
        raw: serde_json::json!({"metric": "rougeL", "reference": 0}),
        threshold: number(0.75),
        weight: serde_json::Number::from(2),
        gates: true,
    };
    let sent = wire::Score::from(&score);
    assert_eq!((sent.value, sent.threshold, sent.weight, sent.gates), (Some(0.42), Some(0.75), 2.0, true));
    assert_eq!(sent.verdict, wire::ScoreVerdict::Fail as i32);
    assert_eq!(sent.raw, r#"{"metric":"rougeL","reference":0}"#);
    let measured = vc_model::Score { value: None, threshold: None, verdict: vc_model::Verdict::Error, ..score };
    let sent = wire::Score::from(&measured);
    assert_eq!((sent.value, sent.threshold, sent.verdict), (None, None, wire::ScoreVerdict::Error as i32));
    assert_eq!(wire::CheckKind::from(vc_model::CheckKind::Score) as i32, 20);
    assert_eq!(wire::ScoreVerdict::from(vc_model::Verdict::Unknown) as i32, 3);
}

#[test]
fn timings_are_milliseconds_and_a_skipped_phase_is_absent() {
    let timing = vc_model::Timing {
        dns: None,
        connect: Some(Duration::from_micros(1_500)),
        total: Duration::from_millis(42),
        ..vc_model::Timing::default()
    };
    let sent = wire::Timing::from(timing);
    assert_eq!((sent.dns_ms, sent.connect_ms, sent.total_ms), (None, Some(1.5), 42.0));
}

#[test]
fn run_events_round_trip_in_binary() {
    let started = RunStarted { files: 2, instances: 5, run: Some(7), started_ms: 1_700_000_000_000 };
    let started = RunEvent { seq: 1, kind: Some(run_event::Kind::RunStarted(started)) };
    let report =
        RunEvent { seq: 9, kind: Some(run_event::Kind::Report(RunReport { exit: 1, ..RunReport::default() })) };
    for event in [started, report] {
        assert_eq!(RunEvent::decode(event.encode_to_vec().as_slice()).unwrap(), event);
    }
}

#[test]
fn every_status_keeps_its_proto_number() {
    let statuses = [
        (vc_model::TestStatus::Passed, 1),
        (vc_model::TestStatus::Failed, 2),
        (vc_model::TestStatus::Blocked, 3),
        (vc_model::TestStatus::Flaky, 4),
        (vc_model::TestStatus::Skipped, 5),
    ];
    for (status, number) in statuses {
        assert_eq!(wire::TestStatus::from(status) as i32, number);
    }
}

#[test]
fn the_sdk_messages_round_trip_in_binary() {
    use crate::engine::v1::{
        CompileRequest, CompileResponse, Diagnostic, ExportRequest, ExportResponse, InitializeRequest,
        InitializeResponse, ReleaseRequest, RunRequest, RunnerOnly,
    };
    fn again<M: prost::Message + Default + PartialEq + std::fmt::Debug>(message: &M) {
        assert_eq!(&M::decode(message.encode_to_vec().as_slice()).unwrap(), message);
    }
    let file = || [("services/users/extra.test.yaml".to_owned(), "tests: []\n".to_owned())].into();
    again(&InitializeRequest { contract_version: "1.0.0".to_owned() });
    again(&InitializeResponse { contract_version: "1.0.0".to_owned(), vc_version: "0.1.0".to_owned() });
    again(&CompileRequest { overlay: file(), pin: true });
    let diagnostic = Diagnostic { code: "V2001".to_owned(), ..Diagnostic::default() };
    let notices = vec!["a notice".to_owned()];
    again(&CompileResponse { program: "p1".to_owned(), diagnostics: vec![diagnostic], checked: 3, notices });
    again(&ExportRequest { program: "p1".to_owned() });
    let skipped = RunnerOnly {
        path: "services/users/extra.test.yaml".to_owned(),
        test: "users.extra#callsBack".to_owned(),
        callbacks: vec!["cb1".to_owned()],
    };
    again(&ExportResponse { files: file(), runner_only: vec![skipped] });
    again(&ReleaseRequest { program: "p1".to_owned() });
    again(&RunRequest { program: "p2".to_owned(), ..RunRequest::default() });
}

#[test]
fn an_asked_note_takes_its_cost_in_usd() {
    let note = vc_model::AskedNote {
        pipe: "paraphrase".to_owned(),
        api: "rewriters#mini".to_owned(),
        model: Some("rewriter-model".to_owned()),
        variant: 2,
        cached: false,
        cost: Some(15_000_000),
        rewrites_hash: "0123456789ab".to_owned(),
    };
    let asked = wire::Asked::from(&note);
    assert_eq!((asked.variant, asked.cost, asked.rewrites_hash.as_str()), (2, Some(1.5e-5), "0123456789ab"));
    let cached = wire::Asked::from(&vc_model::AskedNote { cached: true, cost: None, model: None, ..note });
    assert_eq!((cached.cached, cached.cost, cached.model), (true, None, None));
}

#[test]
fn known_tags_carry_their_registry_title_and_link_in_order_and_others_are_left_out() {
    let tags = ["smoke", "owasp-llm01", "atlas-aml-t0051", "owasp-llm99", "acme-pii"].map(str::to_owned);
    let known = crate::known_tags(&tags);
    let shown: Vec<String> = known.iter().map(|tag| format!("{} {:?} {}", tag.tag, tag.title, tag.link)).collect();
    assert_eq!(
        shown,
        [
            r#"owasp-llm01 Some("Prompt Injection") https://genai.owasp.org/"#,
            "atlas-aml-t0051 None https://atlas.mitre.org/techniques/AML.T0051",
        ]
    );
}
