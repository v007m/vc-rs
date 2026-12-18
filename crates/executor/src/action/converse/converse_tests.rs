use std::sync::Arc;

use serde_json::{Value, json};
use vc_model::{
    ActionId, Check, CheckKind, Expect, Matcher, MatcherArg, MatcherCall, Origin, OwnerKey, Path, Segment, Stopped,
    TemplateValue, ToolKind, ToolSource,
};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use crate::fixture::{self, Fixture, json_response};
use crate::loop_fixture::{calling, chat_loop, converse, result, saying};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// The conversation each request sent.
fn sent(recorded: &[Recorded]) -> Vec<Value> {
    recorded.iter().map(|recorded| fixture::sent_json(&recorded.request)["messages"].clone()).collect()
}

fn ai(report: &ActionReport) -> Value {
    report.response.as_deref().map_or(Value::Null, |response| response["ai"].clone())
}

/// The warnings' codes, but the unpriced answer's (V5144): these apis have no price.
fn codes(report: &ActionReport) -> Vec<Option<&str>> {
    let codes = report.warnings.iter().map(|warning| warning.code.as_deref());
    codes.filter(|code| *code != Some("V5144")).collect()
}

/// `expect.ai.loop.stopped: {$in: [answered, max]}`.
fn stopped_in(fixture: &Fixture, call: ActionId) -> Check {
    let words = TemplateValue::List(vec![fixture.value("answered"), fixture.value("max")]);
    let matcher =
        Matcher::All(vec![MatcherCall { name: "in".to_owned(), arg: MatcherArg::Value(words), span: fixture::span() }]);
    let target = Some(Path { segments: vec![Segment::Key("loop".to_owned()), Segment::Key("stopped".to_owned())] });
    Check { kind: CheckKind::Ai, target, matcher, origin: Origin::Action(call), span: fixture::span() }
}

