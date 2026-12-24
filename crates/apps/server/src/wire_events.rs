//! The run feed in its wire form (C6c): each event of a run as the `RunEvent` the web UI's run
//! view reads, labelled by the run's [`Names`]. The engine masks every event with the run's
//! redactor before the feed carries it; nothing here adds a value the run did not send.
//!
//! Sequence numbers: an event keeps the run's own; `RunPlanned` shares `RunStarted`'s, since the
//! plan is part of the start. The run numbers its events 1, 2, 3, … with no gaps, and the feed
//! drops them in order, so the events a `Missed` counts are the ones right after the last one
//! seen: `Missed` takes the number of the last of them, standing in for the gap, so a client that
//! resumes after it continues where the run is. The report takes the number after the highest
//! one the run produced. Neither ever shares an event's number.
//!
//! A finished test carries the duration the executor timed it at.

use vc_contracts::engine::v1 as wire;
use vc_contracts::engine::v1::owner;
use vc_contracts::engine::v1::run_event::Kind;
use vc_contracts::results::v1 as results;
use vc_contracts::{count, millis};
use vc_engine::{
    ActionId, CleanupRecord, Event, Failure, HostStats, InstanceId, Names, OwnerKey, Planned, RunFeed, RunReport,
    RunStatus, Sequenced, Totals, Transcript, action_call,
};

use crate::wire_results;

/// The run feed in wire form: the names that label its events, the highest number the run
/// produced so far, sent or missed, and when the run started.
#[derive(Default)]
pub struct WireFeed {
    /// The run's names, once the feed has started.
    names: Option<Names>,
    /// The sequence number of the last event sent or missed.
    seq: u64,
    /// When the run started, by the engine's clock, in milliseconds since the Unix epoch.
    started_ms: u64,
}

impl WireFeed {
    /// The feed of a run started at `started_ms`, by the engine's clock (D228), which capture
    /// mode steps (#187).
    pub fn starting_at(started_ms: u64) -> Self {
        Self { started_ms, ..Self::default() }
    }

    /// The events to send for `item`, in order; none for the names that start the feed.
    pub fn events(&mut self, item: RunFeed) -> Vec<wire::RunEvent> {
        match item {
            RunFeed::Started(names) => {
                self.names = Some(names);
                Vec::new()
            }
            RunFeed::Event(sequenced) => self.event(sequenced),
            RunFeed::Missed { count } => vec![at(self.past(count), Kind::Missed(wire::Missed { count }))],
            RunFeed::Done(report) => {
                let report = run_report(self.names.as_ref(), report);
                vec![at(self.past(1), Kind::Report(report))]
            }
            _ => Vec::new(),
        }
    }

    /// `sequenced` in wire form; `RunStarted` is followed by `RunPlanned`.
    fn event(&mut self, sequenced: Sequenced) -> Vec<wire::RunEvent> {
        let Sequenced { seq, event } = sequenced;
        self.seq = seq;
        let Some(names) = &self.names else { return Vec::new() };
        let started = matches!(event, Event::RunStarted { .. });
        let mut events = vec![wire::RunEvent { seq, kind: Some(kind(names, event, self.started_ms)) }];
        if started {
            events.push(at(seq, Kind::RunPlanned(run_planned(names))));
        }
        events
    }

    /// The number `count` past the highest one so far, which becomes the highest.
    const fn past(&mut self, count: u64) -> u64 {
        self.seq = self.seq.saturating_add(count);
        self.seq
    }
}

/// An action's reference and its owner, as every action event carries them.
struct Scope {
    /// The action.
    action: Option<wire::ActionRef>,
    /// What it ran for.
    owner: Option<wire::Owner>,
}

