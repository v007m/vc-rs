use std::fs;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, header};
use http_body_util::BodyExt as _;
use prost::Message as _;
use tokio::sync::watch;
use tower::ServiceExt as _;
use vc_contracts::engine::v1 as wire;

use crate::engine_fixture::{TESTS, project};
use crate::envelope;

const WATCH: &str = "/api/vibranium.engine.v1.EngineService/WatchFiles";

/// `WatchFiles` over the fixture project, stopped when `stop` turns true; the response body.
async fn watching(stop: watch::Receiver<bool>) -> (tempfile::TempDir, Body) {
    let (dir, api) = project();
    let router = Arc::into_inner(api).unwrap().into_service().stopped_by(stop).into_router();
    let request = Request::post(WATCH)
        .header(header::CONTENT_TYPE, "application/connect+proto")
        .body(Body::from(envelope::message(&wire::WatchFilesRequest::default().encode_to_vec())))
        .unwrap();
    (dir, router.oneshot(request).await.unwrap().into_body())
}

/// The next frame's flags and payload.
async fn frame(body: &mut Body) -> Option<(u8, Vec<u8>)> {
    let data = body.frame().await?.unwrap().into_data().unwrap();
    let (head, payload) = data.split_at(5);
    Some((head[0], payload.to_vec()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_file_arrives_as_a_batch_of_its_path() {
    let (_stop, stop) = watch::channel(false);
    let (dir, mut body) = watching(stop).await;
    let edited = dir.path().join(TESTS);
    let saving = tokio::spawn(async move {
        for _ in 0..40 {
            fs::write(&edited, format!("{}\n", fs::read_to_string(&edited).unwrap())).unwrap();
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    });
    let (flags, payload) = tokio::time::timeout(Duration::from_secs(10), frame(&mut body)).await.unwrap().unwrap();
    saving.abort();
    assert_eq!(flags, 0, "a message, not the end of the stream");
    assert_eq!(wire::WatchFilesResponse::decode(payload.as_slice()).unwrap().paths, [TESTS]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_servers_shutdown_ends_the_watch() {
    let (stopping, stop) = watch::channel(false);
    let (_dir, mut body) = watching(stop).await;
    stopping.send_replace(true);
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some((flags, _)) = frame(&mut body).await {
            if flags == 2 {
                return true;
            }
        }
        true
    });
    assert!(ended.await.unwrap());
}
