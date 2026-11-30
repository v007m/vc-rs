//! `GET /jwt/verify`: checks an HS256 JWT server side, as an API that trusts vc's `jwt` auth
//! would, so an end-to-end test proves that the token vc mints verifies (D771). Written apart
//! from the signer, from RFC 7515 and RFC 7519, so the two do not share a mistake.
//!
//! The token comes from `Authorization: Bearer …` or the `access_token` query parameter. It is
//! valid when its header's `alg` is `HS256`, its signature verifies with [`SECRET`], its `exp`
//! is later than now and its `aud` is [`AUDIENCE`] or a list holding it. A valid token is 200
//! with its header and claims; any other is 401 with why. `POST /jwt/token` (in `jwt_token`)
//! checks the assertions vc posts with the same [`verify`].

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

/// The HS256 secret the mock trusts: a published test value, 32 bytes as RFC 7518 asks.
pub const SECRET: &str = "Kd4Rw8Xp2Lm7Vq9Tz3Hn6Bc1Fy5Gs0Ja";

/// The audience the mock is: a token must name it in `aud`.
pub const AUDIENCE: &str = "vc-mock";

/// `GET /jwt/verify`.
pub fn routes() -> Router {
    Router::new().route("/jwt/verify", routing::get(verify_request))
}

async fn verify_request(Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> Response {
    let Some(token) = bearer(&headers).or_else(|| query.get("access_token").cloned()) else {
        return refused("no token: send it as a bearer header or `access_token`");
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    match verify(&token, now, &[AUDIENCE]) {
        Ok(checked) => Json(checked).into_response(),
        Err(why) => refused(why),
    }
}

fn refused(why: &str) -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({ "error": "invalid_token", "message": why }))).into_response()
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    value.strip_prefix("Bearer ").map(str::to_owned)
}

/// The token's header and claims when it is valid at `now`, in seconds, for one of
/// `audiences`; else why it is not.
pub(super) fn verify(token: &str, now: u64, audiences: &[&str]) -> Result<Value, &'static str> {
    let (input, signature) = token.rsplit_once('.').ok_or("the token is not a compact JWS")?;
    let (header, claims) = input.split_once('.').ok_or("the token is not a compact JWS")?;
    let header = segment(header)?;
    if header["alg"] != "HS256" {
        return Err("the header's `alg` is not HS256");
    }
    let signature = URL_SAFE_NO_PAD.decode(signature).map_err(|_| "the signature is not base64url")?;
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).map_err(|_| "the secret is not a key")?;
    mac.update(input.as_bytes());
    mac.verify_slice(&signature).map_err(|_| "the signature does not verify")?;
    let claims = segment(claims)?;
    if claims["exp"].as_u64().is_none_or(|exp| exp <= now) {
        return Err("the token has no `exp` or has expired");
    }
    if !audience(&claims["aud"], audiences) {
        return Err("the token's `aud` does not name vc-mock");
    }
    Ok(json!({ "header": header, "claims": claims }))
}

/// A base64url segment as a JSON object.
fn segment(part: &str) -> Result<Value, &'static str> {
    let bytes = URL_SAFE_NO_PAD.decode(part).map_err(|_| "a segment is not base64url")?;
    let value = serde_json::from_slice::<Value>(&bytes).ok().filter(Value::is_object);
    value.ok_or("a segment is not a JSON object")
}

/// Whether `aud` is one of `audiences`, or a list holding one (RFC 7519 section 4.1.3).
fn audience(aud: &Value, audiences: &[&str]) -> bool {
    let named = |aud: &Value| aud.as_str().is_some_and(|aud| audiences.contains(&aud));
    match aud {
        Value::Array(auds) => auds.iter().any(named),
        aud => named(aud),
    }
}

/// `input`'s HS256 signature with [`SECRET`], base64url-encoded.
pub(super) fn signature(input: &str) -> Option<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).ok()?;
    mac.update(input.as_bytes());
    Some(URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}
