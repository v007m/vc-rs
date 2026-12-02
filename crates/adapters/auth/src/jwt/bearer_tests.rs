use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::hmac;
use serde_json::{Value, json};
use vc_interfaces::{AuthError, AuthProvider, Transport};
use vc_model::Date;
use vc_testkit::{FixedClock, RecordingBrowser, Recordings, ScriptedRandom, auth_provider_suite};

use crate::testing::{TOKEN, field, form, request, token_server};
use crate::{AuthPorts, AuthTypes};

const SECRET: &str = "a-shared-secret-of-thirty-two-b!";
const URL: &str = "https://id.test/token";
const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";

fn standard(transport: Arc<dyn Transport>) -> AuthTypes {
    let (browser, _) = RecordingBrowser::new();
    let clock = Arc::new(FixedClock(Date::parse("2027-01-15").unwrap()));
    let random = Arc::new(ScriptedRandom::new([3, 5]));
    AuthTypes::standard(AuthPorts { transport, browser: Arc::new(browser), keychain: None, clock, random })
}

/// A token request's form fields and its `authorization` header.
type Posted = (Vec<(String, String)>, Option<String>);

/// The form of each token request `kind` makes with `settings`, and its `authorization` header.
async fn sent(kind: &str, settings: &Value) -> (Result<(), AuthError>, Vec<Posted>) {
    let (transport, recordings) = token_server(TOKEN);
    let answer = standard(transport).credentials(&request(kind, settings)).await.map(|_| ());
    (answer, posted(&recordings))
}

fn posted(recordings: &Recordings) -> Vec<Posted> {
    let header = |request: &vc_model::RenderedRequest| {
        request.headers.get("authorization").map(|value| value.to_str().unwrap().to_owned())
    };
    recordings.take().into_iter().map(|recorded| (form(&recorded.request), header(&recorded.request))).collect()
}

/// The claims of `token`, after checking its HS256 signature with [`SECRET`].
fn claims(token: &str) -> Value {
    let (input, signature) = token.rsplit_once('.').unwrap();
    let key = hmac::Key::new(hmac::HMAC_SHA256, SECRET.as_bytes());
    hmac::verify(&key, input.as_bytes(), &URL_SAFE_NO_PAD.decode(signature).unwrap()).unwrap();
    let part = input.split('.').nth(1).unwrap();
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap()
}

fn signed(extra: &Value) -> Value {
    let mut block = json!({"alg": "HS256", "key": SECRET});
    block.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
    block
}

#[tokio::test]
async fn a_client_assertion_replaces_basic_with_a_signed_jwt_for_the_client() {
    let settings = json!({"tokenUrl": URL, "clientId": "cli", "clientAssertion": signed(&json!({}))});
    let (answer, sent) = sent("oauth2ClientCredentials", &settings).await;
    answer.unwrap();
    let [(fields, header)] = sent.as_slice() else { panic!("one token request: {sent:?}") };
    assert_eq!(*header, None, "no Basic header beside an assertion");
    assert_eq!(field(fields, "grant_type"), Some("client_credentials"));
    assert_eq!(field(fields, "client_id"), Some("cli"));
    assert_eq!(field(fields, "client_assertion_type"), Some(ASSERTION_TYPE));
    let claims = claims(field(fields, "client_assertion").unwrap());
    assert_eq!((&claims["iss"], &claims["sub"], &claims["aud"]), (&json!("cli"), &json!("cli"), &json!(URL)));
    assert_eq!(claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(), 60, "RFC 7523: short-lived");
    assert!(claims["jti"].as_str().is_some_and(|jti| jti.len() == 36));
}

#[tokio::test]
async fn an_assertions_claims_and_lifetime_replace_the_defaults() {
    let block = signed(&json!({"claims": {"aud": "https://id.test", "tenant": 7}, "expiresIn": 30, "keyId": "k1"}));
    let settings = json!({"tokenUrl": URL, "clientId": "cli", "clientAssertion": block});
    for kind in ["oauth2ClientCredentials", "oauth2Password", "oauth2RefreshToken"] {
        let extra = json!({"username": "u", "password": "pw", "refreshToken": "rt"});
        let mut settings = settings.clone();
        settings.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap());
        let (answer, sent) = self::sent(kind, &settings).await;
        answer.unwrap();
        let claims = claims(field(&sent[0].0, "client_assertion").unwrap());
        assert_eq!(
            (&claims["aud"], &claims["tenant"], &claims["iss"]),
            (&json!("https://id.test"), &json!(7), &json!("cli"))
        );
        assert_eq!(claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(), 30, "{kind}");
    }
}

