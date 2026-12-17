use std::sync::Arc;

use bytes::Bytes;
use http::header::CONTENT_TYPE;
use http::{HeaderMap, HeaderValue, StatusCode};
use serde_json::{Value, json};
use vc_diagnostics::Code;
use vc_model::{
    ActionId, ActionKind, BodySpec, Check, CheckKind, CheckResult, Failure, HookRef, HttpResponse, Matcher, MatcherArg,
    MatcherCall, Method, Origin, OwnerKey, Protocol, RedactRule, StatusPattern, TemplateValue,
};
use vc_testkit::FakeTransport;

use super::Held;
use crate::fixture::{self, Fixture};
use crate::{
    ActionCx, ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PendingCleanup, PipelineParts, Saved,
};

/// A value the run masks.
const SECRET: &str = "s3cr3t-key";

/// A body with partial data and one `FORBIDDEN` error on `user.secretNote`.
fn forbidden() -> Value {
    json!({
        "data": { "createUser": { "id": "u-7", "secretNote": null } },
        "errors": [{ "message": "secretNote is not allowed", "path": ["user", "secretNote"],
                     "extensions": { "code": "FORBIDDEN" } }],
    })
}

fn answer(code: u16, body: &str) -> HttpResponse {
    let body = Bytes::from(body.to_owned());
    let headers = HeaderMap::from_iter([(CONTENT_TYPE, HeaderValue::from_static("application/json"))]);
    HttpResponse {
        status: StatusCode::from_u16(code).unwrap(),
        headers,
        wire_size: body.len() as u64,
        body,
        trailers: HeaderMap::new(),
    }
}

/// A `graphql` api's call, saving `userId` from the response, whose cleanup is a call of its own.
fn creating(protocol: Protocol) -> (Fixture, ActionId, ActionId) {
    let mut fixture = Fixture::new();
    let delete = fixture.call("/graphql");
    let create = fixture.creating("/graphql", delete);
    let saves = fixture.vars(&[("userId", "${response.body.data.createUser.id}")]);
    let api = fixture.api_mut(create);
    (api.protocol, api.method, api.body) = (protocol, Method::Post, BodySpec::None);
    api.save.values = saves;
    (fixture, create, delete)
}

async fn run(call: (Fixture, ActionId), answer: HttpResponse) -> ActionReport {
    ran(call, Frame::default(), answer).await.0
}

/// The report of `call` run in `frame` on `answer`, and the run's context.
async fn ran(
    (fixture, call): (Fixture, ActionId),
    frame: Frame,
    answer: HttpResponse,
) -> (ActionReport, Arc<ActionCx>) {
    let fake = FakeTransport::scripted(vec![Ok(answer)]);
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(fake), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    cx.redactor.hide_values([SECRET]);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame };
    (cx.executors.execute(request).await, cx)
}

/// The step's own `status: code`.
fn status(call: ActionId, code: u16) -> Check {
    let matcher = Matcher::Status(vec![StatusPattern::Code(code)]);
    Check { kind: CheckKind::Status, target: None, matcher, origin: Origin::Action(call), span: fixture::span() }
}

/// Each failed check's kind and code.
fn failed_checks(report: &ActionReport) -> Vec<(CheckKind, Option<String>)> {
    report.checks.iter().filter(|check| !check.passed).map(|check| (check.kind, check.code.clone())).collect()
}

fn codes(report: &ActionReport) -> Vec<String> {
    report.warnings.iter().filter_map(|warning| warning.code.clone()).collect()
}

fn failed_code(report: &ActionReport) -> Option<String> {
    report.outcome.failure().and_then(|failure| failure.code.clone())
}

/// `errors: none`, as the empty list form the compiler lowers it to (D362).
fn no_errors(call: ActionId) -> Check {
    let none = MatcherCall { name: "entries".to_owned(), arg: MatcherArg::Matchers(Vec::new()), span: fixture::span() };
    let matcher = Matcher::All(vec![none]);
    Check { kind: CheckKind::Errors, target: None, matcher, origin: Origin::Action(call), span: fixture::span() }
}

