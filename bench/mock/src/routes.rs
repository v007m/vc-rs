mod admin;
mod auth;
mod aws;
mod crud;
mod digest;
mod echo;
mod events;
mod graphql;
mod grpc;
mod grpc_reflection;
mod grpc_stream;
mod jwt;
mod jwt_token;
mod llm;
mod llm_anthropic;
mod llm_embeddings;
mod llm_gemini;
mod llm_judge;
mod llm_openai;
mod llm_paraphrase;
mod llm_tools;
mod llm_user;
mod oauth;
mod oauth_device;
mod oauth_exchange;
mod openapi;
mod owned;
mod record;
mod scripted;
mod track;
mod whoami;
mod ws;

use axum::Router;
use axum::middleware;
use tower_http::compression::CompressionLayer;

use crate::store::Store;

pub use aws::{ACCESS_KEY_ID as AWS_ACCESS_KEY_ID, SECRET_ACCESS_KEY as AWS_SECRET_ACCESS_KEY};
pub use grpc::PROTO as GRPC_PROTO;
pub use jwt::{AUDIENCE as JWT_AUDIENCE, SECRET as JWT_SECRET};
pub use whoami::routes as whoami;

/// Builds the app, with `extra` routes beside the usual ones. Every route except `/__stats`, `/__reset`, `/__requests` and
/// `/__openapi/…` is counted in [`crate::Stats`]; the LLM routes also record each request for `/__requests`.
/// Responses are gzip- or brotli-compressed when the client's `Accept-Encoding` allows it.
pub fn router(store: &Store, extra: Router) -> Router {
    let recorded = Router::new()
        .merge(llm_anthropic::routes())
        .merge(llm_embeddings::routes())
        .merge(llm_gemini::routes())
        .merge(llm_openai::routes())
        .route_layer(middleware::from_fn_with_state(store.clone(), record::record));
    let counted = Router::new()
        .merge(crud::routes(store, "users"))
        .merge(crud::routes(store, "orders"))
        .merge(owned::routes(store))
        .merge(auth::routes(store))
        .merge(aws::routes())
        .merge(digest::routes(store))
        .merge(echo::routes())
        .merge(events::routes())
        .merge(graphql::routes())
        .merge(grpc::routes())
        .merge(grpc_reflection::routes())
        .merge(grpc_stream::routes())
        .merge(jwt::routes())
        .merge(jwt_token::routes())
        .merge(recorded)
        .merge(oauth::routes(store))
        .merge(oauth_device::routes(store))
        .merge(openapi::routes(store))
        .merge(scripted::routes(store))
        .merge(ws::routes())
        .merge(extra)
        .route_layer(middleware::from_fn_with_state(store.clone(), track::track));
    counted.merge(admin::routes(store)).merge(openapi::switch(store)).layer(CompressionLayer::new())
}
