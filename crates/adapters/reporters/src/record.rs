//! The run's record: history rows as each test finishes, and the [`RunSnapshot`] the report
//! formats render once the run ends.

use std::sync::Arc;

use vc_interfaces::{ExchangeRow, Row};
use vc_model::{
    ActionId, ActionOutcome, Event, Exchange, InstanceId, Names, OwnerKey, TagRollup, TestResult, TestStatus,
};

use crate::collect::{Collector, TestRecord};
use crate::conversation_view::ConversationView;
use crate::exchange::{self, Keeping};
use crate::filing::Filing;
use crate::summary_view::SummaryView;
use crate::teardown::Teardown;
use crate::view::{AbandonedView, ExchangeView, Gathered, RunFacts, TestView};
use crate::{Color, ReporterContext, RunSnapshot, encode, failure, rows, text};

/// Follows the event stream and keeps what the history and the report files need.
///
/// Exchanges are kept as they arrive, already redacted, with their bodies cut at
/// `history.maxBodySize`; `history.bodies` decides, once the test's status is known, whether its
/// bodies are kept at all, and with them its conversations' texts (D1367).
#[derive(Debug)]
pub struct Recorder {
    project: Option<String>,
    names: Names,
    teardown: Teardown,
    collector: Collector,
    keeping: Keeping,
    exchanges: Filing<ExchangeView>,
    conversed: Filing<ConversationView>,
    conversations: Vec<ConversationView>,
    tests: Vec<TestView>,
    summaries: Vec<SummaryView>,
}

impl Recorder {
    /// A recorder for the context's program and plan, keeping bodies as `history:` says.
    #[must_use]
    pub fn new(context: &ReporterContext) -> Self {
        let program = context.program();
        let history = program.config.history;
        let max_body = history.max_body();
        let names = Names::new(Arc::clone(&program), context.plan());
        Self {
            project: program.config.project.clone(),
            teardown: Teardown::new(context.plan(), &names),
            names,
            collector: Collector::new(context.clock()),
            keeping: Keeping { bodies: history.bodies, max_body },
            exchanges: Filing::default(),
            conversed: Filing::default(),
            conversations: Vec::new(),
            tests: Vec::new(),
            summaries: Vec::new(),
        }
    }

    /// Takes the next event and returns the history rows it completes: a finished test, or the
    /// exchanges of a lifecycle action.
    pub fn take(&mut self, event: &Event) -> Vec<Row> {
        if self.file(event) {
            return Vec::new();
        }
        self.collector.take(event);
        match event {
            Event::ActionFinished { action, owner, outcome } => self.settle(*action, *owner, outcome),
            Event::TestFinished { result } => self.finish_test(result),
            Event::SummaryFinished { summary } => {
                self.summaries.push(SummaryView::of(&self.names, summary));
                vec![Row::Test(rows::summary(&self.names, summary))]
            }
            _ => Vec::new(),
        }
    }

    /// The snapshot of the whole run, once it has ended as `run` says, with its rollup by tag.
    #[must_use]
    pub fn finish(self, run: RunFacts, by_tag: Vec<TagRollup>) -> RunSnapshot {
        let (names, collector) = (&self.names, &self.collector);
        let abandoned = collector.abandoned.iter().map(|(owner, action)| AbandonedView {
            action: names.action(*action),
            owner: encode::owner(names, *owner),
        });
        let profile_names = run.profiles.iter().filter_map(|id| Some((id.clone(), names.profile_name(id)?.to_owned())));
        let gathered = Gathered {
            project: self.project,
            profile_names: profile_names.collect(),
            files: collector.files.iter().map(|file| names.file(*file).to_owned()).collect(),
            lifecycle: collector.lifecycle.iter().map(|step| encode::step(names, step)).collect(),
            cleanups: collector.cleanups.iter().map(|cleanup| encode::cleanup(names, cleanup)).collect(),
            abandoned: abandoned.collect(),
            teardown_failures: self.teardown.failures(&collector.lifecycle),
            setup_failures: self.teardown.setup_failures(&collector.lifecycle),
            tests: self.tests,
            summaries: self.summaries,
            conversations: self.conversations,
            by_tag,
        };
        RunSnapshot::new(run, gathered)
    }

    /// Files an exchange or a conversation under its action; whether `event` was one.
    fn file(&mut self, event: &Event) -> bool {
        match event {
            Event::Exchanged { action, owner, exchange, asked } => {
                let view = exchange::view(exchange, self.keeping.max_body);
                let (action_name, api) = (self.names.action(*action), self.names.api_of(*action));
                let view = ExchangeView { action: action_name, api, asked: asked.clone(), ..view };
                self.exchanges.add((*owner, *action), view);
            }
            Event::Conversed { action, owner, transcript } => {
                self.conversed.add((*owner, *action), ConversationView::of(&self.names, (*owner, *action), transcript));
            }
            _ => return false,
        }
        true
    }