/// `errors: any`, written at `origin`.
fn any_errors(origin: Origin) -> Check {
    let any = MatcherCall {
        name: "empty".to_owned(),
        arg: MatcherArg::Value(TemplateValue::Bool(false)),
        span: fixture::span(),
    };
    Check { kind: CheckKind::Errors, target: None, matcher: Matcher::All(vec![any]), origin, span: fixture::span() }
}

/// A judged check of `kind` on the step, as `passed`.
fn judged(kind: CheckKind, passed: bool) -> CheckResult {
    CheckResult {
        kind,
        target: None,
        origin: Origin::Action(ActionId::new(0)),
        span: fixture::span(),
        passed,
        expected: Value::Null,
        actual: None,
        diff: None,
        error: None,
        code: None,
        score: None,
    }
}

#[tokio::test]
async fn a_200_with_errors_fails_with_v5123_and_holds_back_the_save_and_the_cleanup() {
    let (fixture, create, _) = creating(Protocol::Graphql);
    let report = run((fixture, create), answer(200, &forbidden().to_string())).await;
    assert_eq!(failed_code(&report), Some(Code::V5123.to_string()), "errors fail by default (D855)");
    assert_eq!((report.saved.len(), report.cleanups.len(), report.warnings.len()), (0, 0, 0), "no V5128, no V5129");
    let [status, errors] = &report.checks[..] else { panic!("the status and the default errors check") };
    assert_eq!((status.kind, status.passed), (CheckKind::Status, true));
    assert_eq!((errors.kind, errors.passed, errors.expected.clone()), (CheckKind::Errors, false, json!([])));
    assert!(matches!(errors.origin, Origin::Api(_)), "the default is the api's");
    let listed = errors.actual.as_ref().unwrap()[0]["message"].clone();
    assert_eq!(listed, json!("secretNote is not allowed"));
}

#[tokio::test]
async fn an_errors_check_that_holds_asserts_them_but_the_default_save_and_the_cleanup_stay_held_back() {
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    fixture.action_mut(create).expect.checks = vec![any_errors(Origin::Action(create))];
    let report = run((fixture, create), answer(200, &forbidden().to_string())).await;
    assert_eq!(report.outcome.failure(), None, "errors: {{$empty: false}} holds");
    assert_eq!((report.saved.len(), report.cleanups.len(), report.warnings.len()), (0, 0, 0), "D345, silently");
}

#[tokio::test]
async fn an_explicit_save_on_saves_asserted_errors_but_the_cleanup_stays_held_back() {
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    fixture.api_mut(create).save_on_written = true;
    fixture.action_mut(create).expect.checks = vec![any_errors(Origin::Action(create))];
    let report = run((fixture, create), answer(200, &forbidden().to_string())).await;
    assert_eq!(report.saved.get("userId"), Some(&json!("u-7")), "an explicit saveOn is status only");
    assert_eq!((report.cleanups, report.warnings.len()), (vec![], 0));
}

#[tokio::test]
async fn a_response_without_errors_saves_and_registers_its_cleanup_with_no_warning() {
    for body in [
        json!({ "data": { "createUser": { "id": "u-7" } } }),
        json!({ "data": { "createUser": { "id": "u-7" } }, "errors": [] }),
    ] {
        let (fixture, create, delete) = creating(Protocol::Graphql);
        let report = run((fixture, create), answer(200, &body.to_string())).await;
        assert_eq!(report.saved.get("userId"), Some(&json!("u-7")), "{body}");
        assert_eq!(report.cleanups, vec![PendingCleanup::new(delete)], "{body}");
        assert_eq!((report.outcome.failure(), report.checks.len()), (None, 1), "{body}: the status check only");
    }
}

#[tokio::test]
async fn an_api_with_neither_save_nor_cleanup_still_fails_on_errors() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/graphql");
    fixture.api_mut(call).protocol = Protocol::Graphql;
    let report = run((fixture, call), answer(200, &forbidden().to_string())).await;
    assert_eq!(failed_code(&report), Some(Code::V5123.to_string()));
}

