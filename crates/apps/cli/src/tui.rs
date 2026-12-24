//! `vc tui`: the terminal UI, which needs a terminal on stdin and stdout.

use std::io::IsTerminal;
use std::path::Path;

use clap::Args;
use vc_engine::{Engine, ExplainRequest, PluginStderr};
use vc_tui::{Depth, Palette, Theme, TuiOptions};

use crate::{Outcome, project};

/// `vc tui`.
#[derive(Args)]
pub struct TuiArgs {
    /// The active profiles, as a comma list or repeated; later ones win.
    #[arg(long = "profile", value_name = "IDS")]
    profiles: Vec<String>,
    /// The palette, `dark` or `light`; over the `tui.theme` setting, which defaults to dark.
    #[arg(long, value_name = "THEME", value_parser = ["dark", "light"])]
    theme: Option<String>,
    /// Leaves the mouse to the terminal, to select text: no clicks or wheel in the UI.
    #[arg(long)]
    no_mouse: bool,
}

/// `vc tui [--profile] [--theme] [--no-mouse]`: runs until `q`; exit 0, or 2 without a terminal or a project. Plugins'
/// stderr goes to `.vibranium/plugin-logs/<id>/stderr.log`, so it cannot garble the screen.
pub fn run(args: &TuiArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        let help = "run it in a terminal; `vc run` reports to a pipe or a CI log".to_owned();
        return Ok(Outcome::Helped("vc tui needs a terminal".to_owned(), Some(help)));
    }
    let located = match project::locate_with(project, |builder| builder.plugin_stderr(PluginStderr::Log))? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let root = located.engine.root();
    let name = root.file_name().map_or_else(|| root.display().to_string(), |name| name.to_string_lossy().into());
    let mut options = TuiOptions::new(name, args.profiles.clone());
    options.base.clone_from(&located.base);
    options.mouse = !args.no_mouse;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    options.theme = runtime.block_on(theme(&located.engine, args.theme.as_deref()));
    let quit = runtime.block_on(vc_tui::run(located.engine, options));
    crate::run::close(runtime, matches!(quit, Ok(vc_tui::Quit::Interrupted)));
    quit?;
    Ok(Outcome::Done)
}

/// The theme `vc tui` paints in (D1593): `--theme`, else the `tui.theme` setting, else dark; at
/// the depth `NO_COLOR` and `COLORTERM` give.
async fn theme(engine: &Engine, flag: Option<&str>) -> Theme {
    let named = match flag {
        Some(name) => Some(name.to_owned()),
        None => setting(engine).await,
    };
    let palette = named.as_deref().and_then(Palette::named).unwrap_or_default();
    Theme { palette, depth: Depth::from_env(|name| std::env::var(name).ok()) }
}

/// The `tui.theme` in force: none when the project cannot be read, whose tabs then say why.
async fn setting(engine: &Engine) -> Option<String> {
    let found = engine.config_values(&["tui.theme".to_owned()], &ExplainRequest::default()).await.ok()?;
    found.values.first()?.layers.first().map(|layer| layer.value.clone())
}