/// One event of the run in wire form; a run that starts says it started at `started_ms`.
fn kind(names: &Names, event: Event, started_ms: u64) -> Kind {
    match event {
        Event::RunStarted { files, instances } => Kind::RunStarted(run_started(files, instances, started_ms)),
        Event::FileStarted { file } => Kind::FileStarted(wire::FileStarted { file: names.file(file).to_owned() }),
        Event::FileFinished { file, totals: sum } => {
            Kind::FileFinished(wire::FileFinished { file: names.file(file).to_owned(), totals: Some(sum.into()) })
        }
        Event::ActionStarted { action, owner } => Kind::ActionStarted(started(scope(names, action, owner))),
        Event::ActionFinished { action, owner, outcome } => {
            Kind::ActionFinished(finished(names, scope(names, action, owner), outcome.failure()))
        }
        Event::Exchanged { action, owner, exchange, asked } => {
            let sent = wire_results::exchange(names, action, &exchange);
            let sent = results::Exchange { asked: asked.iter().map(Into::into).collect(), ..sent };
            Kind::Exchanged(exchanged(scope(names, action, owner), sent))
        }
        Event::CheckEvaluated { action, owner, check } => {
            Kind::CheckEvaluated(evaluated(scope(names, action, owner), wire_results::check(names, &check)))
        }
        Event::Warned { action, owner, warning } => {
            Kind::Warned(warned(scope(names, action, owner), wire_results::failure(names, &warning)))
        }
        Event::CleanupFinished { cleanup } => Kind::CleanupFinished(cleanup_finished(names, &cleanup)),
        Event::CleanupsAbandoned { owner, cleanups } => Kind::CleanupsAbandoned(abandoned(names, owner, &cleanups)),
        Event::TestFinished { result } => Kind::TestFinished(wire::TestFinished {
            test: Some(wire_results::test(names, &result)),
            instance: result.instance.map(InstanceId::index),
        }),
        Event::RunFinished { status, totals: sum } => Kind::RunFinished(run_finished(status, sum)),
        tick @ Event::LoadTick { .. } => Kind::LoadTick(load_tick(tick)),
        Event::SummaryFinished { summary } => {
            Kind::SummaryFinished(wire::SummaryFinished { summary: Some(wire_results::summary(names, &summary)) })
        }
        Event::Conversed { action, owner, transcript } => {
            Kind::Conversed(conversed(names, scope(names, action, owner), &transcript))
        }
    }
}

/// A load run's closed second on the wire, its latencies in ms; any other event is empty.
pub fn load_tick(event: Event) -> wire::LoadTick {
    let Event::LoadTick { second, users, rps, p50, p90, p95, p99, errors, breaching, host } = event else {
        return wire::LoadTick::default();
    };
    let (p50_ms, p90_ms, p95_ms, p99_ms) = (millis(p50), millis(p90), millis(p95), millis(p99));
    let host = Some(host_stats(host));
    wire::LoadTick { second, users, rps, p50_ms, p90_ms, p95_ms, p99_ms, errors, breaching, host }
}

/// The generator's own use of the machine on the wire (D676, D677).
const fn host_stats(host: HostStats) -> wire::HostStats {
    let HostStats { cpu_percent, memory_bytes, connections, late, .. } = host;
    wire::HostStats { cpu_percent, memory_bytes, connections, late_iterations: late }
}

/// `kind` under `seq`.
const fn at(seq: u64, kind: Kind) -> wire::RunEvent {
    wire::RunEvent { seq, kind: Some(kind) }
}

/// The run started at `started_ms`, by the engine's clock (D228); its number in the history is
/// not known yet.
fn run_started(files: usize, instances: usize, started_ms: u64) -> wire::RunStarted {
    wire::RunStarted { files: count(files), instances: count(instances), run: None, started_ms }
}

/// The instances the run will run, in plan order.
fn run_planned(names: &Names) -> wire::RunPlanned {
    wire::RunPlanned { instances: planned_instances(names) }
}

/// The instances a plan runs, in plan order, labelled as the run's events label them.
pub fn planned_instances(names: &Names) -> Vec<wire::PlannedInstance> {
    let instance = |planned: &Planned| wire::PlannedInstance {
        instance: planned.instance.index(),
        test: names.test(planned.test).to_owned(),
        label: names.label(planned.test, Some(planned.instance)),
        example_row: planned.example_row,
        repeat_index: planned.repeat_index,
        cell: planned.cell,
    };
    names.planned().iter().map(instance).collect()
}

/// `action` and `owner` as an action event carries them.
fn scope(names: &Names, action: ActionId, owner: OwnerKey) -> Scope {
    Scope { action: Some(action_ref(names, action)), owner: Some(owner_of(names, owner)) }
}