#[tokio::test]
async fn a_failed_errors_check_is_the_failure_and_no_default_check_joins_it() {
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    fixture.action_mut(create).expect.checks = vec![no_errors(create)];
    let report = run((fixture, create), answer(200, &forbidden().to_string())).await;
    assert_eq!(failed_code(&report), Some(Code::V5123.to_string()));
    assert_eq!(failed_checks(&report), [(CheckKind::Errors, Some(Code::V5123.to_string()))], "one, the step's own");
    assert!(matches!(report.checks[1].origin, Origin::Action(_)));
}

#[tokio::test]
async fn a_2xx_body_that_is_not_graphql_fails_with_v5124_and_registers_no_cleanup() {
    let bodies = [
        ("<html>home</html>", "a web page"),
        ("{\"ok\": true}", "an object"),
        ("{\"errors\": {}}", "errors"),
        ("{\"errors\": null}", "a null errors (D363)"),
    ];
    for (body, what) in bodies {
        let (fixture, create, _) = creating(Protocol::Graphql);
        let report = run((fixture, create), answer(200, body)).await;
        assert_eq!(failed_code(&report), Some(Code::V5124.to_string()), "{what}");
        assert_eq!((report.saved.len(), report.cleanups.len(), report.warnings.len()), (0, 0, 0), "{what}");
    }
    let (fixture, create, _) = creating(Protocol::Graphql);
    let report = run((fixture, create), answer(204, "")).await;
    let failure = report.outcome.failure().map(|failure| failure.message.clone());
    assert_eq!(
        failure.as_deref(),
        Some(
            "expect.errors: The response is not a GraphQL response: the body is not a JSON object with `data` or `errors`"
        )
    );
}

#[tokio::test]
async fn a_non_2xx_body_that_is_not_graphql_is_left_to_the_status_check() {
    let (fixture, create, _) = creating(Protocol::Graphql);
    let report = run((fixture, create), answer(400, "<html>bad</html>")).await;
    assert_eq!(failed_code(&report), Some(Code::V5101.to_string()), "the status check fails, not V5124");
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    fixture.action_mut(create).expect.checks = vec![status(create, 400)];
    let report = run((fixture, create), answer(400, "<html>bad</html>")).await;
    assert_eq!((report.outcome.failure(), report.warnings.len()), (None, 0), "a 400 it expects passes");
}

#[tokio::test]
async fn an_http_api_ignores_an_errors_key() {
    let (fixture, create, delete) = creating(Protocol::Http);
    let report = run((fixture, create), answer(200, &forbidden().to_string())).await;
    assert_eq!(report.saved.get("userId"), Some(&json!("u-7")));
    assert_eq!((report.cleanups, report.warnings.len()), (vec![PendingCleanup::new(delete)], 0));
    let (mut fixture, create, _) = creating(Protocol::Http);
    fixture.api_mut(create).save.values.clear();
    assert_eq!(run((fixture, create), answer(200, "<html/>")).await.outcome.failure(), None, "no V5124 on http");
}

#[test]
fn the_default_check_lists_the_errors_unless_one_judged_them() {
    let held = Held::new(Ok(vec![json!({"message": "a"}), json!({"code": "B", "message": "b"})]));
    let at = (Origin::Action(ActionId::new(0)), fixture::span());
    let check = held.defaulted(&[judged(CheckKind::Status, false)], at).unwrap();
    assert_eq!((check.kind, check.passed, check.code), (CheckKind::Errors, false, Some(Code::V5123.to_string())));
    assert_eq!(check.actual, Some(json!([{"message": "a"}, {"code": "B", "message": "b"}])));
    for passed in [true, false] {
        assert!(held.defaulted(&[judged(CheckKind::Errors, passed)], at).is_none(), "judged ({passed})");
    }
    assert!(Held::new(Ok(Vec::new())).defaulted(&[], at).is_none(), "no errors, no check");
}

