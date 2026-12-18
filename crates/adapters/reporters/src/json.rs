use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use vc_interfaces::{Artifact, ReportError, Reporter, RunSummary};
use vc_model::{ActionId, Event, InstanceId, Names, OwnerKey, SummaryStatus, TestResult, TestStatus};

use crate::collect::Collector;
use crate::failure::BLOCKED;
use crate::judges::JudgeTally;
use crate::paraphrases::{self, ParaphraseTally};
use crate::plugin_scores::PluginTally;
use crate::summary_view::{self, SummaryView};
use crate::teardown::Teardown;
use crate::{Destination, ReporterContext, encode, text};

/// The `json` console format: one JSON object per event and line, for tools (NDJSON). Tests
/// carry their label, duration and failure; the last line is the run's summary, with the
/// teardown blocks that failed (D304).
#[derive(Debug)]
pub struct JsonReporter {
    names: Names,
    teardown: Teardown,
    destination: Arc<dyn Destination>,
    collector: Collector,
    summaries: Vec<SummaryStatus>,
}

impl JsonReporter {
    /// A reporter printing to the context's destination.
    pub fn new(context: &ReporterContext) -> Self {
        let names = Names::new(context.program(), context.plan());
        let teardown = Teardown::new(context.plan(), &names);
        let (destination, collector) = (context.destination(), Collector::new(context.clock()));
        Self { names, teardown, destination, collector, summaries: Vec::new() }
    }

    fn line(&self, value: &Value) -> Result<(), ReportError> {
        self.destination.print(&format!("{value}\n"))
    }

    /// The `summary` line for `run`, with this reporter's names, and the run's `judges` when it
    /// had a model score (D1294) and `pluginScores` when it had a plugin score (D1412).
    #[must_use]
    pub fn summary(&self, run: &RunSummary) -> Value {
        let failures = self.teardown.failures(&self.collector.lifecycle);
        let setup = self.teardown.setup_failures(&self.collector.lifecycle);
        let summaries = summary_view::counts(&self.summaries);
        let mut more = json!({"teardownFailures": failures, "setupFailures": setup, "summaries": summaries});
        let totals = [
            ("judges", JudgeTally::of_collected(&self.collector).to_json()),
            ("pluginScores", PluginTally::of_collected(&self.collector).to_json()),
            ("paraphrases", ParaphraseTally::of_collected(&self.collector).to_json()),
            ("byTag", (!run.by_tag.is_empty()).then(|| json!(run.by_tag))),
        ];
        if let Some(more) = more.as_object_mut() {
            more.extend(totals.into_iter().filter_map(|(key, totals)| Some((key.to_owned(), totals?))));
        }
        with(summary(&self.names, run), more)
    }

    /// `event` as its line, after the collector has seen it (a `testFinished` line reads the
    /// test it collected).
    pub fn event(&mut self, event: &Event) -> Value {
        self.collector.take(event);
        if let Event::SummaryFinished { summary } = event {
            self.summaries.push(summary.status);
        }
        self.encode(event)
    }

    fn encode(&self, event: &Event) -> Value {
        let names = &self.names;
        let (kind, fields) = match event {
            Event::RunStarted { files, instances } => ("runStarted", json!({"files": files, "instances": instances})),
            Event::FileStarted { file } => ("fileStarted", json!({"file": names.file(*file)})),
            Event::FileFinished { file, totals } => {
                ("fileFinished", json!({"file": names.file(*file), "totals": encode::totals(*totals)}))
            }
            Event::CleanupFinished { cleanup } => {
                ("cleanupFinished", json!({"cleanup": encode::cleanup(names, cleanup)}))
            }
            Event::CleanupsAbandoned { owner, cleanups } => {
                let cleanups: Vec<String> = cleanups.iter().map(|action| names.action(*action)).collect();
                ("cleanupsAbandoned", json!({"owner": encode::owner(names, *owner), "cleanups": cleanups}))
            }
            Event::TestFinished { .. } => ("testFinished", self.test()),
            Event::SummaryFinished { summary } => {
                ("summaryFinished", serde_json::to_value(SummaryView::of(names, summary)).unwrap_or_default())
            }
            Event::RunFinished { status, totals } => {
                ("runFinished", json!({"status": encode::run_status(*status), "totals": encode::totals(*totals)}))
            }
            tick @ Event::LoadTick { .. } => ("loadTick", encode::tick(tick)),
            acted => self.acted(acted),
        };
        with(json!({"event": kind}), fields)
    }

