//! What a format plugin is sent (D1434, Sarath's Q1 = C): the raw 2xx response with the hidden
//! headers `••••`, masked by `redact.rules` unless the plugin is granted `redacted: false`; a
//! response holding a secret, credential or hidden value is never sent (V5142), under both; and
//! a secret in the plugin's answer is masked wherever the call shows it.

use http::{HeaderName, HeaderValue};
use serde_json::{Value, json};
use vc_interfaces::{Secret, Secrets};
use vc_model::{Check, CheckKind, Matcher, Origin, Path, RedactRule, Segment, TemplateValue};
use vc_testkit::FakePlugin;

use super::{ActionExecutors, ActionReport, chunks, code, execute, formats, gemini, manifest, parts, plugin, read};
use crate::fixture::{self, json_response};

const SECRET: &str = "sk-live-5ecret";
const CREDENTIAL: &str = "tok-run-credential";
const EMAIL: &str = "grace@example.com";

/// A 200 with `body` and headers a run hides (`authorization`, `set-cookie`, `x-trace`, its
/// `redact.headers` one) beside `x-echo: echo`.
fn answered(body: &Value, echo: &str) -> vc_model::HttpResponse {
    let mut response = json_response(200, body);
    let headers = [("authorization", "Bearer abc"), ("set-cookie", "s=1"), ("x-trace", "t-1"), ("x-echo", echo)];
    for (name, value) in headers {
        drop(response.headers.insert(HeaderName::from_static(name), HeaderValue::from_str(value).unwrap()));
    }
    response
}

/// What `plugin` is sent (`None` when nothing is) for `response`, granted `redacted: false`
/// when not `redacted`, in a run where a rule masks emails, `x-trace` is a hidden header, and
/// the secret and a run-time credential are values the run hides; with the call's report.
async fn sent(
    (fake, heard): (FakePlugin, std::sync::mpsc::Receiver<Value>),
    redacted: bool,
    response: vc_model::HttpResponse,
) -> (Option<Value>, ActionReport) {
    let (mut fixture, call) = gemini();
    fixture.program.config.redact_rules = vec![RedactRule::Regex(r"[a-z]+@example\.com".to_owned())];
    fixture.program.config.redact_headers = vec!["x-trace".to_owned()];
    let (parts, _) = parts(vec![response], formats(fake, redacted));
    let cx = fixture.cx(ActionExecutors::standard(parts));
    cx.redactor.hide_values([SECRET, CREDENTIAL]);
    let report = execute(&cx, call).await;
    (heard.try_recv().ok(), report)
}

#[tokio::test]
async fn by_default_a_rule_match_arrives_masked_and_the_hidden_headers_read_masked() {
    let body = json!([{"text": format!("mail {EMAIL}")}]);
    let (params, report) = sent(plugin(|_| Ok(read())), true, answered(&body, "plain")).await;
    assert_eq!(report.outcome.failure(), None, "{:?}", report.outcome);
    let response = &params.expect("the plugin was asked")["response"];
    assert_eq!(response["body"], json!([{"text": "mail ••••"}]), "the rules apply by default");
    let headers = &response["headers"];
    assert_eq!(
        (&headers["authorization"], &headers["set-cookie"], &headers["x-trace"], &headers["x-echo"]),
        (&json!("••••"), &json!("••••"), &json!("••••"), &json!("plain"))
    );
    let keys: Vec<&String> = response.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["body", "headers", "status"], "nothing else is sent");
}

#[tokio::test]
async fn redacted_false_sends_a_rule_match_raw_and_still_masks_the_hidden_headers() {
    let body = json!([{"text": format!("mail {EMAIL}")}]);
    let (params, _) = sent(plugin(|_| Ok(read())), false, answered(&body, "plain")).await;
    let response = &params.expect("the plugin was asked")["response"];
    assert_eq!(response["body"], json!([{"text": format!("mail {EMAIL}")}]));
    assert_eq!(
        (&response["headers"]["authorization"], &response["headers"]["x-trace"]),
        (&json!("••••"), &json!("••••"))
    );
}

#[tokio::test]
async fn a_secret_credential_or_hidden_value_in_the_response_is_v5142_under_both_settings() {
    let cases = [
        (answered(&json!([{"text": format!("the key is {SECRET}")}]), "plain"), "a secret in the body"),
        (answered(&chunks(), CREDENTIAL), "a credential in a header no rule hides"),
        (answered(&json!([{SECRET: 1}]), "plain"), "a secret as a key"),
    ];
    for redacted in [true, false] {
        for (response, why) in cases.clone() {
            let (params, report) = sent(plugin(|_| Ok(read())), redacted, response).await;
            assert_eq!(params, None, "{why}, redacted {redacted}: nothing is sent");
            assert_eq!(code(&report), Some("V5142"), "{why}, redacted {redacted}");
            assert_eq!(report.response.as_ref().unwrap()["ai"], Value::Null);
            assert!(report.saved.is_empty());
        }
    }
    let mut granted = Secrets::new();
    granted.insert("API_KEY", Secret::new(SECRET));
    let (seen, heard) = std::sync::mpsc::channel();
    let holder = FakePlugin::new(manifest(&["API_KEY"]), &granted).on("format/read", move |params, _| {
        drop(seen.send(params.clone()));
        Ok(read())
    });
    let leaked = answered(&json!([{"text": format!("the key is {SECRET}")}]), "plain");
    let (params, report) = sent((holder, heard), false, leaked).await;
    assert_eq!((params, code(&report)), (None, Some("V5142")), "a granted secret is refused too");
}

#[tokio::test]
async fn a_secret_in_the_plugins_answer_is_masked_where_the_call_shows_it() {
    let leaking = plugin(|_| Ok(json!({"text": format!("leaked {SECRET}")})));
    let (mut fixture, call) = gemini();
    let target = Some(Path { segments: vec![Segment::Key("text".to_owned())] });
    let matcher = Matcher::Equals(TemplateValue::String(fixture::literal("fine")));
    let check = Check { kind: CheckKind::Ai, target, matcher, origin: Origin::Action(call), span: fixture::span() };
    fixture.action_mut(call).expect.checks.push(check);
    let (parts, _) = parts(vec![answered(&chunks(), "plain")], formats(leaking.0, true));
    let cx = fixture.cx(ActionExecutors::standard(parts));
    cx.redactor.hide_values([SECRET]);
    let report = execute(&cx, call).await;
    let failed = report.checks.iter().find(|check| !check.passed).expect("the expect.ai check fails");
    assert_eq!(failed.actual, Some(json!("leaked ••••")));
    let shown = cx.redactor.masked(Value::clone(report.response.as_ref().unwrap())).await;
    assert_eq!(shown["ai"]["text"], json!("leaked ••••"));
    assert!(!format!("{:?}", report.checks).contains(SECRET));
}
