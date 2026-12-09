//! `vc mock` (D993–D1003): serves the selected `http` apis on a local port until stopped, each
//! answer an example, a recording or a generated body; a create and its item routes keep state
//! for the session; requests that do not fit their api are refused (V5137); `--record` sends
//! each request on to the real service and saves what comes back.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use vc_interfaces::{ListenError, Listening};
use vc_model::Program;

use crate::Engine;
use crate::error::EngineError;
use crate::mock_answer::Answers;
use crate::mock_check::Rules;
use crate::mock_faults::{Draws, Faults};
use crate::mock_handler::Handler;
use crate::mock_record::shown;
use crate::mock_routes::{Route, Routes};
use crate::mock_setup::{Picked, hints, listed, pick};
use crate::mock_store::{Plan, Store};
use crate::ports::{random, random_for};

/// The port `vc mock` listens on when none is given (D993).
pub const MOCK_PORT: u16 = 7422;

/// What to serve, and how (D993).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct MockRequest {
    /// File IDs and full api IDs; every api file when empty.
    pub selectors: Vec<String>,
    /// Where to listen; `127.0.0.1:7422` when `None`.
    pub address: Option<SocketAddr>,
    /// `--record <url>`: send each request on to this service and save its responses.
    pub record: Option<String>,
    /// `--delay <d|d..d>`.
    pub delay: Option<String>,
    /// `--error-rate <n%>`.
    pub error_rate: Option<String>,
    /// `--error-status <code>`.
    pub error_status: Option<u16>,
    /// `--seed <n>`; drawn when `None`.
    pub seed: Option<u64>,
    /// `--no-validate`: answer requests that do not fit their api.
    pub no_validate: bool,
    /// `--stateless`: no CRUD store.
    pub stateless: bool,
}

/// One served route, as `vc mock` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MockRoute {
    pub method: String,
    /// The path, a `${var.<name>}` segment kept as written.
    pub path: String,
    /// The api's full ID.
    pub api: String,
    /// Where its answers come from: `example`, `saved` or `generated`.
    pub answer: String,
    /// Whether the CRUD store answers it.
    pub crud: bool,
    /// The earlier api that takes every request this route matches.
    pub shadowed_by: Option<String>,
}

/// One request the mock answered.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MockHit {
    pub method: String,
    /// The path with its query.
    pub path: String,
    pub status: u16,
    /// The api that answered; `None` for no route or a fault.
    pub api: Option<String>,
    /// `crud`, `example`, `saved`, `generated`, `fault`, `V5137`, `V5138`, or why a
    /// recording was not saved.
    pub note: Option<String>,
}

/// A mock bound to its port, ready to serve.
pub struct MockServer {
    address: SocketAddr,
    routes: Vec<MockRoute>,
    skipped: Vec<String>,
    hints: Vec<String>,
    seed: u64,
    recording: Option<String>,
    listening: Box<dyn Listening>,
    handler: Arc<Handler>,
    hits: UnboundedReceiver<MockHit>,
}

impl MockServer {
    /// The address bound, with the port the OS chose for port 0.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// The routes, in the order they are tried.
    #[must_use]
    pub fn routes(&self) -> &[MockRoute] {
        &self.routes
    }

    /// The selected apis that are not served, as `<api id> (<type>)`.
    #[must_use]
    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }

    /// The vars a served file's `baseUrl` is exactly, for `--set vars.<var>=<address>`.
    #[must_use]
    pub fn hints(&self) -> &[String] {
        &self.hints
    }

    /// The seed of the draws and the generated data.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// The service `--record` sends to, with any userinfo removed, so it can be shown.
    #[must_use]
    pub fn recording(&self) -> Option<&str> {
        self.recording.as_deref()
    }

    /// Serves until `stop` completes, sending each answered request to `log`.
    ///
    /// # Errors
    ///
    /// [`EngineError::Refused`] when the port stops accepting connections.
    pub async fn serve(
        self,
        stop: impl Future<Output = ()> + Send + 'static,
        log: UnboundedSender<MockHit>,
    ) -> Result<(), EngineError> {
        let mut hits = self.hits;
        tokio::spawn(async move {
            while let Some(hit) = hits.recv().await {
                if log.send(hit).is_err() {
                    break;
                }
            }
        });
        self.listening.serve(self.handler, Box::pin(stop)).await.map_err(|error| refused(&error))
    }
}

impl Engine {
    /// Binds the mock of `request`'s apis (D993).
    ///
    /// # Errors
    ///
    /// [`EngineError::Invalid`] when the project has errors; [`EngineError::Selection`] or
    /// [`EngineError::NothingSelected`] for the selectors; [`EngineError::Setting`] for a bad
    /// `--delay`, `--error-rate`, `--error-status` or `--record`, or a port that cannot be bound.
    pub async fn mock(&self, request: &MockRequest) -> Result<MockServer, EngineError> {
        let (program, _) = self.program()?;
        let picked = pick(&program, &request.selectors)?;
        let faults = Faults::new(request.delay.as_deref(), request.error_rate.as_deref(), request.error_status)?;
        let (seed, _) = random(request.seed);
        let answers = self.mock_answers(&program, &picked.files, seed);
        let recorder = request.record.as_deref().map(|url| self.mock_recorder(&answers, url)).transpose()?;
        let address = request.address.unwrap_or_else(|| SocketAddr::from((Ipv4Addr::LOCALHOST, MOCK_PORT)));
        let listening = self.listener.listen(address).await.map_err(|error| unbound(&error))?;
        let (log, hits) = unbounded_channel();
        let parts = parts(&program, &picked, (&answers, request));
        let server = MockServer {
            address: listening.address(),
            routes: listed(&answers, &parts.routes, parts.store.as_ref().map(|(_, plan)| plan)),
            skipped: picked.skipped,
            hints: hints(&program, &picked.files),
            seed,
            recording: request.record.as_deref().map(shown),
            listening,
            handler: Arc::new(Handler {
                answers,
                routes: parts.routes,
                rules: parts.rules,
                faults,
                draws: Draws(random_for(seed, "mock faults")),
                store: parts.store,
                recorder,
                log,
            }),
            hits,
        };
        Ok(server)
    }
}

/// The routes, request checks and CRUD store of a session.
struct Parts {
    routes: Routes,
    rules: std::collections::HashMap<vc_model::ApiId, Rules>,
    store: Option<(Store, Plan)>,
}

fn parts(program: &Program, picked: &Picked, (answers, request): (&Answers, &MockRequest)) -> Parts {
    let served = picked.served.iter().filter_map(|id| program.apis.get(id));
    let routes = Routes::new(served.clone().map(Route::of).collect());
    let rules = served.filter(|_| !request.no_validate).map(|api| (api.id, Rules::of(answers, api))).collect();
    let store = (!request.stateless).then(|| {
        let plan = Plan::new(program, &routes);
        (Store::spawn(plan.id_fields.clone(), random_for(answers.seed, "mock store")), plan)
    });
    Parts { routes, rules, store }
}

/// A port that cannot be bound, as the `--port` setting's error.
fn unbound(error: &ListenError) -> EngineError {
    EngineError::Setting {
        origin: "--port".to_owned(),
        reason: format!("cannot listen on {}: {}", error.address, error.reason),
        help: Some("another program may hold the port; choose another with `--port`".to_owned()),
    }
}

fn refused(error: &ListenError) -> EngineError {
    EngineError::Refused {
        reason: format!("the mock stopped accepting connections on {}: {}", error.address, error.reason),
        help: None,
    }
}

#[cfg(test)]
#[path = "mock_tests.rs"]
mod tests;