    /// An event about one action: its kind and fields, the action and its owner first.
    fn acted(&self, event: &Event) -> (&'static str, Value) {
        let names = &self.names;
        let (kind, action, owner, fields) = match event {
            Event::ActionStarted { action, owner } => ("actionStarted", action, owner, json!({})),
            Event::ActionFinished { action, owner, outcome } => {
                let (status, failure) = encode::outcome(names, outcome);
                ("actionFinished", action, owner, json!({"status": status, "failure": failure}))
            }
            Event::Exchanged { action, owner, exchange, asked } => {
                let mut fields = encode::exchange(exchange);
                if !asked.is_empty() {
                    fields["asked"] = paraphrases::asked_json(asked);
                }
                ("exchanged", action, owner, fields)
            }
            Event::Conversed { action, owner, transcript } => {
                let transcript = serde_json::to_value(transcript).unwrap_or_default();
                ("conversed", action, owner, json!({"transcript": transcript}))
            }
            Event::CheckEvaluated { action, owner, check } => {
                ("checkEvaluated", action, owner, json!({"check": encode::check(names, check)}))
            }
            Event::Warned { action, owner, warning } => {
                ("warned", action, owner, json!({"warning": encode::failure(names, warning)}))
            }
            _ => return ("unknown", json!({})),
        };
        (kind, with(self.action(*action, *owner), fields))
    }

    fn action(&self, action: ActionId, owner: OwnerKey) -> Value {
        json!({"action": self.names.action(action), "owner": encode::owner(&self.names, owner)})
    }

    /// The test the collector just finished.
    fn test(&self) -> Value {
        let Some(record) = self.collector.tests.last() else { return json!({}) };
        let result = &record.result;
        let blocked =
            self.blocked_by(result).map_or_else(|| json!({}), |action| json!({"code": BLOCKED, "blockedBy": action}));
        with(
            json!({
                "test": self.names.test(result.test),
                "instance": result.instance.map(InstanceId::index),
                "label": self.names.instance(result),
                "name": self.names.test_name(result.test),
                "status": text::status(result.status),
                "attempts": result.attempts,
                "durationMs": text::millis(record.duration()),
                "failure": result.failure.as_ref().map(|failure| encode::failure(&self.names, failure)),
                "reason": result.reason,
            }),
            blocked,
        )
    }

    /// The action a blocked test waited for.
    fn blocked_by(&self, result: &TestResult) -> Option<String> {
        let action = result.failure.as_ref().and_then(|failure| failure.action);
        action.filter(|_| result.status == TestStatus::Blocked).map(|action| self.names.action(action))
    }
}

#[async_trait]
impl Reporter for JsonReporter {
    async fn on_event(&mut self, event: &Event) -> Result<(), ReportError> {
        let line = self.event(event);
        self.line(&line)
    }

    async fn finish(&mut self, run: &RunSummary) -> Result<Vec<Artifact>, ReportError> {
        self.line(&self.summary(run))?;
        Ok(Vec::new())
    }
}

/// The `runRefused` line of a run the project's errors stopped: `check` is the `vc check --json`
/// report of the project, as text, and the line is one line of it.
#[must_use]
pub fn run_refused(check: &str) -> String {
    let check = serde_json::from_str::<Value>(check).unwrap_or(Value::Null);
    json!({"event": "runRefused", "check": check}).to_string()
}

/// The `summary` line: how the run ended, its totals, its profiles with the `name` of each that
/// gives one, and the files its reporters wrote.
pub fn summary(names: &Names, run: &RunSummary) -> Value {
    let artifacts: Vec<Value> = run.artifacts.iter().map(|a| json!({"reporter": a.reporter, "path": a.path})).collect();
    json!({
        "event": "summary",
        "status": encode::run_status(run.status),
        "totals": encode::totals(run.totals),
        "startedMs": run.started_ms,
        "durationMs": text::millis(run.duration),
        "profiles": run.profiles,
        "profileNames": profile_names(names, &run.profiles),
        "artifacts": artifacts,
    })
}

/// The `name` of each of `profiles` that gives one, by its ID.
pub fn profile_names(names: &Names, profiles: &[String]) -> Map<String, Value> {
    let pair = |id: &String| names.profile_name(id).map(|name| (id.clone(), name.into()));
    profiles.iter().filter_map(pair).collect()
}

/// `base` with the keys of `more` added.
fn with(mut base: Value, more: Value) -> Value {
    if let (Value::Object(base), Value::Object(more)) = (&mut base, more) {
        base.extend(more);
    }
    base
}

#[cfg(test)]
#[path = "json_tests.rs"]
mod tests;
