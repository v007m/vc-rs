use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use tower::ServiceExt as _;

use crate::engine_fixture::project;

const SERVICE: &str = "/api/vibranium.engine.v1.EngineService";
const EXTRA: &str = "services/users/extra.test.yaml";
const EXTRA_TEST: &str = "tests:\n  - id: getsExtra\n    call: users#list\n";

/// `method`'s answer to `request` in protobuf JSON: its status and body.
async fn post(router: &Router, method: &str, request: &Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("{SERVICE}/{method}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(request.to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// The SDK service over the fixture project, as routes.
fn sdk() -> (tempfile::TempDir, Router) {
    let (dir, api) = project();
    (dir, Arc::into_inner(api).unwrap().into_sdk_service().into_router())
}

#[tokio::test(flavor = "multi_thread")]
async fn compile_keeps_a_clean_program_under_a_handle_and_gives_none_for_errors() {
    let (_dir, router) = sdk();
    let (status, clean) = post(&router, "Compile", &json!({"overlay": {EXTRA: EXTRA_TEST}})).await;
    assert_eq!(status, StatusCode::OK, "{clean}");
    assert_eq!(clean["program"], "p1", "{clean}");
    assert!(clean["checked"].as_u64().unwrap() >= 3, "{clean}");
    let broken = json!({"overlay": {EXTRA: "tests:\n  - id: getsExtra\n    call: users#nope\n"}});
    let (status, failed) = post(&router, "Compile", &broken).await;
    assert_eq!(status, StatusCode::OK, "diagnostics are an answer, not an error");
    assert_eq!(failed.get("program"), None, "no handle: {failed}");
    let errors = failed["diagnostics"].as_array().unwrap();
    assert!(errors.iter().any(|found| found["severity"] == "SEVERITY_ERROR"), "{failed}");
    let (_, kept) = post(&router, "Export", &json!({"program": "p1"})).await;
    assert_eq!(kept["files"][EXTRA], EXTRA_TEST, "a compile with errors keeps the last program");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pinned_compile_past_the_limit_still_gives_its_report_with_a_notice() {
    let (_dir, router) = sdk();
    let pinned = json!({"overlay": {EXTRA: EXTRA_TEST}, "pin": true});
    for _ in 0..crate::programs::MOST_PINNED {
        let (status, kept) = post(&router, "Compile", &pinned).await;
        assert_eq!(status, StatusCode::OK, "{kept}");
    }
    let (status, full) = post(&router, "Compile", &pinned).await;
    assert_eq!(status, StatusCode::OK, "the diagnostics are still an answer: {full}");
    assert_eq!(full.get("program"), None, "no handle: {full}");
    assert!(full["checked"].as_u64().unwrap() >= 3, "{full}");
    let notices = full["notices"].as_array().unwrap();
    assert!(notices.iter().any(|notice| notice.as_str().unwrap().contains("pinned programs")), "{full}");
}

#[tokio::test(flavor = "multi_thread")]
async fn export_gives_the_yaml_and_release_drops_the_handle() {
    let (_dir, router) = sdk();
    let json_text = r#"{"tests": [{"id": "getsExtra", "call": "users#list"}]}"#;
    let (_, compiled) = post(&router, "Compile", &json!({"overlay": {EXTRA: json_text}, "pin": true})).await;
    let program = compiled["program"].as_str().unwrap().to_owned();
    let (status, exported) = post(&router, "Export", &json!({"program": program})).await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    assert_eq!(exported, json!({"files": {EXTRA: EXTRA_TEST}}));
    let (status, released) = post(&router, "Release", &json!({"program": program})).await;
    assert_eq!((status, released), (StatusCode::OK, json!({})));
    let (status, gone) = post(&router, "Export", &json!({"program": program})).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{gone}");
    assert_eq!(gone["code"], "not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_overlay_path_out_of_the_project_is_refused_without_a_handle() {
    let (_dir, router) = sdk();
    for path in ["../escape.test.yaml", "/etc/escape.test.yaml", ".vibranium/cache/x.test.yaml"] {
        let (status, refused) = post(&router, "Compile", &json!({"overlay": {path: EXTRA_TEST}})).await;
        assert_ne!(status, StatusCode::OK, "{path}: {refused}");
        assert!(refused["code"].is_string(), "{path}: {refused}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_web_ui_service_has_no_program_handles() {
    let (_dir, api) = project();
    let router = Arc::into_inner(api).unwrap().into_service().into_router();
    for method in ["Compile", "Export", "Release"] {
        let (status, _) = post(&router, method, &json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} is only `vc sdk serve`'s");
    }
}
