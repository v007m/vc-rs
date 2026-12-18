//! Load thresholds on what only `ai` apis give (D1177): `outputTokens` and `cost` need a mix
//! test that reaches an api with an `ai` block, and the token timings (`firstTokenP50`, `…P95`,
//! `…P99`, `perTokenP95`) one that reaches an `sse` api with one; else the threshold is V2213,
//! as it could only ever read 0. A test reaches what it calls, what its `before`, `steps` and
//! `after` call, what its file's lifecycle blocks call and what each test it reuses reaches. A
//! mix whose tests cannot all be followed is left alone. A mix test that reaches a loop's
//! simulated user is V2213 too: a load run has no simulated users (D1365).

use std::collections::HashSet;

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::FileKind;
use vc_parser::{Entry, Node};
use vc_template::PipeRegistry;

use super::ai_reads::Answers;
use super::project::{self, FILE_BLOCKS, Project, Source, TEST_BLOCKS};
use super::protocol_keys::nested;
use super::{asks, saves};

/// The thresholds read from streamed answers' token times.
const TIMED: [&str; 4] = ["firstTokenP50", "firstTokenP95", "firstTokenP99", "perTokenP95"];

/// The thresholds read from any `ai` api's answers.
const ANSWERED: [&str; 2] = ["outputTokens", "cost"];

/// What a set of tests reaches.
#[derive(Clone, Copy, Default)]
pub struct Reached {
    /// An api with an `ai` block.
    pub ai: bool,
    /// An `sse` api with one.
    pub timed: bool,
    /// A test or api that cannot be found, so nothing can be told.
    pub unknown: bool,
    /// The calls with a simulated user (`loop.user`).
    pub users: u32,
    /// The calls whose request writes an asking pipe (`paraphrase`, D1467).
    pub asks: u32,
}

impl Reached {
    const UNKNOWN: Self = Self { ai: false, timed: false, unknown: true, users: 0, asks: 0 };

    const fn or(self, other: Self) -> Self {
        Self {
            ai: self.ai || other.ai,
            timed: self.timed || other.timed,
            unknown: self.unknown || other.unknown,
            users: self.users.saturating_add(other.users),
            asks: self.asks.saturating_add(other.asks),
        }
    }
}

pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Load) {
        let entries = project::list(source.root, "mix");
        let reached: Vec<Reached> = entries.iter().map(|entry| mixed(project, source, entry)).collect();
        let all = reached.iter().fold(Reached::default(), |all, one| all.or(*one));
        diagnostics.extend(unread(source.root, all, "no mix test calls an"));
        for (entry, reached) in entries.iter().zip(reached) {
            diagnostics.extend(unread(entry, reached, "its test calls no"));
            diagnostics.extend(entry.get("test").filter(|_| reached.users > 0).map(simulated));
            diagnostics.extend(entry.get("test").filter(|_| reached.asks > 0).map(paraphrased));
        }
    }
    diagnostics
}

/// What the test `full` reaches, for a summary's metrics (D1313).
pub fn reached(project: &Project<'_>, full: &str) -> Reached {
    Reach { project, open: HashSet::new(), pipes: PipeRegistry::builtin() }.test(full)
}

/// What `metric` needs a call to reach: `Some(true)` an `sse` api with an `ai` block, `Some(false)`
/// any api with one; `None` for a metric every call gives.
pub fn needs(metric: &str) -> Option<bool> {
    if TIMED.contains(&metric) {
        return Some(true);
    }
    ANSWERED.contains(&metric).then_some(false)
}

/// What the mix `entry`'s test reaches.
fn mixed(project: &Project<'_>, source: &Source<'_>, entry: &Node) -> Reached {
    let Some(test) = project::text(entry, "test") else { return Reached::UNKNOWN };
    Reach { project, open: HashSet::new(), pipes: PipeRegistry::builtin() }.test(&source.resolve(test))
}

