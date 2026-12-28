//! The web server `vc ui` runs (D101): the engine API over the Connect protocol, for the web UI.
//!
//! [`ConnectService`] serves one protobuf service's methods at `POST /api/<service>/<method>`:
//! unary calls as `application/proto` and server streams as `application/connect+proto`
//! envelopes, ending with an end-stream message, or the same in protobuf JSON
//! (`application/json`, `application/connect+json`, D254); the answer is in the request's codec.
//! A failed call is a [`ConnectError`], sent as Connect error JSON.
//!
//! [`ServerBuilder`] puts the services, the mounts (MCP over HTTP) and the web UI's [`Files`]
//! behind one guard and listens on `127.0.0.1` only. Every request needs one of the process's
//! random secrets (D239, D240). The [`LaunchUrl`]'s `GET /?token=…` works once: it sets the
//! `HttpOnly`, `SameSite=Strict` cookie `vc_token_<port>` that `/api` and the pages take, and
//! redirects to `/`. `/mcp` takes only the agent token that [`McpAccess`] shows, as
//! `Authorization: Bearer`. `Host` must name the server, a write from another site's page is
//! refused, there is no CORS, and the CSP is built here from the page's script hashes alone.
//!
//! [`EngineApi`] is `vibranium.engine.v1.EngineService` over one engine: each RPC a thin
//! adapter over one engine facade method, and `Run` the run's events as they happen. Given a
//! channel ([`EngineApi::run_notices`]), it tells a launcher as each run starts and ends
//! ([`RunNotice`], D1600).
//!
//! [`serve_stdio`] is `vc sdk serve` (D334): [`EngineApi::into_sdk_service`], which adds the
//! SDK's program handles, as JSON-RPC 2.0 on stdin and stdout in the LSP framing.

mod authoring_rpcs;
mod builder;
mod callbacks;
mod cancel_rpcs;
mod client_rpcs;
mod code;
mod codec;
mod compare_rpcs;
mod csp;
mod edit_rpcs;
mod editor_rpcs;
#[cfg(feature = "ui")]
mod embedded;
mod engine_api;
#[cfg(test)]
mod engine_fixture;
mod envelope;
mod error;
mod file_rpcs;
#[cfg(test)]
mod fixture;
mod guard;
mod history_rpcs;
mod live_rpcs;
mod load_stream;
mod onboarding_rpcs;
mod plugin_rpcs;
mod programs;
mod project_rpcs;
mod run_notice;
mod run_stream;
mod schedule_rpcs;
mod scheduler;
mod sdk_rpcs;
mod secret_rpcs;
mod service;
mod shell_rpcs;
mod site;
mod stdio;
mod stdio_messages;
mod token;
mod user_settings_rpcs;
mod vcs_rpcs;
mod watch_rpcs;
mod watchers;
mod wire_diagnostics;
mod wire_events;
mod wire_history;
mod wire_load;
mod wire_results;

pub use builder::{LaunchUrl, McpAccess, Server, ServerBuilder};
pub use code::Code;
#[cfg(feature = "ui")]
pub use embedded::EmbeddedUi;
pub use engine_api::EngineApi;
pub use error::{ConnectError, ServerError};
pub use run_notice::{RunKind, RunNotice, RunOutcome};
pub use scheduler::Scheduler;
pub use service::{ConnectService, Sink};
pub use shell_rpcs::{RecentProject, ShellAction, ShellRequest};
pub use site::Files;
pub use stdio::{CONTRACT_VERSION, SessionEnd, serve_stdio};