#[test]
fn an_unread_response_fails_and_holds_everything_back() {
    let unread = Held::new(Err(Failure::new("not GraphQL").with_code(Code::V5124.to_string())));
    let at = (Origin::Action(ActionId::new(3)), fixture::span());
    let reported = unread.reported(Vec::new(), at);
    let failed = |check: &CheckResult| (check.passed, check.origin, check.error.clone(), check.code.clone());
    let expected = (false, at.0, Some("not GraphQL".to_owned()), Some(Code::V5124.to_string()));
    assert_eq!(reported.iter().map(failed).collect::<Vec<_>>(), [expected], "the call's own, at its span");
    assert!(!unread.clean());
    assert!(unread.defaulted(&reported, at).is_none(), "V5124 is the one failure");
    let clean = Held::new(Ok(Vec::new()));
    assert_eq!((clean.reported(Vec::new(), at), clean.clean()), (vec![], true));
}

#[tokio::test]
async fn an_explicit_save_on_with_no_cleanup_saves_on_asserted_errors() {
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    (fixture.api_mut(create).save_on_written, fixture.api_mut(create).cleanup) = (true, None);
    fixture.action_mut(create).expect.checks = vec![any_errors(Origin::Action(create))];
    let report = run((fixture, create), answer(200, &forbidden().to_string())).await;
    assert_eq!(report.saved.get("userId"), Some(&json!("u-7")));
}

#[tokio::test]
async fn the_report_masks_the_runs_values_in_a_warning_and_the_listed_errors() {
    let mut fixture = Fixture::new();
    fixture.program.config.redact_rules = vec![RedactRule::Regex(r"tok\d+".to_owned())];
    let seed = fixture.action(ActionKind::Script(HookRef { file: "hooks.ts".into(), export: "seed".into() }));
    let call = fixture.call("/graphql");
    fixture.api_mut(call).protocol = Protocol::Graphql;
    fixture.api_mut(call).headers = fixture.templates(&[("x-key", "${var.tok42}")]);
    let mut frame = Frame::default();
    let left: Saved = std::iter::once(("tok42".to_owned(), json!("k"))).collect();
    frame.absorb(&fixture.program, seed, &ActionReport { saved: left, ..ActionReport::passed() });
    let body = json!({ "data": null, "errors": [{ "message": format!("bad key {SECRET} for tok42") }] });
    let (report, _) = ran((fixture, call), frame, answer(200, &body.to_string())).await;
    assert_eq!(codes(&report), [Code::V5108.to_string()], "a render warning");
    for warning in &report.warnings {
        let message = &warning.message;
        assert!(!message.contains(SECRET) && !message.contains("tok42"), "masked in the report: {message}");
    }
    let listed = report.checks.iter().find(|check| check.kind == CheckKind::Errors).unwrap();
    let shown = listed.actual.as_ref().unwrap().to_string();
    assert!(shown.contains("bad key ") && !shown.contains(SECRET), "masked like any check's value: {shown}");
}

#[tokio::test]
async fn a_failed_status_check_holds_the_save_back_whatever_the_errors() {
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    fixture.api_mut(create).cleanup = None;
    fixture.action_mut(create).expect.checks = vec![status(create, 201)];
    let report = run((fixture, create), answer(200, &forbidden().to_string())).await;
    assert_eq!(failed_code(&report), Some(Code::V5101.to_string()), "status: 201 fails");
    assert_eq!(report.saved.len(), 0, "the save did not run");
}

#[tokio::test]
async fn v5124_is_the_first_failed_check_and_shows_with_the_others() {
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    fixture.action_mut(create).expect.checks = vec![status(create, 201)];
    let report = run((fixture, create), answer(200, "<html/>")).await;
    let failed = failed_checks(&report);
    let (v5124, v5101) = (Some(Code::V5124.to_string()), Some(Code::V5101.to_string()));
    assert_eq!(failed, [(CheckKind::Errors, v5124.clone()), (CheckKind::Status, v5101)]);
    let unread = &report.checks[0];
    assert_eq!(unread.origin, Origin::Action(create), "the call's own check");
    assert!(unread.error.as_deref().unwrap().starts_with("The response is not"));
    assert_eq!(failed_code(&report), v5124, "the verdict is the first failed check");
}

