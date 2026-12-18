use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use vc_interfaces::{Artifact, ReportError, Reporter, RunSummary};
use vc_model::{
    ActionId, ActionOutcome, CleanupRecord, Event, Names, OwnerKey, RunStatus, SummaryResult, SummaryStatus, TestId,
    TestStatus, one_line,
};

use crate::blocks::FileBlocks;
use crate::collect::{Collector, TestRecord};
use crate::judges::JudgeTally;
use crate::loop_view::{self, Part};
use crate::paraphrases::ParaphraseTally;
use crate::plugin_scores::PluginTally;
use crate::teardown::Teardown;
use crate::{Color, Destination, ReporterContext, failure, score_view, summary_block, text};

/// The width test names are padded to, so durations line up.
const NAME_WIDTH: usize = 60;

/// The `spec` console format: a plan line, one line per test as it finishes with a detailed
/// block under each failure, grouped by file under the file's `name` (D321), and a summary that
/// names any teardown block that failed (D279).
#[derive(Debug)]
pub struct SpecReporter {
    names: Names,
    teardown: Teardown,
    destination: Arc<dyn Destination>,
    color: Color,
    collector: Collector,
    headline: Option<String>,
    blocks: FileBlocks,
    summaries: Vec<SummaryResult>,
}

impl SpecReporter {
    /// A reporter printing to the context's destination.
    pub fn new(context: &ReporterContext) -> Self {
        let names = Names::new(context.program(), context.plan());
        Self {
            teardown: Teardown::new(context.plan(), &names),
            blocks: FileBlocks::new(names.program(), context.plan()),
            names,
            destination: context.destination(),
            color: context.color_mode(),
            collector: Collector::new(context.clock()),
            headline: context.first_line().map(str::to_owned),
            summaries: Vec::new(),
        }
    }

    fn print(&self, text: &str) -> Result<(), ReportError> {
        if text.is_empty() { Ok(()) } else { self.destination.print(text) }
    }

    /// A finished test's text placed in its file's block, which prints it now or later.
    fn placed(&mut self, test: TestId, shown: String) -> String {
        let Some(file) = self.names.program().tests.get(&test).map(|found| found.file) else { return shown };
        let heading =
            self.names.file_name_of(test).map(|name| format!("{}\n", self.paint(&one_line(name), Tone::Quiet)));
        self.blocks.test(file, heading.unwrap_or_default(), &shown)
    }

    fn shown(&self, event: &Event) -> String {
        match event {
            Event::RunStarted { files, instances } => {
                let counts = || format!("{} in {}", text::count(*instances, "test"), text::count(*files, "file"));
                format!("{}\n\n", text::sanitize(&self.headline.clone().unwrap_or_else(counts)))
            }
            Event::TestFinished { .. } => self.collector.tests.last().map(|r| self.test(r)).unwrap_or_default(),
            Event::ActionFinished { action, owner, outcome } if !matches!(owner, OwnerKey::Instance(_)) => {
                self.lifecycle(*action, *owner, outcome)
            }
            Event::CleanupFinished { cleanup } => self.cleanup(cleanup),
            Event::Warned { warning, .. } => {
                let head =
                    warning.code.as_deref().map_or_else(|| "warning".to_owned(), |code| format!("warning[{code}]"));
                let line = format!("{head}: {}", warning.message);
                format!("{} {}\n", self.paint("!", Tone::Warn), text::sanitize(&line))
            }
            Event::CleanupsAbandoned { owner, cleanups } => {
                let actions: Vec<String> = cleanups.iter().map(|action| self.names.action(*action)).collect();
                let line = format!("cleanups abandoned for {}: {}", self.names.owner(*owner), actions.join(", "));
                format!("{} {}\n", self.paint("!", Tone::Warn), text::sanitize(&line))
            }
            _ => String::new(),
        }
    }