#[tokio::test]
async fn an_assertion_that_cannot_be_made_fails_before_anything_is_sent() {
    let (transport, recordings) = token_server(TOKEN);
    let cases = [
        (
            standard(transport.clone()),
            json!({"alg": "HS256"}),
            AuthError::Missing { auth: "api".into(), key: "clientAssertion.key".into() },
        ),
        (
            standard(transport.clone()),
            json!("a-secret"),
            AuthError::Missing { auth: "api".into(), key: "clientAssertion: a map".into() },
        ),
        (
            AuthTypes::headless(transport),
            signed(&json!({})),
            AuthError::Key { auth: "api".into(), reason: "this build cannot sign a JWT; run it with `vc`".into() },
        ),
    ];
    for (types, block, error) in cases {
        let settings = json!({"tokenUrl": URL, "clientId": "cli", "clientAssertion": block});
        assert_eq!(types.credentials(&request("oauth2ClientCredentials", &settings)).await, Err(error));
    }
    assert_eq!(recordings.take().len(), 0);
}

#[tokio::test]
async fn the_bearer_grant_posts_a_signed_assertion_with_no_client() {
    let settings = signed(&json!({"tokenUrl": URL, "claims": {"iss": "svc@example"}, "scopes": ["a", "b"]}));
    let (answer, sent) = sent("oauth2JwtBearer", &settings).await;
    answer.unwrap();
    let [(fields, header)] = sent.as_slice() else { panic!("one token request: {sent:?}") };
    assert_eq!(*header, None);
    assert_eq!(field(fields, "grant_type"), Some("urn:ietf:params:oauth:grant-type:jwt-bearer"));
    assert_eq!(field(fields, "scope"), Some("a b"));
    assert_eq!(field(fields, "client_id"), None);
    let claims = claims(field(fields, "assertion").unwrap());
    assert_eq!((&claims["iss"], &claims["aud"]), (&json!("svc@example"), &json!(URL)), "aud defaults to tokenUrl");
    assert_eq!(claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(), 300);
    assert_eq!(claims.get("sub"), None, "only a client assertion names the client as its subject");
}

#[tokio::test]
async fn the_bearer_grant_authenticates_a_named_client_as_the_others_do() {
    let base = signed(&json!({"tokenUrl": URL, "claims": {"iss": "svc", "aud": "https://other"}, "expiresIn": 90}));
    let with = |extra: Value| {
        let mut settings = base.clone();
        settings.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap());
        settings
    };
    let (_, basic) = sent("oauth2JwtBearer", &with(json!({"clientId": "cli", "clientSecret": "s3cret"}))).await;
    assert!(basic[0].1.as_deref().is_some_and(|header| header.starts_with("Basic ")));
    let assertion = claims(field(&basic[0].0, "assertion").unwrap());
    assert_eq!(assertion["aud"], "https://other");
    assert_eq!(assertion["exp"].as_u64().unwrap() - assertion["iat"].as_u64().unwrap(), 90);
    let (_, public) = sent("oauth2JwtBearer", &with(json!({"clientId": "cli"}))).await;
    assert_eq!(field(&public[0].0, "client_id"), Some("cli"));
    let (_, asserted) =
        sent("oauth2JwtBearer", &with(json!({"clientId": "cli", "clientAssertion": signed(&json!({}))}))).await;
    assert_eq!(field(&asserted[0].0, "client_assertion_type"), Some(ASSERTION_TYPE));
    let (answer, nothing) = sent("oauth2JwtBearer", &with(json!({"clientSecret": "s3cret"}))).await;
    assert_eq!(
        answer,
        Err(AuthError::Missing { auth: "api".into(), key: "clientId".into() }),
        "a secret names a client"
    );
    assert_eq!(nothing.len(), 0);
}

#[tokio::test]
async fn only_the_bearer_grant_may_name_no_client() {
    let settings = json!({"tokenUrl": URL, "clientAssertion": signed(&json!({}))});
    let (answer, _) = sent("oauth2ClientCredentials", &settings).await;
    assert_eq!(answer, Err(AuthError::Missing { auth: "api".into(), key: "clientId".into() }));
}

#[tokio::test]
async fn the_bearer_grant_meets_the_auth_provider_contract() {
    let (transport, _) = token_server(TOKEN);
    let types = standard(transport);
    let served = signed(&json!({"tokenUrl": URL, "claims": {"iss": "svc"}}));
    let refused = signed(&json!({"tokenUrl": "https://id.test/refuse", "claims": {"iss": "svc"}}));
    auth_provider_suite(&types, &request("oauth2JwtBearer", &served), &request("oauth2JwtBearer", &refused)).await;
    let credentials = types.credentials(&request("oauth2JwtBearer", &served)).await.unwrap();
    assert_eq!(credentials.values().collect::<Vec<_>>(), ["Bearer t0k3n-abc"], "the access token, not the assertion");
}
