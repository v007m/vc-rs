//! `JUnit` XML for CI dashboards: one `<testsuites>` named for the project, one `<testsuite>` per
//! test file, one `<testcase>` per instance. Each suite's `<properties>` hold the run's `seed`
//! (D131), the file's `name` and `vc.tag.<tag>.failed` for each tag of a rollup namespace on its
//! tests (D1498); a case's hold its test's `name` and its scores (D1208). Each failed teardown block is
//! one `<system-err>` on `<testsuites>`, and changes no count (D304). A summarised test adds a case
//! `<id> › summary`, its statistics as `summary.<cell>.<label>.<reducer>` properties (D1326). A
//! looped step adds `vc.loop.<step>.turns|tools|stopped|cost` properties and its transcript in the
//! case's `<system-out>` (D1368).

use std::fmt::Write as _;

use vc_interfaces::{Artifact, ReportError};
use vc_model::{SummaryStatus, TaggedRun, TestStatus, Totals, stat_value};

use crate::conversation_view::ConversationView;
use crate::loop_view::{self, Part};
use crate::score_view;
use crate::summary_view::SummaryView;
use crate::teardown::TeardownView;
use crate::view::TestView;
use crate::{Destination, Format, RunSnapshot, text, xml};

/// The file the format writes.
const FILE: &str = "junit.xml";

/// Writes `junit.xml`.
#[derive(Clone, Copy, Debug)]
pub struct JunitFormat;

impl Format for JunitFormat {
    fn render(&self, snapshot: &RunSnapshot, destination: &dyn Destination) -> Result<Vec<Artifact>, ReportError> {
        let path = destination.save(FILE, document(snapshot).as_bytes())?;
        Ok(vec![Artifact::new("junit", path)])
    }
}

/// One file's suite: its instances and its tests' summaries, and the run's conversations.
struct Suite<'a> {
    file: &'a str,
    tests: Vec<&'a TestView>,
    summaries: Vec<&'a SummaryView>,
    conversations: &'a [ConversationView],
}

impl<'a> Suite<'a> {
    const fn empty(file: &'a str, conversations: &'a [ConversationView]) -> Self {
        Self { file, tests: Vec::new(), summaries: Vec::new(), conversations }
    }
}

fn document(snapshot: &RunSnapshot) -> String {
    let run = &snapshot.run;
    let namespaces: Vec<String> = snapshot.by_tag().iter().map(|rollup| rollup.namespace.clone()).collect();
    let suites: String = suites(snapshot).iter().map(|found| suite(found, (run.seed, &namespaces))).collect();
    let totals = with_summaries(run.totals, snapshot.summaries.iter());
    let head = xml::open("testsuites", &counts(snapshot.project(), totals, run.duration_ms));
    let lifecycle = snapshot.setup_failures.iter().chain(&snapshot.teardown_failures);
    let teardown: String = lifecycle.map(teardown_failure).collect();
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{head}\n{suites}{teardown}</testsuites>\n")
}

/// `<system-err>afterAll in users.crud failed: expected 204, got 500</system-err>`.
fn teardown_failure(failed: &TeardownView) -> String {
    let text = format!("{} failed: {}", failed.label(), failed.message);
    format!("  {}\n", xml::element("system-err", &[], Some(&text)))
}

/// The tests by file: files in the order they started, then any file only a test names; each
/// summary in its test's file.
fn suites(snapshot: &RunSnapshot) -> Vec<Suite<'_>> {
    let conversations = snapshot.conversations.as_slice();
    let mut suites: Vec<Suite<'_>> = snapshot.files.iter().map(|file| Suite::empty(file, conversations)).collect();
    for view in &snapshot.tests {
        let at = place(&mut suites, &view.file);
        suites.get_mut(at).into_iter().for_each(|found| found.tests.push(view));
    }
    for view in &snapshot.summaries {
        let at = place(&mut suites, &view.file);
        suites.get_mut(at).into_iter().for_each(|found| found.summaries.push(view));
    }
    suites
}

/// Where `file`'s suite is, adding it when no test of it ran.
fn place<'a>(suites: &mut Vec<Suite<'a>>, file: &'a str) -> usize {
    suites.iter().position(|found| found.file == file).unwrap_or_else(|| {
        let conversations = suites.first().map_or(&[][..], |first| first.conversations);
        suites.push(Suite::empty(file, conversations));
        suites.len() - 1
    })
}