    /// The test's line, its scores' line when it has any (D1208), an unknown score in the warning
    /// colour (D1247), each looped step's loop line (D1383), and its failure block when it failed
    /// (allowed or not) or was blocked.
    fn test(&self, record: &TestRecord) -> String {
        let result = &record.result;
        let (glyph, tone) = mark(result.status);
        let subject = format!("{}{}", self.names.titled(result), suffix(record));
        let time = if record.start.is_some() { text::duration(record.duration()) } else { String::new() };
        let subject = text::sanitize(&subject);
        let mut out = format!("{} {subject:<NAME_WIDTH$} {time:>6}", self.paint(glyph, tone)).trim_end().to_owned();
        out.push('\n');
        let scores = score_view::of_checks(record.steps.iter().flat_map(|step| &step.checks));
        let paint = |part: &str, unknown: bool| {
            self.paint(&text::sanitize(part), if unknown { Tone::Warn } else { Tone::Quiet })
        };
        if let Some(line) = score_view::line(&scores, paint) {
            let _ = writeln!(out, "  {line}");
        }
        let failed = matches!(result.status, TestStatus::Failed | TestStatus::Blocked | TestStatus::AllowedFailure);
        out.push_str(&self.looped(record, failed));
        if failed {
            out.push_str(&failure::block(&self.names, record, self.color));
        }
        out
    }

    /// Each looped step's loop line and, under a test that failed, its transcript (D1383).
    fn looped(&self, record: &TestRecord, rows: bool) -> String {
        let paint = |part: Part, text: &str| match part {
            Part::Quiet => self.paint(text, Tone::Quiet),
            Part::Failed => self.paint(text, Tone::Fail),
            Part::Plain => text.to_owned(),
        };
        let looped = record.steps.iter().filter_map(|step| Some((step.action, step.transcript.as_deref()?)));
        let block =
            |(action, transcript)| loop_view::block(&self.names.action(action), transcript, (rows, "  ", &paint));
        looped.map(block).collect()
    }

    /// A `beforeRun`, `beforeAll`, `afterAll` or `afterRun` action, shown only when it failed.
    fn lifecycle(&self, action: ActionId, owner: OwnerKey, outcome: &ActionOutcome) -> String {
        let Some(failed) = outcome.failure() else { return String::new() };
        let line = format!("{} ({}) failed", self.names.action(action), self.names.owner(owner));
        let detail = failure::failure(&self.names, failed, self.color);
        format!("{} {}\n{}", self.paint("✕", Tone::Fail), text::sanitize(&line), indent(&detail))
    }

    /// A cleanup, shown only when it failed.
    fn cleanup(&self, cleanup: &CleanupRecord) -> String {
        let Some(failed) = cleanup.outcome.failure() else { return String::new() };
        let action = self.names.action(cleanup.action);
        let owner = self.names.owner(cleanup.owner);
        let line = format!("error[V5107]: cleanup {action} ({owner}) failed: {}", failed.message);
        format!("{} {}\n", self.paint("!", Tone::Warn), text::sanitize(&line))
    }

    /// Each summary's block, in the order they came, once the run ends (D1339).
    fn summaries(&self) -> String {
        let block = |summary: &SummaryResult| {
            let (glyph, tone) = summary_mark(summary.status);
            format!("\n{}", summary_block::block(&self.names, summary, &self.paint(glyph, tone)))
        };
        text::sanitize(&self.summaries.iter().map(block).collect::<String>()).into_owned()
    }

    fn summary(&self, run: &RunSummary) -> String {
        let mut counts = run.totals.summary();
        if run.status == RunStatus::Cancelled {
            counts.push_str(" · cancelled");
        }
        let mut tail = vec![text::duration(run.duration)];
        tail.extend(profiles(&self.names, &run.profiles));
        let mut out = format!("\n{counts:<NAME_WIDTH$} {}\n", tail.join(" · "));
        if let Some(judges) = JudgeTally::of_collected(&self.collector).line() {
            let _ = writeln!(out, "{judges}");
        }
        if let Some(plugins) = PluginTally::of_collected(&self.collector).line() {
            let _ = writeln!(out, "{plugins}");
        }
        if let Some(paraphrases) = ParaphraseTally::of_collected(&self.collector).line() {
            let _ = writeln!(out, "{paraphrases}");
        }
        let setup = self.teardown.setup_failed(&self.collector.lifecycle);
        if !setup.is_empty() {
            let _ = writeln!(out, "setup failed: {}", setup.join(", "));
        }
        let teardown = self.teardown.failed(&self.collector.lifecycle);
        if !teardown.is_empty() {
            let _ = writeln!(out, "teardown failed: {}", teardown.join(", "));
        }
        if !run.artifacts.is_empty() {
            let _ = writeln!(out, "reports  {}", reports(&run.artifacts));
        }
        if run.totals.failures() > 0 {
            out.push_str("next     vc run --failed\n");
        }
        text::sanitize(&out).into_owned()
    }

    fn paint(&self, text: &str, tone: Tone) -> String {
        if self.color.is_on() { format!("\x1b[{}m{text}\x1b[0m", tone.ansi()) } else { text.to_owned() }
    }
}

