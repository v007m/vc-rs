//! `POST /jwt/token`: a token endpoint that takes signed JWTs, as RFC 7523 describes, so an
//! end-to-end test proves what `oauth2JwtBearer` and a `clientAssertion` post (D771, D777).
//!
//! - The JWT bearer grant (section 2.1): `grant_type` is
//!   `urn:ietf:params:oauth:grant-type:jwt-bearer` and `assertion` is a JWT; no client needs to
//!   be named.
//! - A client assertion (section 2.2) with the `client_credentials` grant: `client_assertion_type`
//!   is `urn:ietf:params:oauth:client-assertion-type:jwt-bearer`, and `client_assertion` is a JWT
//!   whose `iss` and `sub` are both the form's `client_id`.
//!
//! Each JWT must verify as `/jwt/verify` checks one, its `aud` naming `vc-mock` or this
//! endpoint's URL. The access token is an HS256 JWT `/jwt/verify` accepts, for five minutes,
//! whose `sub` is the assertion's subject (its `iss` when it has none) and whose `grant` says
//! which way was taken. A JWT that fails is `invalid_grant` (400) or `invalid_client` (401), with
//! why in `error_description`.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json, Router, routing};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use super::jwt::{AUDIENCE, signature, verify};

const PATH: &str = "/jwt/token";
const BEARER_GRANT: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";
const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";
const LIFETIME: u64 = 300;

type Fields = BTreeMap<String, String>;

/// `POST /jwt/token`.
pub fn routes() -> Router {
    Router::new().route(PATH, routing::post(token))
}

/// An OAuth 2.0 error with why.
struct Refusal(StatusCode, &'static str, &'static str);

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let Self(status, error, why) = self;
        (status, Json(json!({ "error": error, "error_description": why }))).into_response()
    }
}

async fn token(headers: HeaderMap, Form(fields): Form<Fields>) -> Response {
    let endpoint =
        headers.get(header::HOST).and_then(|host| host.to_str().ok()).map(|host| format!("http://{host}{PATH}"));
    let audiences: Vec<&str> = [Some(AUDIENCE), endpoint.as_deref()].into_iter().flatten().collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    match granted(&fields, (now, &audiences)) {
        Ok((subject, grant)) => issue(&subject, grant, now).into_response(),
        Err(refusal) => refusal.into_response(),
    }
}

/// The subject the form earns a token for, and which grant it took.
fn granted(fields: &Fields, at: (u64, &[&str])) -> Result<(String, &'static str), Refusal> {
    let field = |name: &str| fields.get(name).map(String::as_str);
    let client = client(fields, at)?;
    match field("grant_type") {
        Some(BEARER_GRANT) => {
            let assertion =
                field("assertion").ok_or(Refusal(StatusCode::BAD_REQUEST, "invalid_request", "no `assertion`"))?;
            let claims =
                checked(assertion, at).map_err(|why| Refusal(StatusCode::BAD_REQUEST, "invalid_grant", why))?;
            Ok((subject(&claims), "jwt-bearer"))
        }
        Some("client_credentials") => {
            let client = client.ok_or(Refusal(StatusCode::UNAUTHORIZED, "invalid_client", "no `client_assertion`"))?;
            Ok((client, "client-assertion"))
        }
        _ => {
            Err(Refusal(StatusCode::BAD_REQUEST, "unsupported_grant_type", "the grant is not one this endpoint takes"))
        }
    }
}

/// The client its `client_assertion` proves, when the form has one; refused when it is wrong.
fn client(fields: &Fields, at: (u64, &[&str])) -> Result<Option<String>, Refusal> {
    let Some(assertion) = fields.get("client_assertion") else { return Ok(None) };
    let invalid = |why| Refusal(StatusCode::UNAUTHORIZED, "invalid_client", why);
    if fields.get("client_assertion_type").map(String::as_str) != Some(ASSERTION_TYPE) {
        return Err(invalid("`client_assertion_type` is not the JWT bearer type"));
    }
    let claims = checked(assertion, at).map_err(invalid)?;
    let id = fields.get("client_id").map(String::as_str);
    if id.is_none() || claims["iss"].as_str() != id || claims["sub"].as_str() != id {
        return Err(invalid("the assertion's `iss` and `sub` are not the `client_id`"));
    }
    Ok(id.map(str::to_owned))
}

fn checked(token: &str, (now, audiences): (u64, &[&str])) -> Result<Value, &'static str> {
    verify(token, now, audiences).map(|checked| checked["claims"].clone())
}

/// The assertion's `sub`, or its `iss` when it names no subject (RFC 7523 section 3).
fn subject(claims: &Value) -> String {
    claims["sub"].as_str().or_else(|| claims["iss"].as_str()).unwrap_or_default().to_owned()
}

/// An access token for `subject`, an HS256 JWT `/jwt/verify` accepts.
fn issue(subject: &str, grant: &str, now: u64) -> Response {
    let encoded = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let claims =
        json!({ "iss": AUDIENCE, "sub": subject, "aud": AUDIENCE, "iat": now, "exp": now + LIFETIME, "grant": grant });
    let input = format!("{}.{}", encoded(json!({ "alg": "HS256", "typ": "at+jwt" })), encoded(claims));
    let Some(signature) = signature(&input) else {
        return Refusal(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "the secret is not a key").into_response();
    };
    let access = format!("{input}.{signature}");
    Json(json!({ "access_token": access, "token_type": "Bearer", "expires_in": LIFETIME })).into_response()
}