    /// Files an action's exchanges and conversations under its test, or returns its exchanges as
    /// rows of the run and keeps its conversations.
    fn settle(&mut self, action: ActionId, owner: OwnerKey, outcome: &ActionOutcome) -> Vec<Row> {
        let keep = self.keeping.bodies_of(outcome.failure().is_some());
        let conversations = self.conversed.settle((owner, action));
        self.conversations.extend(conversations.into_iter().map(|view| view.kept(keep)));
        let exchanges = self.exchanges.settle((owner, action));
        exchanges.into_iter().map(|view| Row::Exchange(rows::exchange(&kept(view, keep)))).collect()
    }

    fn finish_test(&mut self, result: &TestResult) -> Vec<Row> {
        let Some(record) = self.collector.tests.pop() else { return Vec::new() };
        let keep = self.keeping.bodies_of(!matches!(result.status, TestStatus::Passed | TestStatus::Skipped));
        let conversations = self.conversed.close(result.instance);
        self.conversations.extend(conversations.into_iter().map(|view| view.kept(keep)));
        let exchanges = self.exchanges.close(result.instance);
        let exchanges = exchanges.into_iter().map(|view| kept(view, keep)).collect();
        let view = test_view(&self.names, &record, exchanges);
        let row = rows::test(&self.names, &record, &view);
        self.tests.push(view);
        vec![Row::Test(row)]
    }
}

/// A load run's failed exchange as the history keeps it beside its error kind (D326): already
/// masked, named as the recorder names a test's, its bodies cut and kept as a failed test's are.
#[must_use]
pub fn failed_exchange(names: &Names, action: Option<ActionId>, exchange: &Exchange) -> ExchangeRow {
    history_exchange(names, (action, exchange), true)
}

/// An exchange as the history keeps it outside a test, an ad hoc call's (D542): already masked,
/// named as the recorder names a test's, its bodies cut and kept as a test's are when it
/// `failed` or passed.
#[must_use]
pub fn history_exchange(names: &Names, (action, exchange): (Option<ActionId>, &Exchange), failed: bool) -> ExchangeRow {
    let history = names.program().config.history;
    let keeping = Keeping { bodies: history.bodies, max_body: history.max_body() };
    let view = exchange::view(exchange, keeping.max_body);
    let action_name = action.map(|action| names.action(action)).unwrap_or_default();
    let view = ExchangeView { action: action_name, api: action.and_then(|action| names.api_of(action)), ..view };
    rows::exchange(&kept(view, keeping.bodies_of(failed)))
}

fn kept(view: ExchangeView, bodies: bool) -> ExchangeView {
    if bodies { view } else { exchange::without_bodies(view) }
}

fn test_view(names: &Names, record: &TestRecord, exchanges: Vec<ExchangeView>) -> TestView {
    let result = &record.result;
    let (example_row, repeat_index) = names.slot(result);
    let blocked = result.failure.as_ref().filter(|_| result.status == TestStatus::Blocked);
    let failed = matches!(result.status, TestStatus::Failed | TestStatus::Blocked);
    TestView {
        id: names.test(result.test).to_owned(),
        label: names.instance(result),
        name: names.test_name(result.test).map(str::to_owned),
        file: names.file_of(result.test),
        file_name: names.file_name_of(result.test).map(str::to_owned),
        status: result.status,
        instance: result.instance.map(InstanceId::index),
        example_row,
        repeat_index,
        attempts: result.attempts,
        start_ms: record.start.map(text::millis),
        stop_ms: record.start.map_or(0, |start| text::millis(start.saturating_add(record.duration()))),
        location: names.test_location(result.test),
        tags: names.tags(result.test),
        failure: result.failure.as_ref().map(|failed| encode::failure(names, failed)),
        blocked_by: blocked.and_then(|failed| failed.action).map(|action| names.action(action)),
        reason: result.reason.clone(),
        message: message(result),
        detail: if failed { failure::block(names, record, Color::Plain) } else { String::new() },
        steps: record.steps.iter().map(|step| encode::step(names, step)).collect(),
        exchanges,
    }
}

/// The failure that decided the status, or the skip reason.
fn message(result: &TestResult) -> Option<String> {
    match result.status {
        TestStatus::Skipped => result.reason.clone(),
        TestStatus::Passed => None,
        TestStatus::Failed | TestStatus::Blocked | TestStatus::Flaky | TestStatus::AllowedFailure => {
            result.failure.as_ref().map(|failure| failure.message.clone())
        }
    }
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