#[tokio::test]
async fn every_judged_errors_check_gives_way_to_one_v5124_first_and_the_rest_keep_their_order() {
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    let body = Check { kind: CheckKind::Equals, matcher: Matcher::Equals(TemplateValue::Null), ..status(create, 200) };
    let checks = vec![no_errors(create), status(create, 200), any_errors(Origin::Action(create)), body];
    fixture.action_mut(create).expect.checks = checks;
    let report = run((fixture, create), answer(200, "<html/>")).await;
    let kinds: Vec<_> = report.checks.iter().map(|check| check.kind).collect();
    assert_eq!(kinds, [CheckKind::Errors, CheckKind::Status, CheckKind::Equals], "one result per cause, in order");
    assert_eq!((report.checks[0].code.clone(), report.checks[0].passed), (Some(Code::V5124.to_string()), false));
    assert_eq!(failed_code(&report), Some(Code::V5124.to_string()));
}

#[tokio::test]
async fn an_errors_check_that_holds_on_a_null_errors_body_gives_way_to_a_fresh_failed_v5124() {
    let (mut fixture, create, _) = creating(Protocol::Graphql);
    fixture.action_mut(create).expect.checks = vec![no_errors(create)];
    let report = run((fixture, create), answer(200, "{\"errors\": null}")).await;
    let [unread, implied] = &report.checks[..] else { panic!("V5124 and the api's 2xx: {:?}", report.checks) };
    assert_eq!((implied.kind, implied.passed), (CheckKind::Status, true));
    let reason = "The response is not a GraphQL response: the body is not a JSON object with `data` or `errors`";
    let fresh = (unread.passed, unread.code.clone(), &unread.expected, unread.actual.clone(), unread.diff.clone());
    let expected = json!("a GraphQL response");
    assert_eq!(fresh, (false, Some(Code::V5124.to_string()), &expected, Some(json!(reason)), None));
    assert_eq!((unread.origin, failed_code(&report)), (Origin::Action(create), Some(Code::V5124.to_string())));
}

#[tokio::test]
async fn a_load_iteration_judging_only_the_apis_checks_fails_on_errors_the_skipped_step_check_would_assert() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/graphql");
    fixture.api_mut(call).protocol = Protocol::Graphql;
    fixture.action_mut(call).expect.checks = vec![any_errors(Origin::Action(call))];
    let frame = Frame { api_checks_only: true, ..Frame::default() };
    let (report, _) = ran((fixture, call), frame, answer(200, &forbidden().to_string())).await;
    assert_eq!(failed_checks(&report), [(CheckKind::Errors, Some(Code::V5123.to_string()))], "the api's default");
}

#[tokio::test]
async fn an_errors_check_the_step_inherits_from_its_api_ran_so_it_asserts_the_errors() {
    for api_checks_only in [false, true] {
        let mut fixture = Fixture::new();
        let call = fixture.call("/graphql");
        fixture.api_mut(call).protocol = Protocol::Graphql;
        let api = fixture.api_mut(call).id;
        fixture.action_mut(call).expect.checks = vec![any_errors(Origin::Api(api))];
        let frame = Frame { api_checks_only, ..Frame::default() };
        let (report, _) = ran((fixture, call), frame, answer(200, &forbidden().to_string())).await;
        let judged: Vec<_> = report.checks.iter().map(|check| (check.kind, check.passed)).collect();
        assert_eq!(judged, [(CheckKind::Status, true), (CheckKind::Errors, true)], "{api_checks_only}");
        assert_eq!(codes(&report), Vec::<String>::new(), "D123, D365: an inherited check that ran ({api_checks_only})");
    }
}
