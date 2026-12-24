use std::io::Write as _;
use std::path::{Path, PathBuf};

use clap::Args;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use vc_engine::{CheckReport, Engine, EngineError, Render as _, ReportFlags, RunReport, RunRequest, TextRenderer};

use crate::Outcome;
use crate::check::use_color;
use crate::project::{self, Located};
use crate::select::PlanArgs;
use crate::stdout;

#[derive(Args)]
#[command(mut_arg("include_skipped", |arg| arg.help("Also runs the tests marked `skip`")))]
#[expect(clippy::struct_excessive_bools, reason = "each bool is one independent command-line flag")]
pub struct RunArgs {
    #[command(flatten)]
    plan: PlanArgs,
    /// Sets one var for this run (`--var userId=7`); repeat it for more. It beats every other
    /// level: the config's, a file's, a test's, a step's and saved values.
    #[arg(long = "var", value_name = "NAME=VALUE")]
    vars: Vec<String>,
    /// The seed for generated data; a failing run prints its seed to pass here.
    #[arg(long, value_name = "N")]
    seed: Option<u64>,
    /// Starts no more tests after the first failure.
    #[arg(long)]
    bail: bool,
    /// Test instances at once, over `limits.concurrency`.
    #[arg(long, value_name = "N")]
    concurrency: Option<u32>,
    /// The console format: `spec` (the default) or `json`.
    #[arg(long, value_name = "FORMAT")]
    reporter: Option<String>,
    /// Same as `--reporter json`.
    #[arg(long, conflicts_with = "reporter")]
    json: bool,
    /// The report files to write, as a comma list or repeated: `ctrf`, `junit`, `html`. Over
    /// the config's `reports.formats`; `ctrf` when neither names any.
    #[arg(long = "report", value_name = "FORMATS")]
    reports: Vec<String>,
    /// The folder the report files go in, as they are, over the config's `reports.dir`; else
    /// each run's files go in `<reports.dir>/<run>/`.
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
    /// Writes the HTML report as one self-contained file, over `reports.html.layout`.
    #[arg(long)]
    single_file: bool,
    /// Runs the tests that failed or were blocked in the last run, under its profiles.
    #[arg(long)]
    failed: bool,
    /// Runs `cache:` actions every time and asks model scores afresh, neither reading nor writing
    /// the cross-run cache.
    #[arg(long)]
    no_cache: bool,
    /// Fails the run on every failure, including those under `allowFailure`.
    #[arg(long)]
    strict: bool,
    /// Prints the run's instances per tag of this namespace after the totals (`owasp`,
    /// `acme-pii`); repeat it for more. Display only: it never changes the exit code.
    #[arg(long = "by-tag", value_name = "NS")]
    by_tag: Vec<String>,
}

