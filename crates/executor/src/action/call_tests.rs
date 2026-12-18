use std::sync::Arc;
use std::time::Duration as StdDuration;

use bytes::Bytes;
use http::HeaderValue;
use http::header::{AUTHORIZATION, CONTENT_TYPE};
use indexmap::IndexMap;
use serde_json::{Value, json};
use tokio::time::Instant;
use vc_diagnostics::Code;
use vc_model::{
    ActionId, ActionKind, BodySpec, Check, CheckKind, Expect, HttpResponse, Matcher, Method, Origin, OwnerKey, Path,
    Poll, Segment, Size, StatusPattern, TemplateValue,
};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use crate::fixture;
use crate::fixture::{Fixture, Server, json_response};
use crate::{
    ActionExecutors, ActionReport, ActionRequest, BodyFiles, Frame, HostLimits, MASKED, PendingCleanup, PipelineParts,
    Saved, Unread,
};

/// Runs `action` in `frame` against a transport answering `answers` in turn, recording what
/// was sent.
async fn send(
    fixture: Fixture,
    action: ActionId,
    frame: Frame,
    answers: Vec<HttpResponse>,
) -> (ActionReport, Vec<Recorded>) {
    send_as(fixture, (action, OwnerKey::Run), frame, answers).await
}

/// As [`send`], with `action` owned by `owner`.
async fn send_as(
    fixture: Fixture,
    (action, owner): (ActionId, OwnerKey),
    frame: Frame,
    answers: Vec<HttpResponse>,
) -> (ActionReport, Vec<Recorded>) {
    let fake = FakeTransport::scripted(answers.into_iter().map(Ok).collect());
    let (transport, recordings) = RecordingTransport::new(Arc::new(fake));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action, owner, cx: Arc::clone(&cx), frame };
    let report = cx.executors.execute(request).await;
    (report, recordings.take())
}

fn code(report: &ActionReport) -> Option<String> {
    report.outcome.failure().and_then(|failure| failure.code.clone())
}

fn saved(value: Value) -> Saved {
    let Value::Object(map) = value else { unreachable!("an object") };
    map
}

#[tokio::test]
async fn the_request_is_rendered_from_every_level_of_the_scope() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/users");
    let mut vars = fixture.vars(&[("userId", "u-1"), ("email", "e@x"), ("greeting", "a"), ("name", "b c")]);
    vars.extend([(fixture.var("page"), TemplateValue::Number(2.into())), (fixture.var("region"), TemplateValue::Null)]);
    fixture.program.config.vars.values = vars;
    fixture.program.config.defaults.headers = fixture.templates(&[("x-trace", "t-${var.page}"), ("x-api", "config")]);
    fixture.group_mut().base_url = Some(fixture.template("http://api.test/v1"));
    fixture.group_mut().headers = fixture.templates(&[("accept", "application/json")]);
    let api_query =
        fixture.templates(&[("page", "${var.page}"), ("tags", "${var.greeting}"), ("region", "${var.region}")]);
    let api_headers = fixture.templates(&[("x-api", "api"), ("accept", "${var.region}")]);
    let body = TemplateValue::Map([("email".to_owned(), fixture.value("${var.email}"))].into());
    let path = fixture.template("/users/${var.userId}");
    let api = fixture.api_mut(call);
    (api.method, api.path, api.query, api.headers, api.body) =
        (Method::Post, path, api_query, api_headers, BodySpec::Json(body));
    let action_query = fixture.templates(&[("page", "3"), ("q", "${var.name}")]);
    let action_headers = fixture.templates(&[("x-api", "action")]);
    (fixture.action_mut(call).query, fixture.action_mut(call).headers) = (action_query, action_headers);
    let (report, sent) = send(fixture, call, Frame::default(), vec![vc_testkit::status(201)]).await;
    assert_eq!(report.outcome.failure(), None);
    let request = &sent[0].request;
    assert_eq!(
        (request.method.as_str(), request.uri.to_string()),
        ("POST", "http://api.test/v1/users/u-1?page=3&tags=a&q=b%20c".to_owned())
    );
    let headers: Vec<_> =
        request.headers.iter().map(|(name, value)| (name.as_str(), value.to_str().unwrap())).collect();
    assert_eq!(headers, [("x-trace", "t-2"), ("x-api", "action"), ("content-type", "application/json")]);
    assert_eq!(request.body, Bytes::from(r#"{"email":"e@x"}"#));
}

#[tokio::test]
async fn a_list_repeats_its_query_key_and_unreserved_characters_stay() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/users?fixed=1");
    let tags = TemplateValue::List(vec![fixture.value("a-b_c.d~e"), TemplateValue::Null, fixture.value("x&y=z")]);
    fixture.action_mut(call).vars.values = [(fixture.var("greeting"), tags)].into();
    fixture.api_mut(call).query = fixture.templates(&[("tag s", "${var.greeting}")]);
    let (_, sent) = send(fixture, call, Frame::default(), vec![vc_testkit::status(200)]).await;
    let uri = sent[0].request.uri.to_string();
    assert_eq!(uri, "http://api.test/users?fixed=1&tag%20s=a-b_c.d~e&tag%20s=x%26y%3Dz");
}

