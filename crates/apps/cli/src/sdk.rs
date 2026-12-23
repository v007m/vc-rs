//! `vc sdk serve`: the engine for the TypeScript and Python SDKs, over stdio (D334). Stdout
//! carries the protocol, so nothing else is printed there. `vc sdk generate` is in
//! [`crate::sdk_generate`].

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use clap::{Args, Subcommand};
use tokio::io::BufReader;
use tokio::runtime::Runtime;
use vc_server::{CONTRACT_VERSION, EngineApi, SessionEnd, serve_stdio};

use crate::explain::LayerArgs;
use crate::sdk_generate::{self, GenerateArgs};
use crate::{Outcome, project};

/// How long the close waits for the session's runs to finish their cleanups: the session's end
/// is not an interrupt, so the close waits (D406), but not for ever, since a write to a stdout
/// the SDK no longer reads never returns.
const CLEANUPS: Duration = Duration::from_secs(10);

/// `vc sdk`.
#[derive(Subcommand)]
pub enum SdkCommand {
    /// Serves the engine.v1 contract over stdin and stdout (JSON-RPC 2.0, LSP framing) to the
    /// SDK that started it, until it closes stdin.
    Serve(ServeArgs),
    /// Writes typed helpers for the SDK from the api files: `vc.gen.ts` or the `vc_gen`
    /// package, with each api's vars and response paths and each hook's name.
    Generate(GenerateArgs),
}

/// `vc sdk serve`.
#[derive(Args)]
pub struct ServeArgs {
    #[command(flatten)]
    layers: LayerArgs,
}

/// `vc sdk serve` or `vc sdk generate`.
pub fn run(command: &SdkCommand, project: Option<&Path>) -> anyhow::Result<Outcome> {
    match command {
        SdkCommand::Serve(args) => serve(args, project),
        SdkCommand::Generate(args) => sdk_generate::run(args, project),
    }
}

/// `vc sdk serve [--profile] [--set]`: serves until the SDK closes stdin; exit 0, or 2 when the
/// project cannot be found, a profile or `--set` is bad, the SDK speaks another major version of
/// the contract, or a message on stdin is not framed.
fn serve(args: &ServeArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let layers = args.layers.request();
    if let Err(error) = located.engine.check_layers(&layers) {
        return Ok(Outcome::Engine(error));
    }
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let api = EngineApi::new(Arc::new(located.engine), runtime.handle()).layered(layers.profiles, layers.sets);
    let service = api.into_sdk_service();
    let stdio = (BufReader::new(tokio::io::stdin()), tokio::io::stdout(), tokio::io::stderr());
    let ended = runtime.block_on(serve_stdio(service, stdio));
    close(runtime, ended);
    Ok(outcome(ended))
}

/// Stops the session's runtime. A session refused or broken while stdin stays open leaves a
/// blocking read of stdin that only the SDK can end, so with no task left (no run in flight) the
/// runtime is left behind at once (#166); otherwise the close waits for the runs' cleanups.
fn close(runtime: Runtime, ended: SessionEnd) {
    let reading = !matches!(ended, SessionEnd::Closed);
    if reading && runtime.metrics().num_alive_tasks() == 0 {
        runtime.shutdown_background();
    } else {
        runtime.shutdown_timeout(CLEANUPS);
    }
}

/// The exit a session's end gives.
fn outcome(ended: SessionEnd) -> Outcome {
    match ended {
        SessionEnd::Closed => Outcome::Done,
        SessionEnd::Refused => Outcome::Helped(
            format!("the SDK speaks another major version of the engine contract than this vc ({CONTRACT_VERSION})"),
            Some("install the SDK release made for this vc".to_owned()),
        ),
        SessionEnd::Broken => Outcome::Helped(
            "a message on stdin was not one".to_owned(),
            Some("frame each JSON-RPC message with a `Content-Length` header, as LSP does".to_owned()),
        ),
        _ => Outcome::Failed,
    }
}
