//! `vc ui`: the local web UI, its engine service at `/api` and MCP at `/mcp`, over one engine,
//! on 127.0.0.1 only (G11). Its two secrets are shown only on stdout, whether or not a browser is
//! opened (D239): `vc ui: <url>`, the sign-in link, which works once, and
//! `vc ui: mcp <url> token <token>`, for MCP clients. A build without the `web-ui` feature
//! refuses with exit 2 (G12).

use std::path::Path;

use clap::Args;

use crate::Outcome;
use crate::explain::LayerArgs;

/// `vc ui`.
#[derive(Args)]
#[cfg_attr(not(feature = "web-ui"), expect(dead_code, reason = "only the web-ui build reads the flags"))]
pub struct UiArgs {
    /// The port on 127.0.0.1 to listen on.
    #[arg(long, default_value_t = 7420)]
    port: u16,
    /// Prints the sign-in URL without opening a browser.
    #[arg(long)]
    no_open: bool,
    #[command(flatten)]
    layers: LayerArgs,
}

/// `vc ui` in a build without the web UI: exit 2.
#[cfg(not(feature = "web-ui"))]
#[expect(clippy::unnecessary_wraps, reason = "the same signature as the web-ui build's `run`")]
pub fn run(_args: &UiArgs, _project: Option<&Path>) -> anyhow::Result<Outcome> {
    let help = "install vc with the UI from a clone: https://v007m.github.io/vc-rs/start/install/";
    Ok(Outcome::Helped("this vc was built without UI".to_owned(), Some(help.to_owned())))
}

/// `vc ui [--port] [--no-open] [--profile] [--set]`: serves until Ctrl-C, then exit 0; exit 2
/// when the port cannot be listened on. With no project found it serves the Scratch Pad (D1685),
/// and says so on stderr; with `--project <dir>` naming a folder with no config it serves that
/// folder, where the onboarding's Init or Demo writes one (D716).
#[cfg(feature = "web-ui")]
pub fn run(args: &UiArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match crate::project::locate_or_start(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    if located.engine.is_scratchpad() {
        eprintln!("{}", scratchpad_notice(located.engine.root()));
    }
    let layers = args.layers.request();
    let mcp = vc_mcp::VcServer::new(located.engine, layers.profiles, layers.sets);
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let served = runtime.block_on(serve::serve(mcp, args));
    // It serves until Ctrl-C, which ends whatever a tab or an agent still has in flight (D406).
    crate::run::close(runtime, matches!(served, Ok(Outcome::Done)));
    served
}

/// The stderr line `vc ui` prints when it opens the Scratch Pad (D1685).
#[cfg(feature = "web-ui")]
fn scratchpad_notice(root: &Path) -> String {
    format!("vc ui: no project here; the Client opens on your Scratch Pad ({})", root.display())
}

#[cfg(feature = "web-ui")]
mod serve {
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::sync::Arc;

    use vc_mcp::VcServer;
    use vc_server::{EmbeddedUi, EngineApi, LaunchUrl, ServerBuilder, ServerError};

    use super::UiArgs;
    use crate::{Outcome, stdout};

    /// The program that opens a URL in the default browser, and its leading arguments.
    #[cfg(target_os = "macos")]
    const OPENER: &[&str] = &["open"];
    #[cfg(target_os = "windows")]
    const OPENER: &[&str] = &["cmd", "/C", "start", ""];
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    const OPENER: &[&str] = &["xdg-open"];

    /// Binds, prints the launch URL and the MCP line, opens the URL unless `--no-open`, and serves
    /// until Ctrl-C.
    pub async fn serve(mcp: VcServer, args: &UiArgs) -> anyhow::Result<Outcome> {
        let layers = args.layers.request();
        let api =
            EngineApi::new(mcp.engine(), &tokio::runtime::Handle::current()).layered(layers.profiles, layers.sets);
        let (engine, scheduler) = api.into_scheduled_service();
        let (service, stop_mcp) = mcp.into_http();
        let ui = EmbeddedUi::default();
        if ui.is_empty() {
            eprintln!("warning: this vc was built before `web/build` existed, so only /api and /mcp answer");
        }
        let builder = ServerBuilder::new(args.port).service(engine).mcp(service).files(Arc::new(ui));
        let server = match builder.bind().await {
            Ok(server) => server,
            Err(error @ ServerError::Bind { .. }) => return Ok(not_listening(&error)),
            Err(error) => return Err(error.into()),
        };
        if let Some(problem) = server.csp_problem() {
            eprintln!("error: {problem}; the page will not load, so rebuild it with `pnpm -C web build`");
        }
        writeln!(stdout::out(), "vc ui: {}", server.launch_url().expose())?;
        if let Some(mcp) = server.mcp() {
            writeln!(stdout::out(), "vc ui: mcp {} token {}", mcp.url(), mcp.token())?;
        }
        if !args.no_open {
            open(server.launch_url());
        }
        let stop = async move {
            interrupted(tokio::signal::ctrl_c()).await;
            stop_mcp();
        };
        server.serve(stop).await?;
        // The scheduled runs are interrupted and their cleanups waited for, as a client's are (D1811).
        scheduler.stop().await;
        Ok(Outcome::Done)
    }

    /// Resolves on Ctrl-C. When Ctrl-C cannot be listened for, says so and never resolves, so
    /// the UI serves until the process is ended rather than stopping at once.
    async fn interrupted(signal: impl Future<Output = std::io::Result<()>>) {
        if let Err(error) = signal.await {
            eprintln!("warning: vc ui cannot listen for Ctrl-C ({error}); end the process to stop it");
            std::future::pending::<()>().await;
        }
    }

    fn not_listening(error: &ServerError) -> Outcome {
        let help = "pass another --port, or stop the program that is using this one";
        Outcome::Helped(error.to_string(), Some(help.to_owned()))
    }

    /// Opens `url` in the default browser on a thread of its own, which waits for the opener.
    /// The URL is on the opener's command line only while it runs.
    fn open(url: &LaunchUrl) {
        let Some((program, leading)) = OPENER.split_first() else { return };
        let mut command = Command::new(program);
        command.args(leading).arg(url.expose()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        std::thread::spawn(move || {
            if !command.status().is_ok_and(|status| status.success()) {
                eprintln!("vc ui: could not open a browser; open the URL above");
            }
        });
    }

    #[cfg(test)]
    mod tests {
        use std::time::Duration;

        use super::interrupted;

        #[tokio::test]
        async fn a_ctrl_c_that_cannot_be_listened_for_never_stops_the_ui() {
            let failing = async { Err(std::io::Error::other("no signals here")) };
            assert!(tokio::time::timeout(Duration::from_millis(50), interrupted(failing)).await.is_err());
            assert!(tokio::time::timeout(Duration::from_millis(50), interrupted(async { Ok(()) })).await.is_ok());
        }
    }
}