/// What a `GET /body` with `body` and `headers` sent: its body and `content-type`, or the
/// failure code when nothing was sent.
async fn sent_body(
    body: impl FnOnce(&mut Fixture) -> BodySpec,
    headers: &[(&str, &str)],
) -> Result<(Bytes, String), Option<String>> {
    let mut fixture = Fixture::new();
    let call = fixture.call("/body");
    let body = body(&mut fixture);
    fixture.api_mut(call).headers = fixture.templates(headers);
    fixture.api_mut(call).body = body;
    let (report, sent) = send(fixture, call, Frame::default(), vec![vc_testkit::status(200)]).await;
    let recorded = sent.first().ok_or_else(|| code(&report))?;
    let kind = recorded.request.headers.get(CONTENT_TYPE).and_then(|kind| kind.to_str().ok()).unwrap_or_default();
    Ok((recorded.request.body.clone(), kind.to_owned()))
}

/// The action a [`sent_body`] body is sent by: the fixture's last.
fn sender(fixture: &Fixture) -> ActionId {
    ActionId::new(u32::try_from(fixture.program.actions.len() - 1).unwrap())
}

/// A written map body of `pairs`.
fn written(pairs: Vec<(&str, TemplateValue)>) -> TemplateValue {
    TemplateValue::Map(pairs.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

/// A written `{$file: path}` map.
fn file_map(path: &str) -> TemplateValue {
    written(vec![("$file", TemplateValue::String(fixture::literal(path)))])
}

fn object(pairs: &[(&str, i32)]) -> TemplateValue {
    TemplateValue::Map(pairs.iter().map(|(key, n)| ((*key).to_owned(), TemplateValue::Number((*n).into()))).collect())
}

#[tokio::test]
async fn each_body_kind_sets_its_content_type_unless_one_is_given() {
    let text =
        sent_body(|fixture| BodySpec::Text(fixture.template("hi ${var.greeting | default('there')}")), &[]).await;
    assert_eq!(text, Ok((Bytes::from("hi there"), "text/plain; charset=utf-8".to_owned())));
    let bytes = sent_body(|_| BodySpec::Base64(fixture::literal(" aGk= ")), &[("content-type", "image/png")]).await;
    assert_eq!(bytes, Ok((Bytes::from("hi"), "image/png".to_owned())));
    let raw = sent_body(|_| BodySpec::Base64(fixture::literal("aGk=")), &[]).await;
    assert_eq!(raw, Ok((Bytes::from("hi"), "application/octet-stream".to_owned())));
    let extended = sent_body(
        |fixture| {
            fixture.program.config.vars.values = [(fixture.var("token"), object(&[("a", 1), ("c", 3)]))].into();
            let remove = vec![Path { segments: vec![Segment::Key("c".to_owned())] }];
            BodySpec::Extend { base: fixture.template("${var.token}"), changes: object(&[("b", 2)]), remove }
        },
        &[],
    )
    .await;
    assert_eq!(extended, Ok((Bytes::from(r#"{"a":1,"b":2}"#), "application/json".to_owned())));
}

#[tokio::test]
async fn a_body_that_is_one_template_for_an_object_or_list_is_sent_as_json() {
    for (payload, sent) in [
        (object(&[("a", 1), ("b", 2)]), r#"{"a":1,"b":2}"#),
        (TemplateValue::List(vec![TemplateValue::Number(1.into())]), "[1]"),
    ] {
        let body = sent_body(
            |fixture| {
                fixture.program.config.vars.values = [(fixture.var("token"), payload)].into();
                BodySpec::Text(fixture.template("${var.token}"))
            },
            &[],
        )
        .await;
        assert_eq!(body, Ok((Bytes::from(sent), "application/json".to_owned())));
    }
}

#[tokio::test]
async fn a_file_body_sends_the_bytes_read_before_the_run_with_its_extensions_type() {
    let logo = Bytes::from_static(&[0x89, b'P', 0xff, 0]);
    let file = |path: &'static str| {
        let logo = logo.clone();
        move |fixture: &mut Fixture| {
            fixture.bodies = BodyFiles::new([((sender(fixture), String::new()), Ok(logo))]);
            BodySpec::File(fixture::literal(path))
        }
    };
    let png = sent_body(file("services/users/logo.png"), &[]).await;
    assert_eq!(png, Ok((logo.clone(), "image/png".to_owned())));
    let given = sent_body(file("dump.bin"), &[("content-type", "application/x-thing")]).await;
    assert_eq!(given, Ok((logo.clone(), "application/x-thing".to_owned())), "a header given is kept");
    assert_eq!(sent_body(file("dump.bin"), &[]).await, Ok((logo, "application/octet-stream".to_owned())));
}

#[tokio::test]
async fn a_body_that_is_one_reference_to_a_map_is_sent_as_json() {
    let lone = |fixture: &mut Fixture| {
        fixture.program.config.vars.values = [(fixture.var("token"), object(&[("a", 1)]))].into();
        BodySpec::Text(fixture.template("${var.token}"))
    };
    assert_eq!(sent_body(lone, &[]).await, Ok((Bytes::from(r#"{"a":1}"#), "application/json".to_owned())));
}

#[tokio::test]
async fn a_json_body_sends_a_file_map_as_written() {
    let json = sent_body(|_| BodySpec::Json(written(vec![("doc", file_map("a.pdf"))])), &[]).await;
    assert_eq!(json, Ok((Bytes::from(r#"{"doc":{"$file":"a.pdf"}}"#), "application/json".to_owned())));
}

#[tokio::test]
async fn multipart_file_parts_are_the_bytes_read_at_their_pointer() {
    let parts = |fixture: &mut Fixture| {
        let at = |pointer: &str| (sender(fixture), pointer.to_owned());
        fixture.bodies =
            BodyFiles::new([(at("/doc"), Ok(Bytes::from("pdf"))), (at("/scans/0"), Ok(Bytes::from("png")))]);
        BodySpec::Json(written(vec![
            ("doc", file_map("a.pdf")),
            ("scans", TemplateValue::List(vec![file_map("b.png")])),
        ]))
    };
    let (body, kind) = sent_body(parts, &[("content-type", "multipart/form-data; boundary=b")]).await.unwrap();
    assert_eq!(kind, "multipart/form-data; boundary=b");
    let body = String::from_utf8_lossy(&body).into_owned();
    assert!(body.contains("filename=\"a.pdf\"\r\nContent-Type: application/pdf\r\n\r\npdf\r\n"), "{body}");
    assert!(body.contains("filename=\"b.png\"\r\nContent-Type: image/png\r\n\r\npng\r\n"), "{body}");
}

#[tokio::test]
async fn a_multipart_file_part_with_a_templated_path_or_from_a_reference_fails_with_v5111() {
    let v5111 = Err(Some(Code::V5111.to_string()));
    let multipart = [("content-type", "multipart/form-data")];
    let templated = |fixture: &mut Fixture| {
        fixture.bodies = BodyFiles::new([((sender(fixture), "/doc".to_owned()), Err(Unread::Templated))]);
        let path = written(vec![("$file", fixture.value("${var.greeting}.pdf"))]);
        BodySpec::Json(written(vec![("doc", path)]))
    };
    assert_eq!(sent_body(templated, &multipart).await, v5111);
    let referenced = |fixture: &mut Fixture| {
        fixture.program.config.vars.values = [(fixture.var("token"), file_map("a.pdf"))].into();
        BodySpec::Json(written(vec![("doc", fixture.value("${var.token}"))]))
    };
    assert_eq!(sent_body(referenced, &multipart).await, v5111);
}

#[tokio::test]
async fn bodies_and_headers_that_cannot_be_built_fail_before_sending() {
    let v5111 = Err(Some(Code::V5111.to_string()));
    assert_eq!(sent_body(|_| BodySpec::Base64(fixture::literal("not base64!")), &[]).await, v5111);
    assert_eq!(sent_body(|_| BodySpec::File(fixture::literal("avatar.png")), &[]).await, v5111, "not read");
    let unreadable = |fixture: &mut Fixture| {
        let gone = Err(Unread::Failed("no such file".to_owned()));
        fixture.bodies = BodyFiles::new([((sender(fixture), String::new()), gone)]);
        BodySpec::File(fixture::literal("gone.png"))
    };
    assert_eq!(sent_body(unreadable, &[]).await, v5111);
    let templated = |fixture: &mut Fixture| BodySpec::File(fixture.template("${var.greeting}.png"));
    assert_eq!(sent_body(templated, &[]).await, v5111);
    assert_eq!(sent_body(|_| BodySpec::Form(IndexMap::new()), &[]).await, v5111);
    assert_eq!(sent_body(|_| BodySpec::Multipart(IndexMap::new()), &[]).await, v5111);
    assert_eq!(sent_body(|_| BodySpec::None, &[("x-bad", "line\nbreak")]).await, v5111);
    assert_eq!(sent_body(|_| BodySpec::None, &[("bad name", "x")]).await, v5111);
}

#[tokio::test]
async fn saves_run_the_apis_then_the_actions_against_the_response_and_request() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/users");
    let body = TemplateValue::Map([("email".to_owned(), fixture.value("e@x"))].into());
    fixture.api_mut(call).body = BodySpec::Json(body);
    let api_saves = fixture.vars(&[("userId", "${response.body.id}"), ("email", "${request.body.email}")]);
    fixture.api_mut(call).save.values = api_saves;
    let action_saves = fixture.vars(&[("userId", "${response.body.id}-mine"), ("name", "${response.status}")]);
    fixture.action_mut(call).save.values = action_saves;
    let (report, _) = send(fixture, call, Frame::default(), vec![json_response(201, &json!({ "id": 7 }))]).await;
    assert_eq!(report.outcome.failure(), None);
    assert_eq!(report.saved, saved(json!({ "userId": "7-mine", "email": "e@x", "name": 201 })));
    let timing = json!({ "total": 0.0, "firstByte": 0.0, "download": 0.0, "dns": 0.0, "connect": 0.0, "tls": 0.0 });
    let headers = json!({ "content-type": "application/json" });
    let response = json!({ "status": 201, "headers": headers, "body": { "id": 7 }, "timing": timing });
    assert_eq!(report.response.as_deref(), Some(&response));
}

/// A `POST /users` whose api's cleanup is an action with `cleanup_vars`.
fn creating(cleanup_vars: &[(&str, &str)]) -> (Fixture, ActionId, ActionId) {
    let mut fixture = Fixture::new();
    let delete = fixture.call("/users");
    fixture.action_mut(delete).vars.values = fixture.vars(cleanup_vars);
    fixture.program.config.vars.values = fixture.vars(&[("greeting", "hello")]);
    let create = fixture.creating("/users", delete);
    (fixture, create, delete)
}

#[tokio::test]
async fn the_cleanup_is_registered_with_its_vars_rendered_against_the_response() {
    let (fixture, create, delete) = creating(&[("userId", "${response.body.id}"), ("name", "${var.greeting}")]);
    let (report, _) = send(fixture, create, Frame::default(), vec![json_response(201, &json!({ "id": 7 }))]).await;
    let vars = saved(json!({ "userId": 7, "name": "hello" }));
    assert_eq!(report.cleanups, vec![PendingCleanup::new(delete).with_vars(vars)]);
}

#[tokio::test]
async fn a_call_run_as_a_cleanup_registers_none() {
    let (fixture, create, _) = creating(&[]);
    let frame = Frame::default().cleaning(&Arc::new(Saved::new()));
    let (report, _) = send(fixture, create, frame, vec![vc_testkit::status(201)]).await;
    assert_eq!((report.outcome.failure(), report.cleanups), (None, vec![]));
}

#[tokio::test]
async fn a_failed_save_keeps_the_cleanup_and_a_failed_cleanup_var_drops_it() {
    let (mut fixture, create, delete) = creating(&[]);
    fixture.action_mut(create).save.values = fixture.vars(&[("userId", "${response.body.missing}")]);
    let (report, _) = send(fixture, create, Frame::default(), vec![json_response(201, &json!({}))]).await;
    assert_eq!(code(&report), Some(Code::V5111.to_string()));
    assert_eq!(report.cleanups, vec![PendingCleanup::new(delete)], "what was created is still cleaned up");
    let (fixture, create, _) = creating(&[("userId", "${response.body.missing}")]);
    let (report, _) = send(fixture, create, Frame::default(), vec![json_response(201, &json!({}))]).await;
    assert_eq!((code(&report), report.cleanups), (Some(Code::V5111.to_string()), vec![]));
}

#[tokio::test]
async fn a_reuse_runs_its_steps_with_their_saves_step_ids_and_its_callers_vars() {
    let mut fixture = Fixture::new();
    let create = fixture.call("/users");
    fixture.action_mut(create).id = Some(fixture.sym("created"));
    fixture.action_mut(create).save.values = fixture.vars(&[("userId", "${response.body.id}")]);
    let get = fixture.call("/users");
    fixture.api_mut(get).path = fixture.template("/users/${var.userId}/${created.body.id}/${var.region}/${var.name}");
    let reused = fixture.test(vec![create, get], None);
    fixture.test_mut(reused).vars.values = fixture.vars(&[("region", "test"), ("name", "n")]);
    let reuse = fixture.action(ActionKind::Test(reused));
    fixture.action_mut(reuse).vars.values = fixture.vars(&[("region", "eu")]);
    let answers = vec![json_response(201, &json!({ "id": 7 })), json_response(200, &json!({ "ok": true }))];
    let (report, sent) = send(fixture, reuse, Frame::default(), answers).await;
    assert_eq!(report.outcome.failure(), None);
    assert_eq!(sent.get(1).map(|recorded| recorded.request.uri.path()), Some("/users/7/7/eu/n"));
    assert_eq!(report.saved, saved(json!({ "userId": 7 })));
    assert_eq!(report.response.map(|response| response["body"].clone()), Some(json!({ "ok": true })));
    assert_eq!(report.exchanges.len(), 2, "a reuse reports each step's exchange");
}

#[tokio::test]
async fn the_exchange_is_reported_whole_so_the_redactor_masks_it_before_any_cut() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/users");
    fixture.api_mut(call).body = BodySpec::Json(fixture.value("abcdefghij"));
    fixture.program.config.history.max_body_size = Size::from_bytes(4);
    let (report, _) = send(fixture, call, Frame::default(), vec![json_response(200, &json!({ "id": 7 }))]).await;
    let [exchange] = report.exchanges.as_slice() else { panic!("one exchange: {:?}", report.exchanges) };
    let bodies = (exchange.request.body.as_ref(), exchange.response.body.as_ref());
    assert_eq!(bodies, (&b"\"abcdefghij\""[..], &b"{\"id\":7}"[..]));
    assert_eq!(report.response.map(|response| response["body"].clone()), Some(json!({ "id": 7 })));
}

#[tokio::test]
async fn a_reused_test_s_steps_read_its_own_file_vars_not_the_caller_s() {
    let mut fixture = Fixture::new();
    let get = fixture.call("/users");
    fixture.api_mut(get).path = fixture.template("/users/${var.region}");
    let reused = fixture.test(vec![get], None);
    let other = fixture.test_file("orders.flow");
    fixture.test_mut(reused).file = other;
    let (theirs, ours) = (fixture.vars(&[("region", "reused")]), fixture.vars(&[("region", "caller")]));
    fixture.program.test_files.get_mut(&other).unwrap().vars.values = theirs;
    let file = fixture.file;
    fixture.program.test_files.get_mut(&file).unwrap().vars.values = ours;
    let reuse = fixture.action(ActionKind::Test(reused));
    let answers = vec![json_response(200, &json!({}))];
    let (report, sent) = send_as(fixture, (reuse, OwnerKey::File(file)), Frame::default(), answers).await;
    assert_eq!(report.outcome.failure(), None);
    assert_eq!(sent.first().map(|recorded| recorded.request.uri.path()), Some("/users/reused"));
}

/// A check of `kind` on `target` written on `action`.
fn expecting(kind: CheckKind, target: Option<&str>, matcher: Matcher) -> impl Fn(ActionId) -> Check {
    let target = target.map(|key| Path { segments: vec![Segment::Key(key.to_owned())] });
    move |action| Check {
        kind,
        target: target.clone(),
        matcher: matcher.clone(),
        origin: Origin::Action(action),
        span: fixture::span(),
    }
}

#[tokio::test]
async fn the_api_s_default_status_check_is_2xx_unless_the_action_checks_the_status() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/users");
    let ActionKind::Call(api) = fixture.action_mut(call).kind else { unreachable!("a call") };
    let (report, _) = send(fixture, call, Frame::default(), vec![vc_testkit::status(500)]).await;
    assert_eq!(code(&report), Some(Code::V5101.to_string()));
    let check = &report.checks[0];
    assert_eq!(
        (check.kind, check.origin, check.passed, check.actual.clone()),
        (CheckKind::Status, Origin::Api(api), false, Some(json!(500)))
    );
    let mut fixture = Fixture::new();
    let call = fixture.call("/users");
    let status_500 = expecting(CheckKind::Status, None, Matcher::Status(vec![StatusPattern::Code(500)]));
    fixture.action_mut(call).expect.checks = vec![status_500(call)];
    fixture.action_mut(call).save.values = fixture.vars(&[("code", "${response.status}")]);
    let (report, _) = send(fixture, call, Frame::default(), vec![vc_testkit::status(500)]).await;
    assert_eq!((report.outcome.failure(), report.checks.len()), (None, 1));
    assert_eq!(report.saved, saved(json!({ "code": 500 })));
}

#[tokio::test]
async fn a_failed_check_fails_the_call_skips_its_saves_and_keeps_its_cleanup() {
    let (mut fixture, create, delete) = creating(&[]);
    let body = TemplateValue::Map([("id".to_owned(), TemplateValue::Number(8.into()))].into());
    fixture.action_mut(create).expect.checks = vec![expecting(CheckKind::Equals, None, Matcher::Equals(body))(create)];
    fixture.action_mut(create).save.values = fixture.vars(&[("userId", "${response.body.id}")]);
    let (report, _) = send(fixture, create, Frame::default(), vec![json_response(201, &json!({ "id": 7 }))]).await;
    let failure = report.outcome.failure().cloned().unwrap_or_else(|| unreachable!("the body differs"));
    assert_eq!((failure.code, failure.action), (Some(Code::V5101.to_string()), Some(create)));
    assert!(failure.message.contains("+  \"id\": 7"), "{}", failure.message);
    assert_eq!((report.saved, report.cleanups), (Saved::new(), vec![PendingCleanup::new(delete)]));
    assert_eq!(report.checks.iter().map(|check| check.passed).collect::<Vec<_>>(), [true, false]);
}

#[tokio::test]
async fn a_masked_header_never_shows_in_a_check_or_a_failure() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/users");
    fixture.program.config.redact_headers = vec!["X-Session".to_owned()];
    let header = |name| {
        expecting(CheckKind::Header, Some(name), Matcher::Equals(TemplateValue::String(fixture::literal("x"))))(call)
    };
    fixture.action_mut(call).expect.checks = vec![header("authorization"), header("x-session")];
    let mut response = vc_testkit::status(200);
    response.headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer s3cret"));
    response.headers.insert("x-session", HeaderValue::from_static("s3ssion"));
    let (report, _) = send(fixture, call, Frame::default(), vec![response]).await;
    let failure = report.outcome.failure().map(|failure| failure.message.clone()).unwrap_or_default();
    assert!(failure.contains(MASKED) && !failure.contains("s3cret"), "{failure}");
    let shown = format!("{:?}", report.checks);
    assert!(!shown.contains("s3cret") && !shown.contains("s3ssion"), "{shown}");
}

#[tokio::test(start_paused = true)]
async fn poll_sends_until_its_checks_hold_or_its_timeout_passes() {
    let polling = || {
        let mut fixture = Fixture::new();
        let call = fixture.call("/jobs");
        let ok = expecting(CheckKind::Status, None, Matcher::Status(vec![StatusPattern::Code(200)]));
        let secs = |secs| vc_model::Duration::new(StdDuration::from_secs(secs));
        let until = Expect { checks: vec![ok(call)], replace: false };
        fixture.action_mut(call).poll = Some(Poll { until, every: secs(1), timeout: secs(3) });
        (fixture, call)
    };
    let (fixture, call) = polling();
    let (report, sent) = send(
        fixture,
        call,
        Frame::default(),
        vec![vc_testkit::status(503), vc_testkit::status(202), vc_testkit::status(200)],
    )
    .await;
    assert_eq!((report.outcome.failure(), sent.len(), report.exchanges.len()), (None, 3, 1));
    let (fixture, call) = polling();
    let (report, sent) = send(fixture, call, Frame::default(), vec![vc_testkit::status(503)]).await;
    let failure = report.outcome.failure().cloned().unwrap_or_else(|| unreachable!("never 200"));
    assert_eq!((failure.code, sent.len()), (Some(Code::V5104.to_string()), 4));
    assert!(
        failure.message.starts_with("poll timeout 3s: `poll.until` did not hold: expect.status"),
        "{}",
        failure.message
    );
    let statuses: Vec<u16> = report.exchanges.iter().map(|exchange| exchange.response.status.as_u16()).collect();
    assert_eq!(statuses, [503], "a poll that gives up keeps what the server last answered");
}

#[tokio::test(start_paused = true)]
async fn the_request_timeout_is_the_action_s_else_the_api_s_else_the_config_default() {
    for (action, api, config, waited) in
        [(Some(3), Some(1), Some(2), 3), (None, Some(1), Some(2), 1), (None, None, Some(2), 2)]
    {
        let mut fixture = Fixture::new();
        let call = fixture.call("/slow");
        let secs = |secs: Option<u64>| secs.map(|secs| vc_model::Duration::new(StdDuration::from_secs(secs)));
        (fixture.api_mut(call).timeout, fixture.program.config.defaults.timeout) = (secs(api), secs(config));
        fixture.action_mut(call).timeout = secs(action);
        let (server, _) = Server::new();
        let executors = ActionExecutors::standard(PipelineParts::new(server, HostLimits::spawn(8)));
        let cx = fixture.cx(executors);
        let start = Instant::now();
        let request =
            ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
        let report = cx.executors.execute(request).await;
        assert_eq!((code(&report), start.elapsed()), (Some(Code::V5104.to_string()), StdDuration::from_secs(waited)));
    }
}

#[tokio::test]
async fn its_debug_names_the_matchers_and_the_protocol_runtimes() {
    let transport = Arc::new(FakeTransport::scripted(Vec::new()));
    let executor = crate::CallExecutor::new(PipelineParts::new(transport, HostLimits::spawn(8)));
    let shown = format!("{executor:?}");
    assert!(shown.starts_with("CallExecutor { matchers: "), "{shown}");
    assert!(
        shown.contains(
            "runtimes: ProtocolRuntimes { runtimes: [HttpRuntime, GraphqlRuntime, SseRuntime, WebsocketRuntime, GrpcRuntime, JsonrpcRuntime, PluginRuntime], formats: "
        ),
        "{shown}"
    );
}
