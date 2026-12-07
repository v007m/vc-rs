//! `vc alerts test`: sends a sample notice through the alert channels (D257).

use std::io::Write;
use std::path::Path;

use clap::{Args, Subcommand};
use vc_engine::{AlertPreview, AlertSent};

use crate::Outcome;
use crate::explain::LayerArgs;
use crate::project;
use crate::stdout;

/// `vc alerts …`.
#[derive(Args)]
pub struct AlertsArgs {
    #[command(subcommand)]
    command: AlertsCommand,
}

#[derive(Subcommand)]
enum AlertsCommand {
    /// Sends one sample notice, titled `[test]`, through every channel of every alert rule
    /// whose profiles match. Nothing runs and nothing is recorded.
    Test {
        #[command(flatten)]
        layers: LayerArgs,
        /// Prints each channel's endpoint as written and the body it would post, and sends
        /// nothing: no secret is read and no connection is opened.
        #[arg(long)]
        dry_run: bool,
    },
}

/// `vc alerts test [--profile] [--set] [--dry-run]`: exit 0 every channel took it, 1 one did
/// not, 2 no alert rule matches the profiles; a dry run sends nothing and exits 0.
pub fn run(args: &AlertsArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let AlertsCommand::Test { layers, dry_run } = &args.command;
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    if *dry_run {
        return dry_run_of(&located.engine, layers);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let sent = match runtime.block_on(located.engine.test_alerts(&layers.request())) {
        Ok(sent) => sent,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    if sent.is_empty() {
        let help = "add an `alerts` rule, or name the profiles one lists with `--profile`";
        return Ok(Outcome::Helped("no alert rule matches these profiles".to_owned(), Some(help.to_owned())));
    }
    let mut out = stdout::out();
    for line in sent.iter().map(line) {
        writeln!(out, "{line}")?;
    }
    let failed = sent.iter().any(|sent| sent.error.is_some());
    Ok(if failed { Outcome::Exit(1) } else { Outcome::Done })
}

/// `vc alerts test --dry-run`: each channel's endpoint as written and its body, exit 0 (D981).
fn dry_run_of(engine: &vc_engine::Engine, layers: &LayerArgs) -> anyhow::Result<Outcome> {
    let previews = match engine.preview_alerts(&layers.request()) {
        Ok(previews) => previews,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    if previews.is_empty() {
        let help = "add an `alerts` rule, or name the profiles one lists with `--profile`";
        return Ok(Outcome::Helped("no alert rule matches these profiles".to_owned(), Some(help.to_owned())));
    }
    let mut out = stdout::out();
    for preview in &previews {
        write!(out, "{}", block(preview))?;
    }
    Ok(Outcome::Done)
}

/// `slack (rule 1) would post to https://hooks…`, then the body, indented; or why the channel
/// has none.
fn block(preview: &AlertPreview) -> String {
    let (channel, rule) = (&preview.channel, preview.rule);
    if let Some(error) = &preview.error {
        return format!("✗ {channel} (rule {rule}): {error}\n");
    }
    let body = format!("{:#}", preview.body);
    let body = body.lines().collect::<Vec<_>>().join("\n  ");
    format!("{channel} (rule {rule}) would post to {}\n  {body}\n", preview.endpoint)
}

/// `✓ slack (rule 1)`, or `✗ webhook (rule 2): <why>`.
fn line(sent: &AlertSent) -> String {
    let (channel, rule) = (&sent.channel, sent.rule);
    sent.error
        .as_ref()
        .map_or_else(|| format!("✓ {channel} (rule {rule})"), |error| format!("✗ {channel} (rule {rule}): {error}"))
}