/// Follows tests to the apis they call.
struct Reach<'p, 'a> {
    project: &'p Project<'a>,
    open: HashSet<String>,
    pipes: PipeRegistry,
}

impl Reach<'_, '_> {
    /// What the test `full` reaches; nothing more while it is being followed (a cycle).
    fn test(&mut self, full: &str) -> Reached {
        let Some(item) = self.project.tests.get(full).copied() else { return Reached::UNKNOWN };
        if !self.open.insert(full.to_owned()) {
            return Reached::default();
        }
        let source = self.project.source(item);
        if source.broken {
            return Reached::UNKNOWN;
        }
        let blocks = TEST_BLOCKS.iter().map(|key| (item.node, *key));
        let lifecycle = FILE_BLOCKS.iter().map(|key| (source.root, *key));
        let actions = blocks.chain(lifecycle).flat_map(|(node, key)| project::list(node, key));
        let nodes = std::iter::once(item.node).chain(actions).flat_map(nested);
        nodes.fold(Reached::default(), |reached, node| reached.or(self.action(source, node)))
    }

    /// What one action, or a test with `call`, reaches.
    fn action(&mut self, source: &Source<'_>, node: &Node) -> Reached {
        let users = u32::from(node.get("loop").and_then(|looped| looped.get("user")).is_some());
        if let Some(api) = saves::called(self.project, (source, node)) {
            let api_source = self.project.source(api);
            let answers = Answers::of(self.project, api_source, api.node);
            let asked = [(source, node.span), (api_source, api.node.span)];
            let asks = u32::from(asked.iter().any(|(at, span)| !asks::asking(&self.pipes, at, *span).is_empty()));
            return Reached { ai: answers.ai, timed: answers.timed(), unknown: false, users, asks };
        }
        match (project::text(node, "call"), project::text(node, "test")) {
            (Some(_), _) => Reached::UNKNOWN,
            (None, Some(test)) => self.test(&source.resolve(test)),
            (None, None) => Reached::default(),
        }
    }
}

/// V2213 for each threshold of `node` that what its tests reach can give no value.
fn unread(node: &Node, reached: Reached, who: &str) -> Vec<Diagnostic> {
    if reached.unknown {
        return Vec::new();
    }
    let thresholds = node.get("thresholds").map(Node::entries).unwrap_or_default();
    let refused = |entry: &Entry| {
        let metric = entry.key.as_str();
        let timed = TIMED.contains(&metric) && !reached.timed;
        (timed || (ANSWERED.contains(&metric) && !reached.ai)).then(|| refusal(entry, timed, who))
    };
    thresholds.iter().filter_map(refused).collect()
}

/// V2213 at a mix entry's `test` whose request writes a `paraphrase` (D1467).
fn paraphrased(test: &Node) -> Diagnostic {
    let message = "a load run makes no paraphrases: this test's request has a `paraphrase`".to_owned();
    Diagnostic::new(Code::V2213, test.span, message).label("asks for a paraphrase").help(
        "load measures the api under test: make the paraphrases in a functional run, or keep reviewed ones in the rows",
    )
}

/// V2213 at a mix entry's `test` that talks with a simulated user (D1365).
fn simulated(test: &Node) -> Diagnostic {
    let message = "a load run has no simulated users: this test's conversation has a `loop.user`".to_owned();
    Diagnostic::new(Code::V2213, test.span, message)
        .label("talks with a simulated user")
        .help("mix in a test whose loop answers from `tools` only, or a copy of this one without `loop.user`")
}

fn refusal(entry: &Entry, timed: bool, who: &str) -> Diagnostic {
    let metric = entry.key.as_str();
    let api = if timed { "`sse` api with an `ai` block" } else { "api with an `ai` block" };
    let message = format!("`{metric}` has no value here: {who} {api}");
    Diagnostic::new(Code::V2213, entry.key_span, message)
        .label("would always read 0")
        .help(format!("mix in a test that calls an {api}, or remove `{metric}`"))
}

#[cfg(test)]
#[path = "ai_load_tests.rs"]
mod tests;
