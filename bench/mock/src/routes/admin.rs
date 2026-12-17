use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Json, Router};
use serde::Deserialize;

use crate::error::MockError;
use crate::recorded::Recorded;
use crate::state::State as MockState;
use crate::stats::Stats;
use crate::store::Store;

/// `GET /__stats`, `GET /__requests` and `POST /__reset`. These are not counted themselves.
pub fn routes(store: &Store) -> Router {
    Router::new()
        .route("/__stats", routing::get(stats))
        .route("/__requests", routing::get(requests))
        .route("/__reset", routing::post(reset))
        .with_state(store.clone())
}

async fn stats(State(store): State<Store>) -> Result<Json<Stats>, MockError> {
    Ok(Json(store.call(|state| state.stats()).await?))
}

async fn reset(State(store): State<Store>) -> Result<StatusCode, MockError> {
    store.call(MockState::reset).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `?route=POST /v1/chat/completions` keeps only that route's requests.
#[derive(Deserialize)]
struct Only {
    route: Option<String>,
}

/// The LLM routes' last requests, oldest first (E6): what a judge was sent, for a test to check.
async fn requests(State(store): State<Store>, Query(only): Query<Only>) -> Result<Json<Vec<Recorded>>, MockError> {
    Ok(Json(store.call(move |state| state.recorded.list(only.route.as_deref())).await?))
}
