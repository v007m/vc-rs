//! The `digest` provider and its signer: settings, the answer it writes, the challenges it
//! reads and what it hides.

use std::sync::Arc;

use http::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use http::{HeaderMap, HeaderValue, Method};
use serde_json::json;
use vc_interfaces::{AuthError, AuthProvider, Challenge, NonceUse, Signing};
use vc_model::RenderedRequest;
use vc_testkit::ScriptedRandom;

use super::DigestAuth;
use crate::testing::request;

fn provider() -> DigestAuth {
    DigestAuth::new(Arc::new(ScriptedRandom::new([0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210])))
}

fn challenge(qop: Option<&str>) -> Arc<Challenge> {
    let mut challenge = Challenge::new("vc-mock", "n0nce", "MD5");
    challenge.qop = qop.map(str::to_owned);
    Arc::new(challenge)
}

async fn signer(settings: serde_json::Value) -> Result<vc_interfaces::Signer, AuthError> {
    let credentials = provider().credentials(&request("digest", &settings)).await?;
    Ok(credentials.signer.unwrap())
}

fn get(url: &str) -> RenderedRequest {
    RenderedRequest::new(Method::GET, url.parse().unwrap())
}

#[tokio::test]
async fn with_no_challenge_held_the_request_goes_unsigned() {
    let signer = signer(json!({"username": "ada", "password": "lovelace"})).await.unwrap();
    let sent = signer.sign(get("http://api.test/x"), &Signing::at(1)).unwrap();
    assert!(sent.headers.get(AUTHORIZATION).is_none());
}

#[tokio::test]
async fn a_held_challenge_is_answered_with_the_request_target_and_a_fresh_cnonce() {
    let signer = signer(json!({"username": "ada", "password": "lovelace"})).await.unwrap();
    let at = Signing::at(1).answering(NonceUse::new(challenge(Some("auth")), 7));
    let sent = signer.sign(get("http://api.test/digest/MD5/auth?x=1"), &at).unwrap();
    let value = sent.headers.get(AUTHORIZATION).unwrap();
    assert!(value.is_sensitive());
    let value = value.to_str().unwrap();
    assert!(value.contains("uri=\"/digest/MD5/auth?x=1\"") && value.contains("nc=00000007"), "{value}");
    assert!(value.contains("cnonce=\"efcdab89674523011032547698badcfe\""), "16 bytes from the random source: {value}");
    assert!(!value.contains("lovelace"), "{value}");
    let root = signer.sign(get("http://api.test"), &at).unwrap();
    assert!(root.headers.get(AUTHORIZATION).unwrap().to_str().unwrap().contains("uri=\"/\""));
}

#[tokio::test]
async fn it_reads_challenges_with_its_pins_and_says_what_is_offered_when_none_fits() {
    let pinned = signer(json!({"username": "a", "password": "p", "algorithm": "SHA-256"})).await.unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(WWW_AUTHENTICATE, HeaderValue::from_static("Digest realm=\"r\", nonce=\"n\", qop=auth"));
    let refused = pinned.challenge(&headers).unwrap().unwrap_err();
    assert!(matches!(&refused, AuthError::Challenge { auth, .. } if auth == "api"), "{refused:?}");
    assert_eq!(refused.code().to_string(), "V5114");
    let plain = signer(json!({"username": "a", "password": "p"})).await.unwrap();
    assert_eq!(plain.challenge(&headers).unwrap().unwrap().algorithm, "MD5");
    assert!(plain.challenge(&HeaderMap::new()).is_none(), "no Digest challenge leaves the 401 alone");
}

#[tokio::test]
async fn a_next_nonce_renews_the_held_challenge() {
    let signer = signer(json!({"username": "a", "password": "p"})).await.unwrap();
    let mut headers = HeaderMap::new();
    headers.insert("authentication-info", HeaderValue::from_static("qop=auth, nextnonce=\"n2\""));
    let held = challenge(Some("auth"));
    let renewed = signer.renewed(&headers, &held).unwrap();
    assert_eq!((renewed.nonce.as_str(), renewed.qop.as_deref()), ("n2", Some("auth")));
    assert!(signer.renewed(&HeaderMap::new(), &held).is_none());
}

#[tokio::test]
async fn it_needs_a_username_and_password_checks_its_pins_and_hides_the_password() {
    for (settings, key) in [
        (json!({"password": "p"}), "username"),
        (json!({"username": "u"}), "password"),
        (json!({"username": "u", "password": "p", "algorithm": "SHA-1"}), "algorithm: MD5"),
        (json!({"username": "u", "password": "p", "qop": "auth-conf"}), "qop: auth or auth-int"),
    ] {
        let found = signer(settings).await.err();
        assert!(
            matches!(&found, Some(AuthError::Missing { key: missing, .. }) if missing.starts_with(key)),
            "{found:?}"
        );
    }
    let credentials = provider().credentials(&request("digest", &json!({"username": "u", "password": "s3cret"}))).await;
    let credentials = credentials.unwrap();
    assert_eq!(credentials.values().collect::<Vec<_>>(), ["s3cret"]);
    assert!(!format!("{credentials:?}").contains("s3cret"));
    assert!(provider().signs(&request("digest", &json!({}))));
}
