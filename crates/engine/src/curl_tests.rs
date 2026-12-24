use http::{HeaderValue, Method, Uri};

use super::curl_of;
use vc_model::RenderedRequest;

fn request(body: &[u8]) -> RenderedRequest {
    let mut request = RenderedRequest::new(Method::POST, Uri::from_static("https://api.test/users?team=a"));
    request.headers.insert("content-type", HeaderValue::from_static("application/json"));
    request.headers.insert("x-note", HeaderValue::from_static("it's"));
    request.body = body.to_vec().into();
    request
}

#[test]
fn a_request_is_its_method_url_headers_and_body_quoted_for_a_shell() {
    assert_eq!(
        curl_of(&request(br#"{"name":"Ada"}"#)),
        "curl -X POST 'https://api.test/users?team=a' \\\n  -H 'content-type: application/json' \\\n  -H 'x-note: it'\\''s' \\\n  --data-raw '{\"name\":\"Ada\"}'"
    );
}

#[test]
fn the_auth_header_is_left_out_and_a_comment_says_so() {
    let mut sent = request(b"");
    sent.headers.insert("authorization", HeaderValue::from_static("Bearer t0ken"));
    let curl = curl_of(&sent);
    assert!(curl.starts_with("# the authorization header is left out: vc applies the auth\ncurl -X POST"), "{curl}");
    assert!(!curl.contains("t0ken") && !curl.contains("--data-raw"), "{curl}");
}

#[test]
fn a_body_past_64_kib_is_cut_and_a_comment_says_so() {
    let curl = curl_of(&request(&vec![b'a'; 64 * 1024 + 1]));
    assert!(curl.starts_with("# the body is cut at 64 KiB\ncurl"), "{}", &curl[..60]);
    assert!(curl.ends_with(&format!("{}'", "a".repeat(10))));
}
