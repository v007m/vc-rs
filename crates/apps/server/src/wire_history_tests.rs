use vc_contracts::results::v1 as wire;
use vc_engine::{
    CheckRow, ScoreRow, StoredConversation, StoredFailure, StoredSummary, SummaryScope, SummaryStatus, TestRow,
    Transcript,
};

use super::{conversation, summary, test};

fn row(example_row: Option<u32>, repeat_index: u32) -> TestRow {
    TestRow { test_id: "users.crud#rejectsBadEmail".into(), example_row, repeat_index, ..TestRow::default() }
}

#[test]
fn a_label_marks_the_example_row_and_repeat_from_one() {
    assert_eq!(test(&row(None, 0)).label, "users.crud#rejectsBadEmail");
    assert_eq!(test(&row(Some(1), 0)).label, "users.crud#rejectsBadEmail [row 2]");
    assert_eq!(test(&row(Some(0), 2)).label, "users.crud#rejectsBadEmail [row 1, repeat 3]");
    let named = TestRow { label: Some("users.crud#rejectsBadEmail › missing @".into()), ..row(Some(0), 0) };
    assert_eq!(test(&named).label, "users.crud#rejectsBadEmail › missing @");
}

#[test]
fn a_stored_check_keeps_its_kind_target_and_line() {
    let check = CheckRow {
        kind: "body.match".into(),
        path: Some("items[*].price".into()),
        expected: "> 0".into(),
        file: "services/users/crud.test.yaml".into(),
        line: 9,
        ..CheckRow::default()
    };
    let found = test(&TestRow {
        checks: vec![check, CheckRow { kind: "later".into(), ..CheckRow::default() }],
        ..row(None, 0)
    });
    let [matched, unknown] = found.checks.as_slice() else { panic!("{found:?}") };
    assert_eq!((matched.kind(), matched.target.as_deref()), (wire::CheckKind::Match, Some("items[*].price")));
    assert_eq!(matched.span.as_ref().map(|span| span.start_line), Some(9));
    assert_eq!(unknown.kind(), wire::CheckKind::Unspecified);
}

#[test]
fn a_stored_score_keeps_its_value_verdict_and_gating_threshold() {
    let check = |verdict: &str, gates| CheckRow {
        kind: "scores".into(),
        path: Some("citesPolicy".into()),
        expected: r#"{"$gte":0.75}"#.into(),
        score: Some(ScoreRow { value: Some(0.5), verdict: verdict.into(), gates }),
        ..CheckRow::default()
    };
    let found = test(&TestRow { checks: vec![check("fail", true), check("pass", false)], ..row(None, 0) });
    let kept: Vec<_> = found.checks.iter().filter_map(|check| check.score.clone()).collect();
    let [gated, measured] = kept.as_slice() else { panic!("{found:?}") };
    assert_eq!(
        (gated.value, gated.verdict(), gated.threshold, gated.gates),
        (Some(0.5), wire::ScoreVerdict::Fail, Some(0.75), true)
    );
    assert_eq!(
        (measured.verdict(), measured.threshold),
        (wire::ScoreVerdict::Pass, None),
        "a measured entry has no threshold"
    );
    assert!(gated.scorer.is_empty() && gated.reason.is_empty(), "the history keeps neither (D1208)");
}

#[test]
fn a_stored_summary_and_conversation_reach_the_wire_as_the_run_sent_them() {
    let scope = SummaryScope { picked: true, narrowed: false, total: 6 };
    let failure = StoredFailure { message: "partial".into(), code: Some("V5150".into()), action: None };
    let stored = StoredSummary {
        test: "ai.chat#answers".into(),
        status: SummaryStatus::Partial,
        cells: Vec::new(),
        failure: Some(failure),
        planned: 6,
        ran: 2,
        scope,
    };
    let found = summary(&stored);
    assert_eq!((found.test.as_str(), found.status()), ("ai.chat#answers", wire::SummaryStatus::Partial));
    assert_eq!((found.planned, found.ran, found.total, found.picked), (6, 2, 6, true));
    assert_eq!(
        found.failure.map(|failure| (failure.code, failure.message)),
        Some((Some("V5150".into()), "partial".into()))
    );
    let transcript: Transcript = serde_json::from_value(serde_json::json!({
        "stopped": "max", "elapsedMs": 9, "opening": "where is 4411", "turns": [], "usage": {}, "cost": null, "user": null,
    }))
    .unwrap();
    let talk = StoredConversation { action: "chat".into(), owner: "ai.chat#answers [row 2]".into(), transcript };
    let found = conversation(&talk);
    assert_eq!((found.action.as_str(), found.owner.as_str()), ("chat", "ai.chat#answers [row 2]"));
    let transcript = found.transcript.unwrap_or_default();
    assert_eq!((transcript.stopped.as_str(), transcript.opening.as_deref()), ("max", Some("where is 4411")));
}
