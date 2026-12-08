//! `vc mock`: serves the project's `http` apis on a local port until Ctrl-C (D993–D1003). It
//! prints the address, one line per route and a `--set vars.<name>` hint for each file whose
//! `baseUrl` is one var, then one line per request. Another address than loopback takes `--host` and a
//! warning (D1002).

use std::io::Write as _;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;

use clap::Args;
use tokio::sync::mpsc::unbounded_channel;
use vc_engine::{Engine, MOCK_PORT, MockHit, MockRequest, MockRoute, MockServer};

use crate::{Outcome, project, stdout};

/// `vc mock`.
#[derive(Args)]
pub struct MockArgs {
    /// File IDs (`users`) or api IDs (`users#getUser`) to serve; every api file when none is named.
    selectors: Vec<String>,
    /// The port to listen on.
    #[arg(long, default_value_t = MOCK_PORT)]
    port: u16,
    /// The IP address to listen on; anything that can reach it can call the mock.
    #[arg(long, default_value_t = IpAddr::V4(Ipv4Addr::LOCALHOST))]
    host: IpAddr,
    /// Sends each request on to this service and saves its responses in `mocks/<fileId>.yaml`.
    #[arg(long, value_name = "URL")]
    record: Option<String>,
    /// Waits before each answer: a time (`200ms`) or a range to draw from (`100ms..400ms`).
    #[arg(long, value_name = "D|D..D")]
    delay: Option<String>,
    /// Answers this share of requests with `--error-status` (`10%`).
    #[arg(long, value_name = "N%")]
    error_rate: Option<String>,
    /// The status of an injected fault, a 4xx or 5xx [default: 500].
    #[arg(long, value_name = "CODE")]
    error_status: Option<u16>,
    /// Repeats the delays, faults and generated data of an earlier session.
    #[arg(long)]
    seed: Option<u64>,
    /// Answers requests that do not fit their api instead of refusing them with V5137.
    #[arg(long)]
    no_validate: bool,
    /// Keeps no state: a create is not stored and an item route never reads one back.
    #[arg(long)]
    stateless: bool,
}

/// `vc mock [<fileId|apiId>...] [flags]`: serves until Ctrl-C, then exit 0; exit 2 for a project
/// with errors, a selection with no `http` api, a bad flag or a port that cannot be listened on.
pub fn run(args: &MockArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let served = runtime.block_on(serve(&located.engine, args));
    crate::run::close(runtime, matches!(served, Ok(Outcome::Done)));
    served
}

fn request(args: &MockArgs) -> MockRequest {
    MockRequest {
        selectors: args.selectors.clone(),
        address: Some(SocketAddr::new(args.host, args.port)),
        record: args.record.clone(),
        delay: args.delay.clone(),
        error_rate: args.error_rate.clone(),
        error_status: args.error_status,
        seed: args.seed,
        no_validate: args.no_validate,
        stateless: args.stateless,
    }
}

/// Binds, prints the routes and serves until Ctrl-C, printing a line per request.
async fn serve(engine: &Engine, args: &MockArgs) -> anyhow::Result<Outcome> {
    let server = match engine.mock(&request(args)).await {
        Ok(server) => server,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    if !args.host.is_loopback() {
        eprintln!("warning: vc mock listens on {}; anything that can reach it can call the mock", args.host);
    }
    started(&server)?;
    let (log, mut hits) = unbounded_channel::<MockHit>();
    let printer = tokio::spawn(async move {
        while let Some(hit) = hits.recv().await {
            // A closed stdout is no reason to stop answering.
            let _ = writeln!(stdout::out(), "{}", hit_line(&hit));
        }
    });
    let ended = server.serve(interrupted(tokio::signal::ctrl_c()), log).await;
    let _ = printer.await;
    Ok(ended.map_or_else(Outcome::Engine, |()| Outcome::Done))
}

/// The address, the routes, the skipped apis and the `--set` hints.
fn started(server: &MockServer) -> anyhow::Result<()> {
    let url = format!("http://{}", server.address());
    let count = server.routes().len();
    let mut out = stdout::out();
    writeln!(out, "vc mock: {url} ({count} api{}, seed {})", if count == 1 { "" } else { "s" }, server.seed())?;
    if let Some(target) = server.recording() {
        writeln!(out, "vc mock: recording {target} into mocks/")?;
    }
    for route in server.routes() {
        writeln!(out, "{}", route_line(route))?;
    }
    for skipped in server.skipped() {
        writeln!(out, "skipped {skipped}: only http apis are served")?;
    }
    for name in server.hints() {
        writeln!(out, "point tests here: --set vars.{name}={url}")?;
    }
    Ok(())
}

/// `GET /users/${var.userId}  users#get  generated, crud`, then `shadowed by <apiId>` if so.
fn route_line(route: &MockRoute) -> String {
    let mut how = vec![route.answer.clone()];
    how.extend(route.crud.then(|| "crud".to_owned()));
    how.extend(route.shadowed_by.as_ref().map(|earlier| format!("shadowed by {earlier}")));
    format!("{} {}  {}  {}", route.method, route.path, route.api, how.join(", "))
}

/// `GET /users/1 -> 200 users#get (crud)`.
fn hit_line(hit: &MockHit) -> String {
    let api = hit.api.as_ref().map(|api| format!(" {api}")).unwrap_or_default();
    let note = hit.note.as_ref().map(|note| format!(" ({note})")).unwrap_or_default();
    format!("{} {} -> {}{api}{note}", hit.method, hit.path, hit.status)
}

/// Resolves on Ctrl-C. When Ctrl-C cannot be listened for, says so and never resolves, so the
/// mock serves until the process is ended rather than stopping at once.
async fn interrupted(signal: impl Future<Output = std::io::Result<()>>) {
    if let Err(error) = signal.await {
        eprintln!("warning: vc mock cannot listen for Ctrl-C ({error}); end the process to stop it");
        std::future::pending::<()>().await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::interrupted;

    #[tokio::test]
    async fn a_ctrl_c_that_cannot_be_listened_for_never_stops_the_mock() {
        let failing = async { Err(std::io::Error::other("no signals here")) };
        assert!(tokio::time::timeout(Duration::from_millis(50), interrupted(failing)).await.is_err());
        assert!(tokio::time::timeout(Duration::from_millis(50), interrupted(async { Ok(()) })).await.is_ok());
    }
}
