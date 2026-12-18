use axum::body::{self, Body};
use axum::extract::{MatchedPath, Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;

use crate::recorded::Recorded;
use crate::store::Store;

const BODY_LIMIT: usize = 16 * 1024 * 1024;

/// Records the request's route and JSON body for `GET /__requests`, then passes it on, so a test
/// can check what was sent, such as a judge's prompt (E6). A body that is not JSON is recorded as
/// its text.
pub async fn record(State(store): State<Store>, request: Request, next: Next) -> Response {
    let template = request.extensions().get::<MatchedPath>().map_or("<unmatched>", MatchedPath::as_str);
    let route = format!("{} {template}", request.method());
    let (parts, body) = request.into_parts();
    let bytes = match body::to_bytes(body, BODY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(error) => return (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    };
    let body =
        serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    store.tell(move |state| state.recorded.push(Recorded { route, body }));
    next.run(Request::from_parts(parts, Body::from(bytes))).await
}
