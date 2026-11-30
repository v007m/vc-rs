//! `/jwt/verify`: an HS256 JWT signed with the published secret, naming the mock's audience and
//! not yet expired, is accepted from a bearer header or `access_token`; any other is 401.

mod support;

use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use reqwest::StatusCode;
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
