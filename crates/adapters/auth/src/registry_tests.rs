use std::sync::Arc;

use serde_json::{Value, json};
use vc_interfaces::{AuthError, AuthProvider, Credentials, Keychain, Secret, Transport};
use vc_model::Date;
use vc_testkit::{FixedClock, FixedFlow, MemoryKeychain, RecordingBrowser, ScriptedRandom, auth_provider_suite};

use super::{AuthPorts, AuthTypes};
use crate::testing::{TOKEN, field, form, request, token_server};

fn standard(transport: Arc<dyn Transport>, keychain: Option<Arc<MemoryKeychain>>) -> AuthTypes {
    let (browser, _) = RecordingBrowser::new();
    let clock = Arc::new(FixedClock(Date::parse("2027-01-15").unwrap()));
    let keychain = keychain.map(|keychain| keychain as _);
    let random = Arc::new(ScriptedRandom::new([1]));
    AuthTypes::standard(AuthPorts { transport, browser: Arc::new(browser), keychain, clock, random })
}

fn types(keychain: Option<Arc<MemoryKeychain>>) -> AuthTypes {
    standard(token_server(TOKEN).0, keychain)
}

fn oauth(url: &str, extra: &Value) -> Value {
    let mut settings = json!({"tokenUrl": url, "clientId": "cli", "clientSecret": "s3cret-value"});
    settings.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
    settings
}

#[tokio::test]
async fn every_written_type_meets_the_auth_provider_contract() {
    let types = types(None);
    let cases = [
        ("basic", json!({"username": "u", "password": "pa55word"}), json!({"username": "u"})),
        ("bearer", json!({"token": "t0k3n-value"}), json!({})),
        (
            "apiKey",
            json!({"name": "X-Key", "value": "k3y-value"}),
            json!({"name": "k", "value": "k3y-value", "in": "cookie"}),
        ),
    ];
    for (kind, served, refused) in cases {
        auth_provider_suite(&types, &request(kind, &served), &request(kind, &refused)).await;
    }
    let flow = Arc::new(FixedFlow::new(Ok(Credentials::header("authorization", "Bearer f"))));
    auth_provider_suite(&types, &request("flow", &json!({})).with_flow(flow), &request("flow", &json!({}))).await;
    auth_provider_suite(&types, &request("bearer", &json!({"token": "t0k3n"})), &request("saml", &json!({}))).await;
    let aws = json!({"region": "us-east-1", "service": "s3", "accessKeyId": "AKID", "secretAccessKey": "wJalr-s3cret"});
    let mut bad = aws.clone();
    bad["accessKeyId"] = json!("AKID/x");
    auth_provider_suite(&types, &request("awsSigV4", &aws), &request("awsSigV4", &bad)).await;
}

#[tokio::test]
async fn only_aws_sigv4_signs_and_its_credentials_are_a_signer() {
    let types = types(None);
    let aws = json!({"region": "us-east-1", "service": "s3", "accessKeyId": "AKID", "secretAccessKey": "wJalr-s3cret"});
    assert!(types.signs(&request("awsSigV4", &aws)));
    for kind in ["bearer", "mtls", "saml"] {
        assert!(!types.signs(&request(kind, &json!({}))), "{kind}");
    }
    let credentials = types.credentials(&request("awsSigV4", &aws)).await.unwrap();
    assert!(credentials.headers.is_empty() && credentials.query.is_empty() && credentials.cookies.is_empty());
    assert!(credentials.signer.is_some());
    assert_eq!(credentials.values().collect::<Vec<_>>(), ["AKID", "wJalr-s3cret"]);
}

#[tokio::test]
async fn every_oauth_grant_meets_the_auth_provider_contract() {
    let types = types(None);
    let extra = json!({"username": "u", "password": "pa55word", "refreshToken": "r3fresh-value"});
    for kind in ["oauth2ClientCredentials", "oauth2Password", "oauth2RefreshToken"] {
        let served = request(kind, &oauth("https://id.test/token", &extra));
        auth_provider_suite(&types, &served, &request(kind, &oauth("https://id.test/refuse", &extra))).await;
    }
    let keychain = Arc::new(MemoryKeychain::new());
    keychain.set("vibranium", "api@cli", &Secret::new("kept")).unwrap();
    let types = self::types(Some(keychain));
    let kind = "oauth2AuthorizationCode";
    let served = request(kind, &oauth("https://id.test/token", &json!({})));
    let refused = request(kind, &oauth("https://id.test/token", &json!({"clientId": "other"})));
    auth_provider_suite(&types, &served, &refused).await;
}

/// The keys a type needs one of, which the compiler checks as a one-of (V1005) and
/// `AUTH_NEEDS` so leaves out; each test gives them.
const ONE_OF: [(&str, &str); 1] = [("oauth2TokenExchange", "subjectToken")];

/// `settings` with the one-of keys `kind` needs.
fn with_one_of(kind: &str, mut settings: serde_json::Map<String, Value>) -> Value {
    for (_, key) in ONE_OF.iter().filter(|(of, _)| *of == kind) {
        settings.insert((*key).to_owned(), json!("cli"));
    }
    Value::Object(settings)
}

