//! The device authorization grant's side of the mock (RFC 8628): `POST /oauth/device` starts a
//! sign-in, `GET /oauth/device/verify?user_code=…` approves it (`&deny=1` denies it), and the
//! token endpoint's `device_code` grant answers `authorization_pending` until then.

use std::collections::BTreeMap;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing;
use axum::{Form, Json, Router};
use serde_json::json;

use super::oauth::{known_client, refused};
use crate::error::MockError;
use crate::state::Approval;
use crate::store::Store;

type Fields = BTreeMap<String, String>;

/// How long a device code holds, unless `?expiresIn=` says otherwise.
const EXPIRES_IN_SECS: u64 = 600;

pub fn routes(store: &Store) -> Router {
    Router::new()
        .route("/oauth/device", routing::post(start))
        .route("/oauth/device/verify", routing::get(verify))
        .with_state(store.clone())
}

/// Takes the URL's query and the client's headers together.
async fn start(
    State(store): State<Store>,
    (Query(query), headers): (Query<Fields>, HeaderMap),
    Form(fields): Form<Fields>,
) -> Response {
    if !known_client(&headers, &fields) {
        return refused(StatusCode::UNAUTHORIZED, "invalid_client");
    }
    let host = headers.get(header::HOST).and_then(|host| host.to_str().ok()).unwrap_or("localhost");
    let (device_code, user_code) = match store.call(|state| state.devices.start()).await {
        Ok(codes) => codes,
        Err(error) => return error.into_response(),
    };
    let verify = format!("http://{host}/oauth/device/verify");
    let number = |name: &str, default: u64| query.get(name).and_then(|value| value.parse().ok()).unwrap_or(default);
    Json(json!({
        "device_code": device_code,
        "user_code": user_code,
        "verification_uri": verify,
        "verification_uri_complete": format!("{verify}?user_code={user_code}"),
        "expires_in": number("expiresIn", EXPIRES_IN_SECS),
        "interval": number("interval", 1),
    }))
    .into_response()
}

async fn verify(State(store): State<Store>, Query(query): Query<Fields>) -> Response {
    let user_code = query.get("user_code").cloned().unwrap_or_default();
    let approval = if query.contains_key("deny") { Approval::Denied } else { Approval::Approved };
    match store.call(move |state| state.devices.decide(&user_code, approval)).await {
        Ok(true) => "done".into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => error.into_response(),
    }
}

/// The `device_code` grant: `Ok(true)` for an approved sign-in, else the OAuth error code.
pub async fn grant(store: &Store, fields: &Fields) -> Result<Result<bool, &'static str>, MockError> {
    let device_code = fields.get("device_code").cloned().unwrap_or_default();
    Ok(match store.call(move |state| state.devices.poll(&device_code)).await? {
        Some(Approval::Approved) => Ok(true),
        Some(Approval::Pending) => Err("authorization_pending"),
        Some(Approval::Denied) => Err("access_denied"),
        None => Err("expired_token"),
    })
}
