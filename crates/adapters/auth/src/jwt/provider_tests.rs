use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::hmac;
use serde_json::{Value, json};
use vc_interfaces::{AuthError, AuthProvider, Clock, Credentials};
use vc_model::Date;
use vc_testkit::{ScriptedRandom, auth_provider_suite};

use super::JwtAuth;
use crate::jwt::jti;
use crate::jwt::vectors::{case, verifies};
use crate::testing::request;

const NOW: u64 = 1_800_000_000;
const SECRET: &str = "a-shared-secret-of-thirty-two-b!";

/// A clock stopped at `NOW` seconds.
struct Stopped;

impl Clock for Stopped {
    fn today(&self) -> Date {
        Date::parse("2027-01-15").unwrap()
    }

    fn now_ms(&self) -> u64 {
        NOW * 1000 + 999
    }
}

fn jwt() -> JwtAuth {
    JwtAuth::new(Arc::new(Stopped), Arc::new(ScriptedRandom::new([7, 9])))
}

fn hs256(extra: &Value) -> Value {
    let mut settings = json!({"alg": "HS256", "key": SECRET, "claims": {"sub": "svc-user", "aud": "api"}});
    settings.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
    settings
}

async fn minted(settings: &Value) -> Result<Credentials, AuthError> {
    jwt().credentials(&request("jwt", settings)).await
}

/// The header's one value, and the token after `prefix`.
fn token(credentials: &Credentials, prefix: &str) -> String {
    let [(name, value)] = credentials.headers.as_slice() else { panic!("one header: {credentials:?}") };
    assert_eq!(name, "authorization");
    value.expose().strip_prefix(prefix).unwrap().to_owned()
}

fn segment(token: &str, at: usize) -> Value {
    let part = token.split('.').nth(at).unwrap();
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap()
}

fn signature(token: &str) -> (&str, Vec<u8>) {
    let (input, signature) = token.rsplit_once('.').unwrap();
    (input, URL_SAFE_NO_PAD.decode(signature).unwrap())
}

#[tokio::test]
async fn passes_the_auth_provider_suite() {
    auth_provider_suite(&jwt(), &request("jwt", &hs256(&json!({}))), &request("jwt", &json!({"key": SECRET}))).await;
}

#[tokio::test]
async fn an_hs256_token_is_sent_as_a_bearer_header_and_signed_with_the_secret() {
    let credentials = minted(&hs256(&json!({}))).await.unwrap();
    let token = token(&credentials, "Bearer ");
    assert_eq!(segment(&token, 0), json!({"typ": "JWT", "alg": "HS256"}));
    let (input, signature) = signature(&token);
    let key = hmac::Key::new(hmac::HMAC_SHA256, SECRET.as_bytes());
    assert!(hmac::verify(&key, input.as_bytes(), &signature).is_ok());
}

#[tokio::test]
async fn the_claims_are_stamped_from_the_clock_and_the_random_source() {
    let credentials = minted(&hs256(&json!({}))).await.unwrap();
    let claims = segment(&token(&credentials, "Bearer "), 1);
    let stamped = json!({"sub": "svc-user", "aud": "api", "iat": NOW, "exp": NOW + 300, "jti": jti(7, 9)});
    assert_eq!(claims, stamped);
    assert_eq!(credentials.expires_in, Some(Duration::from_secs(300)));
}

#[tokio::test]
async fn expires_in_sets_the_lifetime_of_the_token_and_the_credentials() {
    let credentials = minted(&hs256(&json!({"expiresIn": 60}))).await.unwrap();
    assert_eq!(segment(&token(&credentials, "Bearer "), 1)["exp"], json!(NOW + 60));
    assert_eq!(credentials.expires_in, Some(Duration::from_secs(60)));
}

#[tokio::test]
async fn a_written_exp_or_iat_is_kept_and_the_token_is_never_minted_again() {
    for written in [json!({"exp": 4_000_000_000_u64}), json!({"iat": 1})] {
        let settings = hs256(&json!({"claims": written}));
        let credentials = minted(&settings).await.unwrap();
        let claims = segment(&token(&credentials, "Bearer "), 1);
        let (name, value) = written.as_object().unwrap().iter().next().unwrap();
        assert_eq!(&claims[name], value);
        assert_eq!(credentials.expires_in, None, "{written}");
    }
}

