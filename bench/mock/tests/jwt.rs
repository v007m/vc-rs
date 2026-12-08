//! `/jwt/verify`: an HS256 JWT signed with the published secret, naming the mock's audience and
//! not yet expired, is accepted from a bearer header or `access_token`; any other is 401.
//! `/jwt/token`: such a JWT, posted as an RFC 7523 grant or client assertion, earns a token
//! `/jwt/verify` accepts.

mod support;

use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use sha2::Sha256;
use support::{Mock, TestResult};
use vc_mock_server::{JWT_AUDIENCE, JWT_SECRET};

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn encoded(value: &Value) -> String {
    URL_SAFE_NO_PAD.encode(value.to_string())
}

fn signed(header: &Value, claims: &Value, secret: &str) -> Result<String, Box<dyn std::error::Error>> {
    let input = format!("{}.{}", encoded(header), encoded(claims));
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())?;
    mac.update(input.as_bytes());
    Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())))
}

fn token(claims: &Value) -> Result<String, Box<dyn std::error::Error>> {
    signed(&json!({"typ": "JWT", "alg": "HS256"}), claims, JWT_SECRET)
}

#[tokio::test]
async fn a_valid_token_is_accepted_from_a_header_or_the_query_and_its_claims_returned() -> TestResult {
    let mock = Mock::start().await?;
    let claims = json!({"sub": "svc", "aud": JWT_AUDIENCE, "exp": now() + 60});
    let token = token(&claims)?;
    let header = mock.get("/jwt/verify").bearer_auth(&token).send().await?;
    assert_eq!(header.status(), StatusCode::OK);
    let checked: Value = header.json().await?;
    assert_eq!(checked["claims"], claims);
    assert_eq!(checked["header"]["alg"], "HS256");
    let query = mock.get(&format!("/jwt/verify?access_token={token}")).send().await?;
    assert_eq!(query.status(), StatusCode::OK);
    let listed = self::token(&json!({"aud": ["other", JWT_AUDIENCE], "exp": now() + 60}))?;
    assert_eq!(mock.get("/jwt/verify").bearer_auth(listed).send().await?.status(), StatusCode::OK);
    Ok(())
}

#[tokio::test]
async fn a_token_that_fails_any_check_is_401_with_why() -> TestResult {
    let mock = Mock::start().await?;
    let good = json!({"aud": JWT_AUDIENCE, "exp": now() + 60});
    let cases = [
        (token(&json!({"aud": JWT_AUDIENCE, "exp": now() - 1}))?, "expired"),
        (token(&json!({"aud": JWT_AUDIENCE}))?, "no `exp`"),
        (token(&json!({"aud": "other", "exp": now() + 60}))?, "`aud`"),
        (signed(&json!({"alg": "HS256"}), &good, "Ma9Pv2Wk7Ct4Rx8Ln3Qz6Hd1Bj5Fs0Ye")?, "does not verify"),
        (signed(&json!({"alg": "HS384"}), &good, JWT_SECRET)?, "not HS256"),
        (signed(&json!({"alg": "none"}), &good, JWT_SECRET)?, "not HS256"),
        ("not-a-jwt".to_owned(), "compact JWS"),
    ];
    for (token, why) in cases {
        let answer = mock.get("/jwt/verify").bearer_auth(&token).send().await?;
        assert_eq!(answer.status(), StatusCode::UNAUTHORIZED, "{why}");
        let body: Value = answer.json().await?;
        assert!(body["message"].as_str().is_some_and(|message| message.contains(why)), "{why}: {body}");
    }
    let bare = mock.get("/jwt/verify").send().await?;
    assert_eq!(bare.status(), StatusCode::UNAUTHORIZED);
    Ok(())
}

const BEARER_GRANT: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";
const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";

/// `POST /jwt/token` with `fields`; the answer's status and body.
async fn posted(mock: &Mock, fields: &[(&str, &str)]) -> Result<(StatusCode, Value), Box<dyn std::error::Error>> {
    let body = fields.iter().map(|(key, value)| format!("{key}={value}")).collect::<Vec<_>>().join("&");
    let request = mock.request(Method::POST, "/jwt/token").header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    let answer = request.body(body).send().await?;
    Ok((answer.status(), answer.json().await?))
}

/// The claims `/jwt/verify` reads from the access token in `answer`.
async fn verified(mock: &Mock, answer: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let access = answer["access_token"].as_str().ok_or("no access_token")?;
    let checked: Value = mock.get("/jwt/verify").bearer_auth(access).send().await?.json().await?;
    Ok(checked["claims"].clone())
}

#[tokio::test]
async fn a_bearer_assertion_earns_a_token_for_its_subject() -> TestResult {
    let mock = Mock::start().await?;
    let endpoint = format!("{}/jwt/token", mock.handle.base_url());
    for (claims, subject) in [
        (json!({"iss": "svc", "sub": "ada", "aud": JWT_AUDIENCE, "exp": now() + 60}), "ada"),
        (json!({"iss": "svc", "aud": endpoint, "exp": now() + 60}), "svc"),
    ] {
        let (status, answer) = posted(&mock, &[("grant_type", BEARER_GRANT), ("assertion", &token(&claims)?)]).await?;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!((answer["token_type"].as_str(), answer["expires_in"].as_u64()), (Some("Bearer"), Some(300)));
        let granted = verified(&mock, &answer).await?;
        assert_eq!((&granted["sub"], &granted["grant"]), (&json!(subject), &json!("jwt-bearer")));
    }
    Ok(())
}

