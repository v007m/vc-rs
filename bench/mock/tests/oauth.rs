//! `/oauth/token`, `/oauth/authorize` and the device grant's `/oauth/device`, and token exchange.

mod support;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, LOCATION};
use reqwest::{Client, Method, StatusCode, redirect};
use serde_json::Value;
use support::{Mock, TestResult};

const CLIENT: &str = "Basic dmMtY2xpZW50OnZjLXNlY3JldA==";

async fn token(mock: &Mock, client: Option<&str>, form: &str) -> Result<(StatusCode, Value), reqwest::Error> {
    let mut request =
        mock.request(Method::POST, "/oauth/token").header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(client) = client {
        request = request.header(AUTHORIZATION, client);
    }
    let response = request.body(form.to_owned()).send().await?;
    Ok((response.status(), response.json().await?))
}

#[tokio::test]
async fn each_grant_issues_a_token_that_auth_me_accepts() -> TestResult {
    let mock = Mock::start().await?;
    let (status, issued) = token(&mock, Some(CLIENT), "grant_type=client_credentials").await?;
    assert_eq!((status, issued.get("refresh_token")), (StatusCode::OK, None));
    let access = issued["access_token"].as_str().ok_or("no access_token")?;
    assert_eq!(mock.get("/auth/me").bearer_auth(access).send().await?.status(), StatusCode::OK);
    let (_, signed_in) =
        token(&mock, None, "grant_type=password&username=ada&password=lovelace&client_id=vc-public").await?;
    let refresh = signed_in["refresh_token"].as_str().ok_or("no refresh_token")?;
    let (status, refreshed) =
        token(&mock, Some(CLIENT), &format!("grant_type=refresh_token&refresh_token={refresh}")).await?;
    assert_eq!((status, refreshed["expires_in"].as_u64()), (StatusCode::OK, Some(3600)));
    let (again, _) = token(&mock, Some(CLIENT), &format!("grant_type=refresh_token&refresh_token={refresh}")).await?;
    assert_eq!(again, StatusCode::BAD_REQUEST, "a refresh token is used once");
    assert_eq!(mock.handle.stats().await?.logins, 3);
    Ok(())
}

#[tokio::test]
async fn each_refresh_token_is_new_whoever_issues_it() -> TestResult {
    let mock = Mock::start().await?;
    let (_, signed_in) =
        token(&mock, None, "grant_type=password&username=ada&password=lovelace&client_id=vc-public").await?;
    let granted = signed_in["refresh_token"].as_str().ok_or("no refresh_token")?.to_owned();
    let (first, second) = (mock.handle.refresh_token().await?, mock.handle.refresh_token().await?);
    assert!(first != second && first != granted && second != granted, "{granted} {first} {second}");
    for refresh in [first, second, granted] {
        let (status, _) =
            token(&mock, Some(CLIENT), &format!("grant_type=refresh_token&refresh_token={refresh}")).await?;
        assert_eq!(status, StatusCode::OK, "{refresh} is still unused");
    }
    Ok(())
}

#[tokio::test]
async fn expires_in_on_the_token_url_sets_the_lifetime() -> TestResult {
    let mock = Mock::start().await?;
    let request = mock.request(Method::POST, "/oauth/token?expiresIn=30").header(AUTHORIZATION, CLIENT);
    let response =
        request.header(CONTENT_TYPE, "application/x-www-form-urlencoded").body("grant_type=client_credentials");
    let issued: Value = response.send().await?.json().await?;
    assert_eq!(issued["expires_in"].as_u64(), Some(30));
    Ok(())
}