fn suite(found: &Suite<'_>, (seed, namespaces): (Option<u64>, &[String])) -> String {
    let mut totals = Totals::default();
    let mut time = 0_u64;
    for view in &found.tests {
        totals.add(view.status);
        time = time.saturating_add(view.duration_ms());
    }
    let totals = with_summaries(totals, found.summaries.iter().copied());
    let name = found.tests.iter().find_map(|view| view.file_name.clone());
    let mut shown =
        vec![seed.map(|seed| ("seed".to_owned(), seed.to_string())), name.map(|name| ("name".to_owned(), name))];
    shown.extend(tag_properties(&found.tests, namespaces));
    let mut body = properties(&shown, "    ");
    body.extend(found.tests.iter().map(|view| case(found.file, view, found.conversations)));
    body.extend(found.summaries.iter().map(|view| summary_case(found.file, view)));
    format!("  {}\n{body}  </testsuite>\n", xml::open("testsuite", &counts(found.file, totals, time)))
}

/// `vc.tag.<tag>.failed`: the failed instances in the suite of each tag on its tests that is in
/// one of `namespaces`, the run's rollup namespaces (D1452, D1498).
fn tag_properties(tests: &[&TestView], namespaces: &[String]) -> Vec<Option<(String, String)>> {
    let mut tagged = TaggedRun::default();
    for view in tests {
        tagged.instance(&view.id, view.tags.iter().cloned(), view.status);
    }
    let rollups = tagged.rollups(namespaces);
    let rows = rollups.iter().flat_map(|rollup| &rollup.rows);
    rows.map(|row| Some((format!("vc.tag.{}.failed", row.tag), row.totals.failed.to_string()))).collect()
}

/// `totals` with each of `summaries` counted as a case: failed, passed, or skipped when partial
/// or allowed to fail.
fn with_summaries<'a>(mut totals: Totals, summaries: impl Iterator<Item = &'a SummaryView>) -> Totals {
    for view in summaries {
        totals.add(match view.status {
            SummaryStatus::Passed => TestStatus::Passed,
            SummaryStatus::Failed => TestStatus::Failed,
            SummaryStatus::Partial => TestStatus::Skipped,
            SummaryStatus::AllowedFailure => TestStatus::AllowedFailure,
        });
    }
    totals
}

/// A summary's case (D1326): its statistics as properties, its failure as the first failing
/// gate's.
fn summary_case(file: &str, view: &SummaryView) -> String {
    let mut attrs = vec![("name", view.label.clone()), ("classname", file.to_owned()), ("time", xml::seconds(0))];
    if let Some(at) = &view.location {
        attrs.extend([("file", at.path.clone()), ("line", at.line.to_string())]);
    }
    let mut body = properties(&summary_properties(view), "      ");
    body.push_str(&summary_outcome(view));
    format!("    {}\n{body}    </testcase>\n", xml::open("testcase", &attrs))
}

/// `summary.<cell>.<label>.<reducer>` = `0.93 [0.85, 0.97]` for each statistic, the cell left
/// out without a matrix.
fn summary_properties(view: &SummaryView) -> Vec<Option<(String, String)>> {
    let mut pairs = Vec::new();
    for cell in &view.cells {
        let cell_key = if cell.label.is_empty() { String::new() } else { format!("{}.", cell.label) };
        for entry in &cell.entries {
            let stats = entry.stats.iter();
            pairs.extend(stats.map(|stat| {
                Some((format!("summary.{cell_key}{}.{}", entry.label, stat.reducer.key()), stat_value(stat)))
            }));
        }
    }
    pairs
}

fn summary_outcome(view: &SummaryView) -> String {
    let message = view.message().unwrap_or_default().to_owned();
    let code = view.failure.as_ref().and_then(|failed| failed.code.clone()).unwrap_or_default();
    let element = match view.status {
        SummaryStatus::Passed => return String::new(),
        SummaryStatus::Failed => {
            xml::element("failure", &[("message", message.clone()), ("type", code)], Some(&message))
        }
        SummaryStatus::Partial => xml::element("skipped", &[("message", format!("partial: {message}"))], None),
        SummaryStatus::AllowedFailure => {
            xml::element("skipped", &[("message", format!("allowed to fail: {message}"))], None)
        }
    };
    format!("      {element}\n")
}

/// A `<properties>` block of the pairs given, at `indent`; empty when none is.
fn properties(pairs: &[Option<(String, String)>], indent: &str) -> String {
    let lines = pairs.iter().flatten().fold(String::new(), |mut lines, (name, value)| {
        let property = xml::element("property", &[("name", name.clone()), ("value", value.clone())], None);
        let _ = writeln!(lines, "{indent}  {property}");
        lines
    });
    if lines.is_empty() { lines } else { format!("{indent}<properties>\n{lines}{indent}</properties>\n") }
}

