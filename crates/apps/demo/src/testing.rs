//! What the route tests share: a request to the router and its answer, and a gRPC call's.

use axum::Router;
use axum::body::{self, Body, Bytes};
use axum::http::{Method, Request, StatusCode};
#[cfg(not(target_family = "wasm"))]
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

/// The status and JSON body (`null` when empty) of `method path` with `body`.
pub async fn send(app: &Router, method: Method, path: &str, body: &str) -> (StatusCode, Value) {
    sent(app, Request::builder().method(method).uri(path), body).await
}

/// The status and JSON body (`null` when empty) of `request` with `body`.
pub async fn sent(app: &Router, request: axum::http::request::Builder, body: &str) -> (StatusCode, Value) {
    let response = app.clone().oneshot(request.body(Body::from(body.to_owned())).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// The status, messages and trailers `(grpc-status, grpc-message)` of `body` posted to `path`.
#[cfg(not(target_family = "wasm"))]
pub async fn call(path: &str, content_type: &str, body: Bytes) -> (StatusCode, Vec<Vec<u8>>, (String, String)) {
    let request = Request::builder().method(Method::POST).uri(path).header("content-type", content_type);
    let response = crate::routes::router().oneshot(request.body(Body::from(body)).unwrap()).await.unwrap();
    let status = response.status();
    let collected = response.into_body().collect().await.unwrap();
    let trailers = collected.trailers().cloned().unwrap_or_default();
    let text = |name: &str| trailers.get(name).map(|value| value.to_str().unwrap().to_owned()).unwrap_or_default();
    let bytes = collected.to_bytes();
    let replies = crate::grpc::messages(&bytes).unwrap().into_iter().map(<[u8]>::to_vec).collect();
    (status, replies, (text("grpc-status"), text("grpc-message")))
}