#[tokio::test]
async fn each_turn_carries_the_conversation_on_with_the_tool_results_and_the_last_answers() {
    let fixture = Fixture::new();
    let lookup = result(&fixture, "order ${tool.args.orderId}: ${tool.name} call ${tool.calls} of turn ${tool.turn}");
    let (fixture, call) = chat_loop(5, vec![("lookup", lookup)]);
    let answers = [calling(&[("c1", "lookup", r#"{"orderId":"4411"}"#)]), saying("It is processing.")];
    let (report, recorded) = converse(fixture, call, &answers).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    let sent = sent(&recorded);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1][1]["tool_calls"][0]["id"], json!("c1"), "the model's turn goes back verbatim");
    let reply = json!({"role": "tool", "tool_call_id": "c1", "content": "order 4411: lookup call 1 of turn 1"});
    assert_eq!(sent[1][2], reply);
    let ai = ai(&report);
    assert_eq!(
        (&ai["text"], &ai["finishReason"], &ai["model"]),
        (&json!("It is processing."), &json!("stop"), &json!("m-2"))
    );
    assert_eq!(ai["loop"]["stopped"], json!("answered"));
    assert_eq!(ai["usage"]["inputTokens"], json!(30), "summed over the turns");
    assert_eq!(ai["usage"]["cachedTokens"], Value::Null, "no turn sent it");
    assert_eq!(ai["cost"], Value::Null, "no price");
    assert_eq!(ai["toolCalls"][0]["result"], json!("order 4411: lookup call 1 of turn 1"));
    assert_eq!(
        (ai["turns"].as_array().map(Vec::len), &ai["turns"][0]["toolCalls"][0]["name"]),
        (Some(2), &json!("lookup"))
    );
    let messages = ai["messages"].as_array().cloned().unwrap_or_default();
    assert_eq!((messages.len(), &messages[3]["content"]), (4, &json!("It is processing.")), "the whole history");
    assert_eq!(report.exchanges.len(), 2);
}

#[tokio::test]
async fn the_report_notes_each_turn_and_carries_the_transcript() {
    let fixture = Fixture::new();
    let (fixture, call) = chat_loop(5, vec![("lookup", result(&fixture, "ok"))]);
    let api = fixture.program.actions[call.index() as usize].kind.clone();
    let answers = [calling(&[("c1", "lookup", "{}")]), saying("done")];
    let (report, _) = converse(fixture, call, &answers).await;
    let looped = report.looped.as_deref().expect("a looped report");
    assert_eq!(looped.notes.len(), 2, "one note per exchange");
    let vc_model::ActionKind::Call(api) = api else { unreachable!() };
    assert!(looped.notes.iter().all(|note| note.api == Some(api) && note.ai.is_some()), "each turn is an ai call");
    let outputs: Vec<_> = looped.notes.iter().map(|note| note.ai.and_then(|ai| ai.output_tokens)).collect();
    assert_eq!(outputs, [Some(5), Some(3)]);
    let transcript = &looped.transcript;
    assert_eq!(
        (transcript.stopped, transcript.turns.len(), transcript.opening.as_deref()),
        (Stopped::Answered, 2, Some("Where is order 4411?"))
    );
    assert_eq!((transcript.turns[0].exchange, transcript.turns[1].exchange), (0, 1));
    assert_eq!(transcript.turns[0].tools[0].kind, Some(ToolKind::Result));
}

#[tokio::test]
async fn at_max_the_step_fails_with_v5153_naming_the_tools_unless_the_author_checks_loop_stopped() {
    let fixture = Fixture::new();
    let (fixture, call) = chat_loop(2, vec![("lookup", result(&fixture, "again"))]);
    let answers = [calling(&[("c1", "lookup", "{}")]), calling(&[("c2", "lookup", "{}"), ("c3", "cancel", "{}")])];
    let (report, recorded) = converse(fixture, call, &answers).await;
    assert_eq!(recorded.len(), 2, "max model calls");
    let failure = report.outcome.failure().expect("fails at max");
    assert_eq!(failure.code.as_deref(), Some("V5153"));
    assert!(
        failure.message.contains("the loop stopped at `max: 2` with the model still calling tools (lookup, cancel)"),
        "{}",
        failure.message
    );
    assert_eq!(ai(&report)["loop"]["stopped"], json!("max"));
    let unrun = &ai(&report)["toolCalls"][1];
    assert_eq!(
        (&unrun["name"], &unrun["error"]),
        (&json!("lookup"), &json!("not run: the conversation stopped (max)"))
    );

    let fixture = Fixture::new();
    let (mut fixture, call) = chat_loop(2, vec![("lookup", result(&fixture, "again"))]);
    let own = stopped_in(&fixture, call);
    fixture.action_mut(call).expect = Expect { checks: vec![own], replace: false };
    let (report, _) = converse(fixture, call, &answers).await;
    assert!(report.outcome.failure().is_none(), "an own check replaces the default: {:?}", report.outcome);
}

#[tokio::test]
async fn an_unknown_tool_and_a_missing_argument_give_error_results_and_v5154() {
    let fixture = Fixture::new();
    let (fixture, call) = chat_loop(5, vec![("lookup", result(&fixture, "${tool.args.orderId}"))]);
    let answers = [calling(&[("c1", "ghost", "{}"), ("c2", "lookup", "{}")]), saying("sorry")];
    let (report, recorded) = converse(fixture, call, &answers).await;
    assert!(report.outcome.failure().is_none(), "the model's mistakes do not fail the step");
    assert_eq!(codes(&report), [Some("V5154"), Some("V5154")]);
    let replies = &sent(&recorded)[1];
    assert_eq!(replies[2]["content"], json!(r#"{"error":"unknown tool ghost"}"#));
    let missing = replies[3]["content"].as_str().unwrap_or_default();
    assert!(missing.contains("tool.args.orderId"), "{missing}");
    let calls = &ai(&report)["toolCalls"];
    assert_eq!((&calls[0]["error"], &calls[0]["result"]), (&json!("unknown tool ghost"), &Value::Null));
}

#[tokio::test]
async fn results_go_in_order_and_repeat_the_last_and_an_error_entry_warns_nothing() {
    let fixture = Fixture::new();
    let results = ToolSource::Results(vec![fixture.value("first"), fixture.value("second")]);
    let error = ToolSource::Error(fixture.template("out of stock"));
    let (fixture, call) = chat_loop(5, vec![("next", results), ("buy", error)]);
    let answers = [
        calling(&[("c1", "next", "{}"), ("c2", "next", "{}"), ("c3", "next", "{}"), ("c4", "buy", "{}")]),
        saying("done"),
    ];
    let (report, recorded) = converse(fixture, call, &answers).await;
    assert_eq!(codes(&report), [] as [Option<&str>; 0]);
    let contents: Vec<Value> =
        sent(&recorded)[1].as_array().unwrap()[2..].iter().map(|reply| reply["content"].clone()).collect();
    assert_eq!(contents, [json!("first"), json!("second"), json!("second"), json!(r#"{"error":"out of stock"}"#)]);
}

#[tokio::test]
async fn until_stops_the_loop_before_the_turn_s_tools_run() {
    let fixture = Fixture::new();
    let (mut fixture, call) = chat_loop(5, vec![("lookup", result(&fixture, "x"))]);
    let target = Some(Path { segments: vec![Segment::Key("finishReason".to_owned())] });
    let matcher = Matcher::Equals(fixture.value("tool_calls"));
    let check = Check { kind: CheckKind::Ai, target, matcher, origin: Origin::Action(call), span: fixture::span() };
    if let Some(spec) = fixture.action_mut(call).agent_loop.as_mut() {
        spec.until = Some(Expect { checks: vec![check], replace: false });
    }
    let (report, recorded) = converse(fixture, call, &[calling(&[("c1", "lookup", "{}")])]).await;
    assert_eq!(recorded.len(), 1);
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert_eq!(ai(&report)["loop"]["stopped"], json!("until"));
}

#[tokio::test]
async fn a_failed_turn_stops_with_error_and_the_status_check_fails_the_step() {
    let fixture = Fixture::new();
    let (fixture, call) = chat_loop(5, vec![("lookup", result(&fixture, "x"))]);
    let answers = vec![Ok(json_response(200, &calling(&[("c1", "lookup", "{}")]))), Ok(json_response(500, &json!({})))];
    let (transport, _) = RecordingTransport::new(Arc::new(FakeTransport::scripted(answers)));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    let report = cx.executors.execute(request).await;
    let failure = report.outcome.failure().expect("a failed status");
    assert!(failure.message.contains("status"), "{}", failure.message);
    let looped = report.looped.as_deref().expect("its transcript");
    assert_eq!((looped.transcript.stopped, report.exchanges.len()), (Stopped::Error, 2));
}

#[tokio::test]
async fn a_2xx_turn_the_format_cannot_read_stops_with_error_and_fails_the_step_with_v5143() {
    let fixture = Fixture::new();
    let (fixture, call) = chat_loop(5, vec![("lookup", result(&fixture, "x"))]);
    let (report, recorded) = converse(fixture, call, &[calling(&[("c1", "lookup", "{}")]), json!({"ok": true})]).await;
    assert_eq!(recorded.len(), 2);
    let failure = report.outcome.failure().expect("an answer that does not fit fails");
    assert_eq!(failure.code.as_deref(), Some("V5143"), "{}", failure.message);
    assert_eq!(report.looped.as_deref().map(|looped| looped.transcript.stopped), Some(Stopped::Error));
}

#[tokio::test]
async fn a_conversation_cut_short_masks_the_warnings_it_raised_before_its_report_leaves() {
    let fixture = Fixture::new();
    let (fixture, call) = chat_loop(5, vec![("lookup", result(&fixture, "x"))]);
    let refused = Err(vc_interfaces::TransportError::Connect { host: "llm.test:80".into(), reason: "refused".into() });
    let answers = vec![Ok(json_response(200, &calling(&[("c1", "sk-planted-7f3a", "{}")]))), refused];
    let (transport, _) = RecordingTransport::new(Arc::new(FakeTransport::scripted(answers)));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    cx.redactor.hide_values(["sk-planted-7f3a"]);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    let report = cx.executors.execute(request).await;
    assert!(report.outcome.failure().is_some(), "the second send failed");
    assert_eq!(codes(&report), [Some("V5154")], "the unknown tool warned before the conversation broke");
    let leaked: Vec<&str> = report.warnings.iter().map(|warning| warning.message.as_str()).collect();
    assert!(leaked.iter().all(|message| !message.contains("sk-planted-7f3a")), "{leaked:?}");
}