fn case(file: &str, view: &TestView, conversations: &[ConversationView]) -> String {
    let mut attrs =
        vec![("name", view.label.clone()), ("classname", file.to_owned()), ("time", xml::seconds(view.duration_ms()))];
    if let Some(at) = &view.location {
        attrs.extend([("file", at.path.clone()), ("line", at.line.to_string())]);
    }
    let looped = ConversationView::of_instance(conversations, view.instance);
    let mut pairs = case_properties(view);
    pairs.extend(looped.iter().flat_map(|found| loop_properties(found)));
    let mut body = properties(&pairs, "      ");
    body.push_str(&outcome(view, &transcripts(&looped)));
    if body.is_empty() {
        return format!("    {}\n", xml::element("testcase", &attrs, None));
    }
    format!("    {}\n{body}    </testcase>\n", xml::open("testcase", &attrs))
}

/// The test's `name`, then each score's value, verdict, scorer and reason under
/// `score.<label>` (D1208), with a model score's model, rubric hash and whether it was cached
/// (D1248), the last attempt's.
fn case_properties(view: &TestView) -> Vec<Option<(String, String)>> {
    let scored =
        view.checks().filter_map(|check| Some((score_view::label(&check.key).to_owned(), check.score.clone()?)));
    let latest = score_view::latest(scored);
    let name = view.name.clone().map(|name| ("name".to_owned(), name));
    std::iter::once(name).chain(latest.iter().flat_map(|(label, score)| score.properties(label)).map(Some)).collect()
}

/// `vc.loop.<step>.turns`, `.tools`, `.stopped` and, when priced, `.cost` (D1368).
fn loop_properties(found: &ConversationView) -> Vec<Option<(String, String)>> {
    let (key, transcript) = (format!("vc.loop.{}", found.action), &found.transcript);
    let cost = transcript.cost.as_ref().map(|cost| (format!("{key}.cost"), cost.to_string()));
    vec![
        Some((format!("{key}.turns"), transcript.turns.len().to_string())),
        Some((format!("{key}.tools"), transcript.tool_calls().to_string())),
        Some((format!("{key}.stopped"), transcript.stopped.key().to_owned())),
        cost,
    ]
}

/// Each conversation's loop line and rows, as the console shows a failed test's; empty with none.
fn transcripts(looped: &[&ConversationView]) -> String {
    let plain = |_: Part, text: &str| text.to_owned();
    looped.iter().map(|found| loop_view::block(&found.action, &found.transcript, (true, "", &plain))).collect()
}

/// The case's outcome, then `out` (its transcripts) as its `<system-out>`; a flaky case's one
/// `<system-out>` holds both.
fn outcome(view: &TestView, out: &str) -> String {
    let own = out.is_empty() || view.status == TestStatus::Flaky;
    let system_out =
        if own { String::new() } else { format!("      {}\n", xml::element("system-out", &[], Some(out))) };
    format!("{}{system_out}", verdict(view, out))
}

fn verdict(view: &TestView, out: &str) -> String {
    let message = view.failure.as_ref().map(|failed| failed.message.clone()).unwrap_or_default();
    let code = view.failure.as_ref().and_then(|failed| failed.code.clone()).unwrap_or_default();
    let element = match view.status {
        TestStatus::Passed => return String::new(),
        TestStatus::Failed => xml::element("failure", &[("message", message), ("type", code)], Some(&view.detail)),
        TestStatus::Blocked => xml::element("error", &[("message", message), ("type", code)], Some(&view.detail)),
        TestStatus::Skipped => xml::element("skipped", &[("message", view.reason.clone().unwrap_or_default())], None),
        TestStatus::Flaky => {
            let text = format!("{}\n{out}", flaky(view, &message));
            xml::element("system-out", &[], Some(text.trim_end()))
        }
        TestStatus::AllowedFailure => {
            xml::element("skipped", &[("message", allowed(view, &message))], Some(&view.detail))
        }
    };
    format!("      {element}\n")
}

/// `allowed to fail (reason): message`, a skipped case with its failure (D248).
fn allowed(view: &TestView, message: &str) -> String {
    let reason = view.reason.as_ref().map(|reason| format!(" ({reason})")).unwrap_or_default();
    format!("allowed to fail{reason}: {message}")
}

fn flaky(view: &TestView, message: &str) -> String {
    let attempts = text::count(usize::try_from(view.attempts).unwrap_or(0), "attempt");
    if message.is_empty() {
        format!("flaky: passed after {attempts}")
    } else {
        format!("flaky: passed after {attempts}; the failed attempt: {message}")
    }
}

fn counts(name: &str, totals: Totals, millis: u64) -> Vec<(&'static str, String)> {
    vec![
        ("name", name.to_owned()),
        ("tests", totals.total().to_string()),
        ("failures", totals.failed.to_string()),
        ("errors", totals.blocked.to_string()),
        ("skipped", (totals.skipped + totals.allowed_failures).to_string()),
        ("time", xml::seconds(millis)),
    ]
}

#[cfg(test)]
#[path = "junit_tests.rs"]
mod tests;