#[async_trait]
impl Reporter for SpecReporter {
    async fn on_event(&mut self, event: &Event) -> Result<(), ReportError> {
        self.collector.take(event);
        if let Event::SummaryFinished { summary } = event {
            self.summaries.push(summary.as_ref().clone());
        }
        let shown = self.shown(event);
        let out = if let Event::TestFinished { result } = event { self.placed(result.test, shown) } else { shown };
        self.print(&out)
    }

    async fn finish(&mut self, run: &RunSummary) -> Result<Vec<Artifact>, ReportError> {
        let rest = self.blocks.rest();
        self.print(&format!("{rest}{}{}", self.summaries(), self.summary(run)))?;
        Ok(Vec::new())
    }
}

#[derive(Clone, Copy)]
enum Tone {
    Pass,
    Fail,
    Warn,
    Quiet,
}

impl Tone {
    const fn ansi(self) -> &'static str {
        match self {
            Self::Pass => "32",
            Self::Fail => "1;31",
            Self::Warn => "33",
            Self::Quiet => "2",
        }
    }
}

const fn mark(status: TestStatus) -> (&'static str, Tone) {
    match status {
        TestStatus::Passed => ("✓", Tone::Pass),
        TestStatus::Failed => ("✕", Tone::Fail),
        TestStatus::Blocked => ("⊘", Tone::Warn),
        TestStatus::Flaky => ("~", Tone::Warn),
        TestStatus::Skipped => ("-", Tone::Quiet),
        TestStatus::AllowedFailure => ("⚠", Tone::Warn),
    }
}

/// A summary's glyph: as a test's, `-` for a partial one.
const fn summary_mark(status: SummaryStatus) -> (&'static str, Tone) {
    match status {
        SummaryStatus::Passed => ("✓", Tone::Pass),
        SummaryStatus::Failed => ("✕", Tone::Fail),
        SummaryStatus::AllowedFailure => ("⚠", Tone::Warn),
        SummaryStatus::Partial => ("-", Tone::Quiet),
    }
}

/// What follows the name: ` blocked`, ` flaky (2 attempts)`, ` (3 attempts)` for a retried
/// failure, ` skipped: rewrite pending`.
fn suffix(record: &TestRecord) -> String {
    let result = &record.result;
    let attempts = || text::count(usize::try_from(result.attempts).unwrap_or(0), "attempt");
    match result.status {
        TestStatus::Failed if result.attempts > 1 => format!(" ({})", attempts()),
        TestStatus::Passed | TestStatus::Failed => String::new(),
        TestStatus::Blocked => " blocked".to_owned(),
        TestStatus::Flaky => format!(" flaky ({})", attempts()),
        TestStatus::Skipped => {
            result.reason.as_ref().map_or_else(|| " skipped".to_owned(), |r| format!(" skipped: {r}"))
        }
        TestStatus::AllowedFailure => {
            result.reason.as_ref().map_or_else(|| " allowed to fail".to_owned(), |r| format!(" allowed to fail: {r}"))
        }
    }
}

/// `profile dev`, `profiles staging "Staging (us-east)", eu` with each profile's `name`, or
/// nothing.
fn profiles(names: &Names, profiles: &[String]) -> Option<String> {
    let shown: Vec<String> = profiles
        .iter()
        .map(|id| names.profile_name(id).map_or_else(|| id.clone(), |name| format!("{id} \"{name}\"")))
        .collect();
    match shown.as_slice() {
        [] => None,
        [one] => Some(format!("profile {one}")),
        many => Some(format!("profiles {}", many.join(", "))),
    }
}

/// `out/{ctrf.json,junit.xml}` when the files share a folder, else every path.
fn reports(artifacts: &[Artifact]) -> String {
    let paths: Vec<&Path> = artifacts.iter().map(|a| a.path.as_path()).collect();
    let parent = paths.first().and_then(|p| p.parent()).filter(|dir| paths.iter().all(|p| p.parent() == Some(*dir)));
    let names: Option<Vec<String>> =
        paths.iter().map(|p| p.file_name().map(|name| name.to_string_lossy().into_owned())).collect();
    match (parent, names) {
        (Some(dir), Some(names)) if names.len() > 1 => format!("{}/{{{}}}", dir.display(), names.join(",")),
        _ => paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "),
    }
}

fn indent(block: &str) -> String {
    block.lines().fold(String::new(), |mut out, line| {
        let _ = writeln!(out, "  {line}");
        out
    })
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