#[tokio::test]
async fn unknown_clients_wrong_passwords_and_unknown_grants_are_refused() -> TestResult {
    let mock = Mock::start().await?;
    let (status, body) = token(&mock, Some("Basic eDp5"), "grant_type=client_credentials").await?;
    assert_eq!((status, body["error"].as_str()), (StatusCode::UNAUTHORIZED, Some("invalid_client")));
    let (status, body) = token(&mock, Some(CLIENT), "grant_type=password&username=ada&password=nope").await?;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_grant")));
    let (status, _) = token(&mock, Some(CLIENT), "grant_type=implicit").await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn authorize_redirects_with_a_code_that_is_exchanged_once() -> TestResult {
    let mock = Mock::start().await?;
    mock.handle.refresh_token().await?;
    let client = Client::builder().redirect(redirect::Policy::none()).build()?;
    let url = format!("{}/oauth/authorize?redirect_uri=http://127.0.0.1:9/cb&state=xyz", mock.handle.base_url());
    let response = client.get(url).send().await?;
    assert!(response.status().is_redirection());
    let location = response.headers().get(LOCATION).ok_or("no location")?.to_str()?.to_owned();
    assert_eq!(location, "http://127.0.0.1:9/cb?code=mock-code-1&state=xyz", "a refresh token leaves codes at 1");
    let exchange = "grant_type=authorization_code&code=mock-code-1&client_id=vc-public";
    let (status, issued) = token(&mock, None, exchange).await?;
    assert!(status == StatusCode::OK && issued["refresh_token"].is_string());
    assert_eq!(token(&mock, None, exchange).await?.0, StatusCode::BAD_REQUEST);
    let missing = client.get(format!("{}/oauth/authorize", mock.handle.base_url())).send().await?;
    assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
    Ok(())
}

const DEVICE_GRANT: &str = "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code";

/// Starts a device sign-in for the public client; its device code and verification URL.
async fn started(mock: &Mock) -> Result<(String, String), Box<dyn std::error::Error>> {
    let response = mock
        .request(Method::POST, "/oauth/device?interval=2")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("client_id=vc-public&scope=openid")
        .send()
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = response.json().await?;
    assert_eq!((body["interval"].as_u64(), body["expires_in"].as_u64()), (Some(2), Some(600)));
    let complete = body["verification_uri_complete"].as_str().ok_or("no verification_uri_complete")?.to_owned();
    assert!(complete.starts_with(body["verification_uri"].as_str().ok_or("no verification_uri")?));
    Ok((body["device_code"].as_str().ok_or("no device_code")?.to_owned(), complete))
}

#[tokio::test]
async fn a_device_sign_in_is_pending_until_approved_and_then_used_up() -> TestResult {
    let mock = Mock::start().await?;
    let (device, complete) = started(&mock).await?;
    let poll = format!("{DEVICE_GRANT}&device_code={device}&client_id=vc-public");
    let (status, pending) = token(&mock, None, &poll).await?;
    assert_eq!((status, pending["error"].as_str()), (StatusCode::BAD_REQUEST, Some("authorization_pending")));
    let path = complete.split_once("/oauth/").map(|(_, path)| format!("/oauth/{path}")).ok_or("no path")?;
    assert_eq!(mock.get(&path).send().await?.status(), StatusCode::OK);
    let (status, granted) = token(&mock, None, &poll).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(granted["refresh_token"].is_string());
    let (_, again) = token(&mock, None, &poll).await?;
    assert_eq!(again["error"].as_str(), Some("expired_token"), "a device code is used once");
    Ok(())
}

#[tokio::test]
async fn a_denied_sign_in_is_access_denied_and_an_unknown_client_is_refused() -> TestResult {
    let mock = Mock::start().await?;
    let (device, complete) = started(&mock).await?;
    let path = complete.split_once("/oauth/").map(|(_, path)| format!("/oauth/{path}&deny=1")).ok_or("no path")?;
    assert_eq!(mock.get(&path).send().await?.status(), StatusCode::OK);
    let (_, denied) = token(&mock, None, &format!("{DEVICE_GRANT}&device_code={device}&client_id=vc-public")).await?;
    assert_eq!(denied["error"].as_str(), Some("access_denied"));
    let stranger = mock
        .request(Method::POST, "/oauth/device")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("client_id=nobody")
        .send()
        .await?;
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(mock.get("/oauth/device/verify?user_code=NONE").send().await?.status(), StatusCode::NOT_FOUND);
    Ok(())
}

const EXCHANGE: &str = "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Atoken-exchange";
const ACCESS: &str = "urn%3Aietf%3Aparams%3Aoauth%3Atoken-type%3Aaccess_token";

#[tokio::test]
async fn a_token_exchange_trades_an_issued_token_and_needs_no_client() -> TestResult {
    let mock = Mock::start().await?;
    let (_, issued) = token(&mock, Some(CLIENT), "grant_type=client_credentials").await?;
    let subject = issued["access_token"].as_str().ok_or("no access_token")?.to_owned();
    let form = format!("{EXCHANGE}&subject_token={subject}&subject_token_type={ACCESS}");
    let (status, traded) = token(&mock, None, &form).await?;
    assert_eq!(status, StatusCode::OK, "{traded}");
    let traded = traded["access_token"].as_str().ok_or("no access_token")?;
    assert_ne!(traded, subject);
    let me = mock.get("/auth/me").header(AUTHORIZATION, format!("Bearer {traded}")).send().await?;
    assert_eq!(me.status(), StatusCode::OK);
    let actor = format!("{form}&actor_token={subject}&actor_token_type={ACCESS}");
    assert_eq!(token(&mock, None, &actor).await?.0, StatusCode::OK, "an issued actor is taken too");
    let unknown = format!("{EXCHANGE}&subject_token=forged&subject_token_type={ACCESS}");
    let (status, refused) = token(&mock, None, &unknown).await?;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_grant")));
    let untyped = format!("{EXCHANGE}&subject_token={subject}");
    let (status, refused) = token(&mock, None, &untyped).await?;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_request")));
    Ok(())
}
