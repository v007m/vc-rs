//! `vc load <scenarioId>`: runs a load scenario with live metrics.

use std::io::Write as _;
use std::path::Path;

use clap::Args;
use tokio::sync::mpsc::{self, Receiver};
use vc_engine::{Engine, EngineError, Event, LoadReport, LoadRequest, LoadWatch};

use crate::explain::LayerArgs;
use crate::run::Stops;
use crate::stdout;
use crate::{Outcome, project};

/// Live lines the printer may fall behind by before ticks are dropped.
const TICKS: usize = 4;

/// `vc load …`.
#[derive(Args)]
pub struct LoadArgs {
    /// The scenario to run: its load file's ID (`checkout.peak` for
    /// `load/checkout/peak.load.yaml`).
    scenario: String,
    #[command(flatten)]
    layers: LayerArgs,
    /// Sets one var for this run (`--var userId=7`); repeat it for more. It beats every other
    /// level: the config's, a file's, a test's and saved values.
    #[arg(long = "var", value_name = "NAME=VALUE")]
    vars: Vec<String>,
    /// The seed for the mix picks and generated data; a run's report gives its seed to pass here.
    #[arg(long, value_name = "N")]
    seed: Option<u64>,
    /// Prints the final report as JSON on stdout, with no live line.
    #[arg(long)]
    json: bool,
}

/// `vc load <scenarioId> [--profile] [--set] [--seed] [--json]`: a live line each second on stderr, then
/// the summary; exit 0 within thresholds, 1 blocked by a shared action, 2 unknown scenario or
/// bad flag, 3 a threshold breached, 130 cancelled (D127).
pub fn run(args: &LoadArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate_signing_in(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let layers = args.layers.request();
    let sets = layers.sets.into_iter().chain(crate::run::var_settings(&args.vars)).collect();
    let request = LoadRequest { scenario: args.scenario.clone(), profiles: layers.profiles, sets, seed: args.seed };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let (stop, mut stops) = crate::run::stops();
    let report = runtime.block_on(async {
        let signals = tokio::spawn(crate::run::ctrl_c(stop));
        let report = measure((&located.engine, &request), &mut stops, !args.json).await;
        signals.abort();
        report
    });
    crate::run::close(runtime, stops.interrupted());
    match report {
        Ok(report) => finished(&report, args.json),
        Err(error) => Ok(Outcome::Engine(error)),
    }
}

/// Runs `request` on `engine`, printing a live line per tick when `live`; each value on `stops`
/// (a Ctrl-C) interrupts the run.
async fn measure(
    (engine, request): (&Engine, &LoadRequest),
    stops: &mut Stops,
    live: bool,
) -> Result<LoadReport, EngineError> {
    let (interrupter, interrupts) = vc_engine::interrupts();
    let (ticks, heard) = mpsc::channel(TICKS);
    let printer = live.then(|| tokio::spawn(print_ticks(heard)));
    let load = engine.load(request, LoadWatch { interrupts, ticks: live.then_some(ticks) });
    tokio::pin!(load);
    let report = loop {
        tokio::select! {
            report = &mut load => break report,
            Some(()) = stops.next() => interrupter.interrupt(),
        }
    };
    if let Some(printer) = printer {
        printer.await.ok();
    }
    report
}

/// Prints each tick on stderr until the run lets go of its sender.
async fn print_ticks(mut heard: Receiver<Event>) {
    while let Some(event) = heard.recv().await {
        if let Some(line) = line(&event) {
            eprintln!("{line}");
        }
    }
}

/// `  12s  50 users  412 rps  p50 31ms  p95 88ms  p99 140ms  0 errors`, then what breaches.
fn line(event: &Event) -> Option<String> {
    let Event::LoadTick { second, users, rps, p50, p95, p99, errors, breaching, .. } = event else {
        return None;
    };
    let (p50, p95, p99) = (p50.as_millis(), p95.as_millis(), p99.as_millis());
    let (users, errors) = (counted(u64::from(*users), "user"), counted(*errors, "error"));
    let mut line = format!("{second:>5}s  {users}  {rps} rps  p50 {p50}ms  p95 {p95}ms  p99 {p99}ms  {errors}");
    if !breaching.is_empty() {
        line.push_str("  breaching: ");
        line.push_str(&breaching.join(", "));
    }
    Some(line)
}

/// `1 user`, `50 users`.
fn counted(count: u64, noun: &str) -> String {
    if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") }
}

/// Prints the notices and the summary (or the JSON report), and ends with the run's exit code.
fn finished(report: &LoadReport, json: bool) -> anyhow::Result<Outcome> {
    crate::notice::print(&report.notices);
    let mut out = stdout::out();
    if json {
        writeln!(out, "{:#}", report.json())?;
    } else {
        write!(out, "{}", report.text())?;
    }
    Ok(Outcome::Exit(report.exit))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vc_engine::{Event, HostStats};

    use super::line;

    fn tick(users: u32, errors: u64, breaching: Vec<String>) -> Event {
        let ms = Duration::from_millis;
        Event::LoadTick {
            second: 12,
            users,
            rps: 412,
            p50: ms(31),
            p90: ms(70),
            p95: ms(88),
            p99: ms(140),
            errors,
            breaching,
            host: HostStats::default(),
        }
    }

    #[test]
    fn a_tick_prints_its_second_users_rate_latencies_and_errors() {
        let printed = line(&tick(50, 0, Vec::new()));
        assert_eq!(printed.as_deref(), Some("   12s  50 users  412 rps  p50 31ms  p95 88ms  p99 140ms  0 errors"));
    }

    #[test]
    fn one_user_and_one_error_are_singular_and_breaches_are_named() {
        let printed = line(&tick(1, 1, vec!["p95".to_owned(), "errorRate".to_owned()]));
        let want = "   12s  1 user  412 rps  p50 31ms  p95 88ms  p99 140ms  1 error  breaching: p95, errorRate";
        assert_eq!(printed.as_deref(), Some(want));
    }
}
