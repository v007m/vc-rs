use serde_json::{Value, json};
use vc_diagnostics::Code;

use super::{response, sent};
use crate::Redactor;

const SECRET: &str = "sk-live-5ecret";

/// The run's redactor: `x-trace` is a `redact.headers` header and the secret a secret value.
fn redactor() -> Redactor {
    let redactor = Redactor::new(&["x-trace".to_owned()]);
    redactor.hide_values([SECRET]);
    redactor
}

fn root(headers: &Value, body: &Value) -> Value {
    json!({"status": 200, "headers": headers, "body": body, "timing": {"total": 5.0}, "ai": null, "rate": {}})
}

fn code(failure: &vc_model::Failure) -> Option<&str> {
    failure.code.as_deref()
}

#[test]
fn a_plugin_is_sent_the_status_headers_and_body_with_the_hidden_headers_masked() {
    let headers =
        json!({"content-type": "application/json", "set-cookie": "s=1", "authorization": "Bearer t", "x-trace": "abc"});
    let sent_response = response(&root(&headers, &json!([{"text": "hi"}])), ("geminiArray", &redactor())).unwrap();
    assert_eq!(
        sent_response,
        json!({
            "status": 200,
            "headers": {"content-type": "application/json", "set-cookie": "••••", "authorization": "••••", "x-trace": "••••"},
            "body": [{"text": "hi"}],
        }),
        "no timing, request, vars or api: only what a reader needs"
    );
    let text = response(&root(&json!({}), &json!("data: not json")), ("geminiArray", &redactor())).unwrap();
    assert_eq!(text["body"], json!("data: not json"), "a body that is not JSON is sent as its text");
}

#[test]
fn a_response_holding_a_value_the_run_hides_anywhere_is_v5142_and_names_no_value() {
    let redactor = redactor();
    let credential = "tok-runtime-credential";
    redactor.hide_values([credential, "424242"]);
    let cases = [
        root(&json!({}), &json!({"text": format!("the key is {SECRET}")})),
        root(&json!({"x-echo": credential}), &json!({})),
        root(&json!({}), &json!({SECRET: 1})),
        root(&json!({}), &json!({"pin": 424_242})),
    ];
    for root in cases {
        let refused = response(&root, ("geminiArray", &redactor)).unwrap_err();
        assert_eq!(code(&refused), Some(Code::V5142.to_string().as_str()), "{root}");
        assert_eq!(
            refused.message,
            "the response holds a value the run masks (a secret, credential or hidden value); format plugin \
             `geminiArray` is never sent one"
        );
    }
    let masked_header = root(&json!({"authorization": format!("Bearer {SECRET}")}), &json!({}));
    assert!(response(&masked_header, ("geminiArray", &redactor)).is_ok(), "a hidden header is masked first");
}

#[test]
fn the_params_name_the_format_and_the_deadline_and_are_capped() {
    let params = sent("gemini-array", &json!({"status": 200})).unwrap();
    assert_eq!(params, json!({"format": "gemini-array", "response": {"status": 200}, "timeoutMs": 30_000}));
    let big = json!({"body": "a".repeat(vc_interfaces::PLUGIN_PARAMS_CAP)});
    let over = sent("gemini-array", &big).unwrap_err();
    assert_eq!(code(&over), Some("V5143"));
    assert!(over.message.ends_with("a format plugin is sent at most 16 MiB less 64 KiB"), "{}", over.message);
}