#[tokio::test]
async fn every_key_a_type_requires_is_one_the_compiler_checks_for() {
    let keychain = Arc::new(MemoryKeychain::new());
    keychain.set("vibranium", "api@cli", &Secret::new("kept")).unwrap();
    let types = types(Some(keychain));
    let flow = Arc::new(FixedFlow::new(Ok(Credentials::header("authorization", "Bearer f"))));
    let value = |key: &str| if key.ends_with("Url") { "https://id.test/token" } else { "cli" };
    for (kind, needs) in vc_model::AUTH_NEEDS.iter().filter(|(kind, _)| *kind != "plugin") {
        let settings: serde_json::Map<String, Value> =
            needs.iter().map(|key| ((*key).to_owned(), json!(value(key)))).collect();
        let request = request(kind, &with_one_of(kind, settings)).with_flow(Arc::clone(&flow) as _);
        let answer = types.credentials(&request).await;
        assert!(
            !matches!(answer, Err(AuthError::Missing { .. })),
            "{kind} requires a key AUTH_NEEDS leaves out: {answer:?}"
        );
    }
}

/// The keys a type reads late, on purpose: an authorization code reads its `authorizationUrl` and
/// `tokenUrl` only when the keychain has no refresh token. V1005 enforces them at check time,
/// which is what matters, so the adapter is left lazy.
const READ_LATE: [(&str, &str); 2] =
    [("oauth2AuthorizationCode", "authorizationUrl"), ("oauth2AuthorizationCode", "tokenUrl")];

#[tokio::test]
async fn leaving_out_any_key_a_type_needs_is_missing_that_key() {
    let types = types(None);
    let flow = Arc::new(FixedFlow::new(Ok(Credentials::header("authorization", "Bearer f"))));
    let value = |key: &str| if key.ends_with("Url") { "https://id.test/token" } else { "cli" };
    for (kind, needs) in vc_model::AUTH_NEEDS.iter().filter(|(kind, _)| *kind != "plugin") {
        for left in needs.iter().filter(|key| !READ_LATE.contains(&(*kind, **key))) {
            let kept = needs.iter().filter(|key| *key != left);
            let settings: serde_json::Map<String, Value> =
                kept.map(|key| ((*key).to_owned(), json!(value(key)))).collect();
            let mut request = request(kind, &with_one_of(kind, settings));
            if *left != "requests" {
                request = request.with_flow(Arc::clone(&flow) as _);
            }
            let answer = types.credentials(&request).await;
            let missing = matches!(&answer, Err(AuthError::Missing { key, .. }) if key == left);
            assert!(missing, "{kind} without `{left}` gives {answer:?}");
        }
    }
}

#[tokio::test]
async fn the_fixed_types_build_their_headers_and_query() {
    let types = types(None);
    let basic = types.credentials(&request("basic", &json!({"username": "u", "password": "p"}))).await.unwrap();
    assert_eq!(basic, Credentials::header("authorization", "Basic dTpw"));
    let bearer = types.credentials(&request("bearer", &json!({"token": "t"}))).await.unwrap();
    assert_eq!(bearer, Credentials::header("authorization", "Bearer t"));
    let header = types.credentials(&request("apiKey", &json!({"name": "X-Key", "value": "v", "in": "Header"}))).await;
    assert_eq!(header.unwrap(), Credentials::header("x-key", "v"));
    let query = types.credentials(&request("apiKey", &json!({"name": "Key", "value": "v", "in": "QUERY"}))).await;
    assert_eq!(query.unwrap(), Credentials::query("Key", "v"));
    let missing = types.credentials(&request("flow", &json!({}))).await.err();
    assert_eq!(missing, Some(AuthError::Missing { auth: "api".into(), key: "requests".into() }));
    let mtls = types.credentials(&request("mtls", &json!({"clientCert": "partner"}))).await;
    assert_eq!(mtls, Ok(Credentials::default()), "the client certificate is the HTTP client's to present");
    assert_eq!(
        format!("{types:?}").matches(", ").count(),
        14,
        "fifteen types, the two JWT ones and the three of #108 among them: {types:?}"
    );
    assert!(format!("{types:?}").contains("oauth2AuthorizationCode"));
}

#[tokio::test]
async fn each_grant_posts_its_fields_and_scopes() {
    let (transport, recordings) = token_server(TOKEN);
    let types = standard(transport, None);
    let extra = json!({"username": "u", "password": "pw", "refreshToken": "rt", "scopes": ["a", "b"]});
    for kind in ["oauth2ClientCredentials", "oauth2Password", "oauth2RefreshToken"] {
        types.credentials(&request(kind, &oauth("https://id.test/token", &extra))).await.unwrap();
    }
    let sent: Vec<_> = recordings.take().into_iter().map(|recorded| form(&recorded.request)).collect();
    let expected =
        [("client_credentials", None, None), ("password", Some("u"), None), ("refresh_token", None, Some("rt"))];
    for (fields, (grant, username, refresh)) in sent.iter().zip(expected) {
        assert_eq!(field(fields, "grant_type"), Some(grant));
        assert_eq!(field(fields, "scope"), Some("a b"));
        assert_eq!(field(fields, "username"), username);
        assert_eq!(field(fields, "refresh_token"), refresh);
    }
    assert_eq!(field(&sent[1], "password"), Some("pw"));
    let no_refresh = request("oauth2RefreshToken", &oauth("https://id.test/token", &json!({})));
    assert!(
        matches!(types.credentials(&no_refresh).await, Err(AuthError::Missing { ref key, .. }) if key == "refreshToken")
    );
}