/// `action` with its label and, when it calls an api, the api with its method and path.
fn action_ref(names: &Names, action: ActionId) -> wire::ActionRef {
    let (method, path) = action_call(names, action).map(|call| (call.method, call.path)).unzip();
    wire::ActionRef { index: action.index(), label: names.action(action), api: names.api_of(action), method, path }
}

/// `owner` with its label.
fn owner_of(names: &Names, owner: OwnerKey) -> wire::Owner {
    let kind = match owner {
        OwnerKey::Run => owner::Kind::Run(wire::RunScope {}),
        OwnerKey::File(file) => owner::Kind::File(names.file(file).to_owned()),
        OwnerKey::Instance(instance) => owner::Kind::Instance(instance.index()),
    };
    wire::Owner { label: names.owner(owner), kind: Some(kind) }
}

/// An action started.
fn started(scope: Scope) -> wire::ActionStarted {
    wire::ActionStarted { action: scope.action, owner: scope.owner }
}

/// An action finished, with its failure when it failed.
fn finished(names: &Names, scope: Scope, failed: Option<&Failure>) -> wire::ActionFinished {
    let failure = failed.map(|found| wire_results::failure(names, found));
    wire::ActionFinished { action: scope.action, owner: scope.owner, failure }
}

/// An action's exchange.
fn exchanged(scope: Scope, exchange: results::Exchange) -> wire::Exchanged {
    wire::Exchanged { action: scope.action, owner: scope.owner, exchange: Some(exchange) }
}

/// A looped call's conversation, its texts kept as `history.bodies` keeps bodies.
fn conversed(names: &Names, scope: Scope, transcript: &Transcript) -> wire::Conversed {
    let transcript = wire_results::transcript(names.program().config.history.bodies, transcript);
    wire::Conversed { action: scope.action, owner: scope.owner, transcript: Some(transcript) }
}

/// An action's check.
fn evaluated(scope: Scope, check: results::Check) -> wire::CheckEvaluated {
    wire::CheckEvaluated { action: scope.action, owner: scope.owner, check: Some(check) }
}

/// An action's warning.
fn warned(scope: Scope, warning: results::Failure) -> wire::Warned {
    wire::Warned { action: scope.action, owner: scope.owner, warning: Some(warning) }
}

/// A cleanup that ran, with its failure when it failed.
fn cleanup_finished(names: &Names, cleanup: &CleanupRecord) -> wire::CleanupFinished {
    let ended = finished(names, scope(names, cleanup.action, cleanup.owner), cleanup.outcome.failure());
    wire::CleanupFinished { action: ended.action, owner: ended.owner, failure: ended.failure }
}

/// The cleanups `owner` left unrun.
fn abandoned(names: &Names, owner: OwnerKey, cleanups: &[ActionId]) -> wire::CleanupsAbandoned {
    let cleanups = cleanups.iter().map(|action| action_ref(names, *action)).collect();
    wire::CleanupsAbandoned { owner: Some(owner_of(names, owner)), cleanups }
}

/// The run finished.
fn run_finished(status: RunStatus, sum: Totals) -> wire::RunFinished {
    wire::RunFinished { status: results::RunStatus::from(status).into(), totals: Some(sum.into()) }
}

/// How the run ended, as `vc run` reports it, with its HTML report's path as text only (D320),
/// its summaries, named by the run's `names` (none before the feed started), and the rollups the
/// reports carry (D1452, D1498).
fn run_report(names: Option<&Names>, report: RunReport) -> wire::RunReport {
    let summary = |summary| names.map(|names| wire_results::summary(names, summary));
    let html_report = report.html_report.as_deref().map(wire_path);
    wire::RunReport {
        exit: u32::from(report.exit),
        seed: report.seed,
        notices: report.notices,
        run: report.run,
        html_report,
        summaries: report.summaries.iter().filter_map(summary).collect(),
        by_tag: report.rollups.iter().map(Into::into).collect(),
    }
}

/// A path as the wire carries it: with `/` on every platform, so Windows sends `custom/report.html`.
fn wire_path(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
#[path = "wire_events_tests.rs"]
mod tests;