#[tokio::test]
async fn a_client_assertion_authenticates_its_client() -> TestResult {
    let mock = Mock::start().await?;
    let claims = json!({"iss": "cli", "sub": "cli", "aud": JWT_AUDIENCE, "exp": now() + 60});
    let assertion = token(&claims)?;
    let form = [
        ("grant_type", "client_credentials"),
        ("client_id", "cli"),
        ("client_assertion_type", ASSERTION_TYPE),
        ("client_assertion", assertion.as_str()),
    ];
    let (status, answer) = posted(&mock, &form).await?;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let granted = verified(&mock, &answer).await?;
    assert_eq!((&granted["sub"], &granted["grant"]), (&json!("cli"), &json!("client-assertion")));
    let (status, answer) = posted(
        &mock,
        &[
            ("grant_type", BEARER_GRANT),
            ("assertion", &assertion),
            ("client_id", "cli"),
            ("client_assertion_type", ASSERTION_TYPE),
            ("client_assertion", &assertion),
        ],
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "both at once: {answer}");
    Ok(())
}

/// A form the token endpoint refuses: what it posts, then the status, the `error` and a phrase
/// of the `error_description` it answers with.
type Refusal = (Vec<(&'static str, String)>, (StatusCode, &'static str, &'static str));

/// A client credentials form that authenticates with `assertion`.
fn client_form(assertion: &str) -> Vec<(&'static str, String)> {
    let form = [("grant_type", "client_credentials"), ("client_id", "cli"), ("client_assertion_type", ASSERTION_TYPE)];
    let mut form: Vec<(&str, String)> = form.iter().map(|(key, value)| (*key, (*value).to_owned())).collect();
    form.push(("client_assertion", assertion.to_owned()));
    form
}

/// Posts each refused form and checks the endpoint says why.
async fn assert_refused(mock: &Mock, refusals: Vec<Refusal>) -> TestResult {
    for (form, (status, error, why)) in refusals {
        let form: Vec<(&str, &str)> = form.iter().map(|(key, value)| (*key, value.as_str())).collect();
        let (got, answer) = posted(mock, &form).await?;
        assert_eq!((got, answer["error"].as_str()), (status, Some(error)), "{why}: {answer}");
        assert!(answer["error_description"].as_str().is_some_and(|text| text.contains(why)), "{why}: {answer}");
    }
    Ok(())
}

fn wrong_key(claims: &Value) -> Result<String, Box<dyn std::error::Error>> {
    signed(&json!({"alg": "HS256"}), claims, "Ma9Pv2Wk7Ct4Rx8Ln3Qz6Hd1Bj5Fs0Ye")
}

#[tokio::test]
async fn a_bearer_grant_the_endpoint_cannot_trust_is_refused_with_why() -> TestResult {
    let mock = Mock::start().await?;
    let good = json!({"iss": "cli", "sub": "cli", "aud": JWT_AUDIENCE, "exp": now() + 60});
    let other_aud = token(&json!({"iss": "cli", "aud": "https://elsewhere/token", "exp": now() + 60}))?;
    let grant = |assertion: String| vec![("grant_type", BEARER_GRANT.to_owned()), ("assertion", assertion)];
    let invalid = (StatusCode::BAD_REQUEST, "invalid_grant");
    let refusals = vec![
        (grant(wrong_key(&good)?), (invalid.0, invalid.1, "does not verify")),
        (grant(other_aud), (invalid.0, invalid.1, "`aud`")),
        (vec![("grant_type", BEARER_GRANT.into())], (StatusCode::BAD_REQUEST, "invalid_request", "`assertion`")),
        (vec![("grant_type", "password".into())], (StatusCode::BAD_REQUEST, "unsupported_grant_type", "not one")),
    ];
    assert_refused(&mock, refusals).await
}

#[tokio::test]
async fn a_client_assertion_the_endpoint_cannot_trust_is_refused_with_why() -> TestResult {
    let mock = Mock::start().await?;
    let good = json!({"iss": "cli", "sub": "cli", "aud": JWT_AUDIENCE, "exp": now() + 60});
    let other_client = token(&json!({"iss": "cli", "sub": "eve", "aud": JWT_AUDIENCE, "exp": now() + 60}))?;
    let unauthorized = (StatusCode::UNAUTHORIZED, "invalid_client");
    let bare = vec![("grant_type", "client_credentials".into()), ("client_id", "cli".into())];
    let mut typed = client_form(&token(&good)?);
    typed[2].1 = "urn:other".into();
    let refusals = vec![
        (client_form(&wrong_key(&good)?), (unauthorized.0, unauthorized.1, "does not verify")),
        (client_form(&other_client), (unauthorized.0, unauthorized.1, "`client_id`")),
        (bare, (unauthorized.0, unauthorized.1, "no `client_assertion`")),
    ];
    assert_refused(&mock, refusals).await?;
    let typed: Vec<(&str, &str)> = typed.iter().map(|(key, value)| (*key, value.as_str())).collect();
    assert_eq!(posted(&mock, &typed).await?.0, StatusCode::UNAUTHORIZED, "a wrong assertion type");
    Ok(())
}
