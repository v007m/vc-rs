//! The demo service of the `vc init` sample: `/users`, a small bounded store, and `/echo`; the
//! test routes `/slow`, `/flaky`, `/status/{code}` and `/poll/{id}` (D329), and the event stream
//! `/events` (D426), `/graphql` (D349), JSON-RPC 2.0 at `/rpc` (D1140) and tRPC at `/trpc/{procedure}`
//! (D1141) over the same users, and in the binary the WebSocket `/ws` (D465) and the gRPC `demo.v1.GreeterService` with
//! reflection (D843); sign-in at `/auth/token`, `/auth/me` and `/oauth/token`, and the users API's
//! specs under `/openapi` (D331). The `vc-demo` binary serves it on localhost; the docs
//! playground calls [`router`] in process, with no socket (D293).

mod auth;
mod calls;
mod capture;
mod events;
mod graphql;
mod graphql_parse;
#[cfg(not(target_family = "wasm"))]
mod grpc;
#[cfg(not(target_family = "wasm"))]
mod grpc_reflection;
mod jsonrpc;
mod openapi;
mod routes;
mod scripted;
mod trpc;
mod users;
#[cfg(not(target_family = "wasm"))]
mod ws;
#[cfg(not(target_family = "wasm"))]
mod ws_chat;

#[cfg(test)]
mod testing;

pub use capture::{CAPTURED_DATE, CAPTURED_PID, captured};
pub use routes::router;
