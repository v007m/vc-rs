//! The token exchange grant's form and what it hides.

use serde_json::{Value, json};
use vc_interfaces::{AuthError, AuthProvider};

use super::TokenExchange;
use crate::testing::{field, form, request, token_server};
use crate::token::TokenEndpoint;

const EXCHANGED: &str = r#"{"access_token":"exch4nged","issued_token_type":"urn:ietf:params:oauth:token-type:access_token","token_type":"N_A","expires_in":60}"#;

fn settings(extra: &Value) -> Value {
    let mut settings = json!({"tokenUrl": "https://sts.test/token", "subjectToken": "su8ject"});
    settings.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
    settings
}

async fn sent(extra: &Value) -> (Result<vc_interfaces::Credentials, AuthError>, Vec<(String, String)>, bool) {
    let (transport, recordings) = token_server(EXCHANGED);
    let exchange = TokenExchange(TokenEndpoint::new(transport).anonymous());
    let got = exchange.credentials(&request("oauth2TokenExchange", &settings(extra))).await;
    let sent = recordings.take();
    let basic = sent.first().is_some_and(|sent| sent.request.headers.contains_key("authorization"));
    (got, sent.first().map(|sent| form(&sent.request)).unwrap_or_default(), basic)
}

#[tokio::test]
async fn the_grant_names_the_subject_and_its_type_and_no_client() {
    let (got, form, basic) = sent(&json!({"tokenUrl": "https://sts.test/token"})).await;
    assert_eq!(got.unwrap().headers[0].1.expose(), "Bearer exch4nged", "N_A is sent as Bearer");
    assert_eq!(field(&form, "grant_type"), Some("urn:ietf:params:oauth:grant-type:token-exchange"));
    assert_eq!(field(&form, "subject_token"), Some("su8ject"));
    assert_eq!(field(&form, "subject_token_type"), Some("urn:ietf:params:oauth:token-type:access_token"));
    assert!(field(&form, "client_id").is_none() && !basic, "no client is named");
    assert!(field(&form, "actor_token").is_none());
}

#[tokio::test]
async fn an_actor_types_resources_audience_and_scope_go_in_the_form() {
    let (got, form, basic) = sent(&json!({
        "actorToken": "act0r",
        "actorTokenType": "jwt",
        "subjectTokenType": "urn:example:custom",
        "requestedTokenType": "idToken",
        "resource": ["https://a.test", "https://b.test"],
        "audience": "orders",
        "scopes": ["read", "write"],
        "clientId": "gw",
        "clientSecret": "s3cret",
    }))
    .await;
    let credentials = got.unwrap();
    assert_eq!(field(&form, "actor_token"), Some("act0r"));
    assert_eq!(field(&form, "actor_token_type"), Some("urn:ietf:params:oauth:token-type:jwt"));
    assert_eq!(field(&form, "subject_token_type"), Some("urn:example:custom"), "a URI passes as written");
    assert_eq!(field(&form, "requested_token_type"), Some("urn:ietf:params:oauth:token-type:id_token"));
    let resources: Vec<&str> =
        form.iter().filter(|(name, _)| name == "resource").map(|(_, value)| value.as_str()).collect();
    assert_eq!(resources, ["https://a.test", "https://b.test"]);
    assert_eq!((field(&form, "audience"), field(&form, "scope")), (Some("orders"), Some("read write")));
    assert!(basic, "a client with a secret authenticates with Basic");
    let hidden: Vec<&str> = credentials.values().collect();
    assert!(hidden.contains(&"su8ject") && hidden.contains(&"act0r"), "{hidden:?}");
    assert!(!format!("{credentials:?}").contains("su8ject"));
}

#[tokio::test]
async fn a_missing_subject_or_an_unknown_type_is_refused_before_anything_is_sent() {
    let (got, form, _) = sent(&json!({"subjectToken": null})).await;
    assert!(matches!(&got, Err(AuthError::Missing { key, .. }) if key == "subjectToken"), "{got:?}");
    assert_eq!(form, Vec::<(String, String)>::new(), "nothing is sent");
    let (got, form, _) = sent(&json!({"subjectTokenType": "opaque"})).await;
    assert!(
        matches!(&got, Err(AuthError::Missing { key, .. }) if key.starts_with("subjectTokenType: one of accessToken"))
    );
    assert_eq!(form, Vec::<(String, String)>::new(), "nothing is sent");
}
