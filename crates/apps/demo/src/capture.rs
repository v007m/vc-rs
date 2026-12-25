//! Capture mode (#187): `vc-demo --capture`, which `vc demo start` passes when `VC_CAPTURE` is
//! set, answers with a fixed `date` and names a fixed pid, so the docs pictures of its exchanges
//! are the same on every take. Hyper adds a `date` only to a response that has none.

use axum::Router;
use axum::http::HeaderValue;
use axum::http::header::DATE;
use axum::middleware::map_response;
use axum::response::Response;

use crate::routes::PID_HEADER;

/// The `date` every captured answer carries: the docs' first run, 2026-11-02 09:30 UTC.
pub const CAPTURED_DATE: &str = "Mon, 02 Nov 2026 09:30:00 GMT";
/// The pid a captured `/echo` names.
pub const CAPTURED_PID: u32 = 4242;

/// `router` answering with [`CAPTURED_DATE`] and, where it names a pid, [`CAPTURED_PID`].
pub fn captured(router: Router) -> Router {
    router.layer(map_response(steady))
}

async fn steady(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(DATE, HeaderValue::from_static(CAPTURED_DATE));
    if headers.contains_key(PID_HEADER) {
        headers.insert(PID_HEADER, CAPTURED_PID.into());
    }
    response
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use axum::http::header::DATE;
    use tower::ServiceExt;

    use super::{CAPTURED_DATE, CAPTURED_PID, captured};
    use crate::router;
    use crate::routes::PID_HEADER;

    async fn headers(app: axum::Router, path: &str) -> axum::http::HeaderMap {
        let request = Request::builder().uri(path).body(Body::empty()).unwrap();
        app.oneshot(request).await.unwrap().headers().clone()
    }

    #[tokio::test]
    async fn a_captured_echo_names_the_fixed_pid_and_date() {
        let shown = headers(captured(router()), "/echo").await;
        assert_eq!(shown.get(PID_HEADER).unwrap(), CAPTURED_PID.to_string().as_str());
        assert_eq!(shown.get(DATE).unwrap(), CAPTURED_DATE);
    }

    #[tokio::test]
    async fn other_captured_answers_get_the_date_and_no_pid() {
        let shown = headers(captured(router()), "/users").await;
        assert_eq!(shown.get(DATE).unwrap(), CAPTURED_DATE);
        assert!(shown.get(PID_HEADER).is_none());
    }

    #[tokio::test]
    async fn the_demo_uncaptured_names_its_own_pid() {
        let shown = headers(router(), "/echo").await;
        assert_eq!(shown.get(PID_HEADER).unwrap(), std::process::id().to_string().as_str());
    }
}