#[tokio::test]
async fn an_iat_that_is_not_a_whole_number_is_v5114_unless_exp_is_written_too() {
    for iat in [json!(1.5), json!(-1), json!("soon")] {
        let error = minted(&hs256(&json!({"claims": {"iat": iat}}))).await.unwrap_err();
        let key = "claims.iat: a whole number of seconds";
        assert_eq!(error, AuthError::Missing { auth: "api".into(), key: key.into() }, "{iat}");
        assert_eq!(error.code().to_string(), "V5114");
    }
    let credentials = minted(&hs256(&json!({"claims": {"iat": "soon", "exp": 5}}))).await.unwrap();
    let claims = segment(&token(&credentials, "Bearer "), 1);
    assert_eq!((&claims["iat"], &claims["exp"]), (&json!("soon"), &json!(5)));
}

#[tokio::test]
async fn an_rs256_token_names_its_key_id_and_headers_and_verifies_with_the_public_key() {
    let rsa = case("rfc7515-a2-rs256.json").jwk;
    let settings = json!({"alg": "RS256", "key": rsa, "keyId": "k-2027", "headers": {"cty": "app"}});
    let credentials = minted(&settings).await.unwrap();
    let token = token(&credentials, "Bearer ");
    assert_eq!(segment(&token, 0), json!({"typ": "JWT", "kid": "k-2027", "cty": "app", "alg": "RS256"}));
    let (input, signature) = signature(&token);
    assert!(verifies("RS256", &rsa, input.as_bytes(), &signature));
}

#[tokio::test]
async fn prefix_and_name_place_the_token_in_another_header_or_bare() {
    let credentials = minted(&hs256(&json!({"name": "X-Api-Token", "prefix": "none"}))).await.unwrap();
    let [(name, value)] = credentials.headers.as_slice() else { panic!("one header") };
    assert_eq!(name, "x-api-token");
    assert_eq!(value.expose().matches('.').count(), 2, "the bare token");
    let custom = minted(&hs256(&json!({"prefix": "JWT"}))).await.unwrap();
    assert!(token(&custom, "JWT ").starts_with("ey"));
}

#[tokio::test]
async fn in_query_sends_the_token_as_access_token_unless_named() {
    for (extra, param) in [(json!({"in": "query"}), "access_token"), (json!({"in": "query", "name": "jwt"}), "jwt")] {
        let credentials = minted(&hs256(&extra)).await.unwrap();
        assert_eq!(credentials.headers, []);
        let [(name, value)] = credentials.query.as_slice() else { panic!("one query parameter") };
        assert_eq!((name.as_str(), value.expose().matches('.').count()), (param, 2));
    }
}

#[tokio::test]
async fn settings_of_the_wrong_shape_are_v5114_naming_the_key() {
    let cases = [
        (json!({"key": SECRET}), "alg"),
        (json!({"alg": "HS256"}), "key"),
        (hs256(&json!({"claims": "sub=svc"})), "claims: a map"),
        (hs256(&json!({"headers": ["kid"]})), "headers: a map"),
        (hs256(&json!({"expiresIn": "5m"})), "expiresIn: a duration"),
        (hs256(&json!({"in": "cookie"})), "in: header or query"),
    ];
    for (settings, key) in cases {
        let error = minted(&settings).await.unwrap_err();
        assert_eq!(error, AuthError::Missing { auth: "api".into(), key: key.into() }, "{settings}");
    }
}

#[tokio::test]
async fn a_key_that_cannot_sign_is_v5133_and_never_shows_the_key() {
    let ec = case("rfc7515-a3-es256.json").jwk;
    let cases = [
        (json!({"alg": "none", "key": SECRET}), "`alg: none` is not supported"),
        (json!({"alg": "RS256", "key": SECRET}), "the key text was not read"),
        (json!({"alg": "RS256", "key": ec}), "an EC JWK cannot sign RS256"),
    ];
    for (settings, reason) in cases {
        let error = minted(&settings).await.unwrap_err();
        assert_eq!(error.code().to_string(), "V5133");
        let message = error.to_string();
        assert!(message.starts_with("the `api` signing key cannot sign: "), "{message}");
        assert!(message.contains(reason), "{message}");
        assert!(!message.contains(SECRET) && !message.contains("\"d\""), "{message}");
    }
}

#[test]
fn debug_shows_neither_the_clock_nor_the_random_source() {
    assert_eq!(format!("{:?}", jwt()), "JwtAuth { .. }");
}