/// `vc run [selectors] [flags]`: exit 0 passed, 1 failed or blocked, 2 nothing ran, 130
/// cancelled (D127).
pub fn run(args: &RunArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate_signing_in(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let request = match args.request(&located)? {
        Ok(request) => request,
        Err(reason) => return Ok(Outcome::Refused(reason)),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let (stop, mut stops) = stops();
    let report = runtime.block_on(async {
        let signals = tokio::spawn(ctrl_c(stop));
        let report = execute(&located.engine, &request, &mut stops).await;
        signals.abort();
        report
    });
    close(runtime, stops.interrupted());
    match report {
        Err(EngineError::Invalid(check)) if request.console.as_deref() == Some("json") => refused_as_event(&check),
        Err(error) if request.console.as_deref() == Some("json") => {
            if let Some(event) = error.selection_event() {
                writeln!(stdout::out(), "{event}")?;
            }
            Ok(Outcome::Engine(error))
        }
        report => Ok(report.map_or_else(Outcome::Engine, |report| {
            if request.console.as_deref() != Some("json") {
                crate::by_tag::print(&report.by_tag);
            }
            finished(&report)
        })),
    }
}

/// A JSON run the project's errors refuse: the check report as one `runRefused` line on stdout,
/// so a script reads one JSON stream, and the diagnostics as text on stderr.
fn refused_as_event(check: &CheckReport) -> anyhow::Result<Outcome> {
    writeln!(stdout::out(), "{}", check.refused_event()?)?;
    let renderer = TextRenderer::default().color(use_color(&std::io::stderr()));
    eprint!("{}", renderer.render(&check.diagnostics, &check.files)?);
    Ok(Outcome::Refused(format!("the project has {}; nothing ran", check.summary().errors_text())))
}

impl RunArgs {
    /// What these flags ask of the engine; `Ok(Err(reason))` when a selector cannot be read.
    pub fn request(&self, located: &Located) -> anyhow::Result<Result<RunRequest, String>> {
        let mut plan = match self.plan.request(located) {
            Ok(plan) => plan,
            Err(reason) => return Ok(Err(reason)),
        };
        plan.sets.extend(var_settings(&self.vars));
        let out = self.out.as_ref().map(|out| std::env::current_dir().map(|cwd| cwd.join(out))).transpose()?;
        Ok(Ok(RunRequest {
            plan,
            seed: self.seed,
            bail: self.bail,
            concurrency: self.concurrency,
            console: if self.json { Some("json".to_owned()) } else { self.reporter.clone() },
            files: ReportFlags { formats: self.reports.clone(), out, single_file: self.single_file },
            color: use_color(&std::io::stdout()),
            failed: self.failed,
            no_cache: self.no_cache,
            strict: self.strict,
            by_tag: self.by_tag.clone(),
            unrecorded: false,
            agent: None,
            watch: None,
            schedule: None,
            program: None,
        }))
    }
}

/// `--var name=value` as the settings that carry it to the run: `var.<name>=<value>`, which the
/// engine layers above every level of vars.
pub fn var_settings(vars: &[String]) -> Vec<String> {
    vars.iter().map(|var| format!("var.{var}")).collect()
}

/// The Ctrl-Cs a command hears, and whether it has heard one.
pub struct Stops {
    heard: UnboundedReceiver<()>,
    interrupted: bool,
}

/// A sender for [`ctrl_c`] and the [`Stops`] it feeds.
pub fn stops() -> (UnboundedSender<()>, Stops) {
    let (stop, heard) = unbounded_channel();
    (stop, Stops { heard, interrupted: false })
}

impl Stops {
    /// The next Ctrl-C, or `None` once no one sends any.
    pub async fn next(&mut self) -> Option<()> {
        let stop = self.heard.recv().await;
        self.interrupted |= stop.is_some();
        stop
    }

    /// Whether a Ctrl-C has been heard.
    pub const fn interrupted(&self) -> bool {
        self.interrupted
    }
}

/// Drops `runtime`, the one shutdown every command that runs the engine uses (D406). When the
/// command was `interrupted` (a Ctrl-C, or quitting the TUI while a run is in progress) it does
/// not wait for blocking tasks, so a read still in flight (a TLS file on a FIFO) cannot hold up
/// the exit; otherwise it waits for them, so nothing it began is cut short (D398).
pub fn close(runtime: Runtime, interrupted: bool) {
    if interrupted {
        runtime.shutdown_background();
    }
}

/// Sends one value on `stop` for each Ctrl-C, until no one listens.
pub async fn ctrl_c(stop: UnboundedSender<()>) {
    while tokio::signal::ctrl_c().await.is_ok() {
        if stop.send(()).is_err() {
            return;
        }
    }
}

/// Runs `request`; each value on `stops` (a Ctrl-C) interrupts the run.
pub async fn execute(engine: &Engine, request: &RunRequest, stops: &mut Stops) -> Result<RunReport, EngineError> {
    let (interrupter, interrupts) = vc_engine::interrupts();
    let run = engine.run(request, interrupts);
    tokio::pin!(run);
    loop {
        tokio::select! {
            report = &mut run => return report,
            Some(()) = stops.next() => interrupter.interrupt(),
        }
    }
}

/// Prints the run's notes, and ends with the run's exit code.
pub fn finished(report: &RunReport) -> Outcome {
    notes(report);
    Outcome::Exit(report.exit)
}

/// Prints the run's notices, and the seed of a failed run that generated data from it.
pub fn notes(report: &RunReport) {
    crate::notice::print(&report.notices);
    if report.exit == 1 && report.generated {
        eprintln!("seed {}: pass `--seed {}` to run with the same generated data", report.seed, report.seed);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::{close, stops};

    /// A runtime with one blocking task that has started and runs until `release` is set, or
    /// 10 seconds pass.
    fn holding(release: &Arc<AtomicBool>) -> tokio::runtime::Runtime {
        let runtime = tokio::runtime::Builder::new_multi_thread().build().unwrap();
        let (started, held) = (Arc::new(AtomicBool::new(false)), Arc::clone(release));
        let running = Arc::clone(&started);
        runtime.spawn_blocking(move || {
            running.store(true, Ordering::SeqCst);
            let begun = Instant::now();
            while !held.load(Ordering::SeqCst) && begun.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let begun = Instant::now();
        while !started.load(Ordering::SeqCst) && begun.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(1));
        }
        runtime
    }

    #[test]
    fn after_a_ctrl_c_the_runtime_lets_go_of_a_blocking_read() {
        let release = Arc::new(AtomicBool::new(false));
        let runtime = holding(&release);
        let (stop, mut stops) = stops();
        stop.send(()).unwrap();
        assert_eq!(runtime.block_on(stops.next()), Some(()));
        let begun = Instant::now();
        close(runtime, stops.interrupted());
        assert!(begun.elapsed() < Duration::from_secs(5), "closed after {:?}", begun.elapsed());
        release.store(true, Ordering::SeqCst);
    }

    #[test]
    fn without_a_ctrl_c_the_runtime_waits_for_its_blocking_tasks() {
        let release = Arc::new(AtomicBool::new(false));
        let runtime = holding(&release);
        let (stop, mut stops) = stops();
        drop(stop);
        assert_eq!(runtime.block_on(stops.next()), None, "no Ctrl-C once no one sends");
        let releaser = Arc::clone(&release);
        let later = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            releaser.store(true, Ordering::SeqCst);
        });
        let begun = Instant::now();
        close(runtime, stops.interrupted());
        assert!(begun.elapsed() >= Duration::from_millis(250), "closed after {:?}", begun.elapsed());
        later.join().unwrap();
    }
}
