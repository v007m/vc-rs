use std::sync::Arc;

use bytes::Bytes;
use vc_testkit::{FakeTransport, FakeVcs, status};

use super::{newer, tag_version};
use crate::sample::builder;
use crate::{Engine, EngineError};

/// An engine whose transport answers every request with `code` and `body`, and checks that the
/// request is the GitHub call `vc version --check` makes.
fn answering(code: u16, body: &'static str) -> (Engine, FakeTransport) {
    let transport = FakeTransport::new(move |request, _| {
        assert_eq!(request.uri.to_string(), "https://api.github.com/repos/v007m/vc-rs/releases/latest");
        assert!(request.headers["user-agent"].to_str().is_ok_and(|agent| agent.starts_with("vc/0.1.")));
        assert_eq!(request.headers["accept"], "application/vnd.github+json");
        let mut response = status(code);
        response.body = Bytes::from_static(body.as_bytes());
        Ok(response)
    });
    let engine = builder(FakeVcs::default()).transport(Arc::new(transport.clone())).build().unwrap();
    (engine, transport)
}

#[tokio::test]
async fn a_later_tag_is_named_without_its_v() {
    let (engine, transport) = answering(200, r#"{"tag_name": "v0.2.0", "name": "0.2.0"}"#);
    assert_eq!(engine.newer_release("0.1.0").await, Ok(Some("0.2.0".to_owned())));
    assert_eq!(transport.calls(), 1);
}

#[tokio::test]
async fn the_running_version_or_a_later_one_is_up_to_date() {
    let (engine, _) = answering(200, r#"{"tag_name": "v0.1.0"}"#);
    assert_eq!(engine.newer_release("0.1.0").await, Ok(None));
    assert_eq!(engine.newer_release("0.1.1").await, Ok(None));
}

#[tokio::test]
async fn an_error_status_is_a_release_error() {
    let (engine, _) = answering(403, r#"{"message": "API rate limit exceeded"}"#);
    let error = engine.newer_release("0.1.0").await.unwrap_err();
    assert_eq!(error, EngineError::Release { reason: "GitHub answered 403 Forbidden".to_owned() });
    assert_eq!(error.to_string(), "cannot check for a newer release: GitHub answered 403 Forbidden");
    assert!(error.help().is_some_and(|help| help.contains("https://github.com/v007m/vc-rs/releases")));
}

#[tokio::test]
async fn an_answer_without_a_version_tag_is_a_release_error() {
    let (engine, _) = answering(200, r#"{"tag_name": "nightly"}"#);
    let reason = "GitHub's answer names no release tag".to_owned();
    assert_eq!(engine.newer_release("0.1.0").await, Err(EngineError::Release { reason }));
}

#[test]
fn versions_compare_by_number_and_a_release_follows_its_pre_releases() {
    assert!(newer("0.10.0", "0.9.9"));
    assert!(newer("1.0.0", "0.99.0"));
    assert!(newer("0.2.0", "0.2.0-rc.1"));
    assert!(!newer("0.2.0-rc.1", "0.2.0"));
    assert!(!newer("0.2.0", "0.2.0"));
    assert!(!newer("0.2", "0.1.0"));
    assert!(!newer("0.2.0", "dev"));
}

#[test]
fn a_tag_names_its_version_with_or_without_a_v() {
    assert_eq!(tag_version(br#"{"tag_name": "v1.2.3"}"#), Some("1.2.3".to_owned()));
    assert_eq!(tag_version(br#"{"tag_name": "1.2.3-rc.1"}"#), Some("1.2.3-rc.1".to_owned()));
    assert_eq!(tag_version(br#"{"tag_name": "release-7"}"#), None);
    assert_eq!(tag_version(b"not json"), None);
}
