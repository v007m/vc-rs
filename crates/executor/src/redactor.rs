//! The redactor: masks what must not leave the executor before an event does (D106, D113,
//! D171, D185).
//!
//! Its built-in masking comes first and is synchronous: the values of `Authorization`,
//! `Cookie`, `Set-Cookie` and the config's `redact.headers`; the config's `redact.fields`
//! wherever they appear in JSON; every secret value and credential it is told, inside any
//! text. Events then go through the config's `redact.rules` in order, which are async (a
//! `script:` rule awaits a hook). What cannot wait (Debug output, error text, a call's check
//! results) gets the built-in masking only. The masks sit behind an `arc-swap`, so readers
//! never wait when a credential arrives mid-run.

use std::fmt;
use std::sync::Arc;

use arc_swap::ArcSwap;
use serde_json::{Map, Value};
use vc_model::{ActionOutcome, CheckKind, CheckResult, Config, Event, Exchange, Failure, Segment, TestResult};

use crate::EventBus;
use crate::mask::{MaskRule, MaskRules, Masking, Masks};

/// The headers every run masks, lowercase.
const ALWAYS: [&str; 5] = ["authorization", "cookie", "set-cookie", "x-api-key", "x-goog-api-key"];

/// What a masked value reads as.
pub const MASKED: &str = "••••";

/// Masks secrets, credentials and what the config names in events.
pub struct Redactor {
    masks: ArcSwap<Masks>,
    rules: Vec<Arc<dyn MaskRule>>,
}

impl fmt::Debug for Redactor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Redactor").field("masks", &self.masks.load()).field("rules", &self.rules.len()).finish()
    }
}

impl Redactor {
    /// A redactor masking the always-masked headers and `headers` (any case).
    #[must_use]
    pub fn new(headers: &[String]) -> Self {
        let redactor = Self { masks: ArcSwap::from_pointee(Masks::default()), rules: Vec::new() };
        redactor.hide_headers(ALWAYS.iter().copied().chain(headers.iter().map(String::as_str)));
        redactor
    }

    /// A redactor for the config's `redact` settings: its headers, fields and rules, the rules
    /// made by the standard [`MaskRules`].
    #[must_use]
    pub fn for_config(config: &Config) -> Self {
        let redactor = Self::new(&config.redact_headers).with_rules(MaskRules::standard().for_config(config));
        redactor.hide_fields(&config.redact_fields);
        redactor
    }

    /// A redactor with these masks, and every value told so far, applying `rules` after them:
    /// how a run takes rules made by a registry with more makers (a `script:` rule, M4).
    #[must_use]
    pub fn with_rules(&self, rules: Vec<Arc<dyn MaskRule>>) -> Self {
        Self { masks: ArcSwap::new(self.masks.load_full()), rules }
    }

    /// Masks `headers` (any case) from now on, in every event that has not left yet.
    pub fn hide_headers(&self, headers: impl IntoIterator<Item = impl AsRef<str>>) {
        let added: Vec<String> = headers.into_iter().map(|name| name.as_ref().to_owned()).collect();
        self.masks.rcu(|masks| masks.with_headers(&added));
    }

    /// Masks the JSON fields called `fields` (any case) from now on.
    pub fn hide_fields(&self, fields: impl IntoIterator<Item = impl AsRef<str>>) {
        let added: Vec<String> = fields.into_iter().map(|name| name.as_ref().to_owned()).collect();
        self.masks.rcu(|masks| masks.with_fields(&added));
    }

    /// Masks `values` wherever they appear from now on, also as a URL's query encodes them:
    /// secrets when the run starts, credentials as they arrive. Values under four characters
    /// are left alone.
    pub fn hide_values(&self, values: impl IntoIterator<Item = impl AsRef<str>>) {
        let encoded = |value: &str| Some(crate::action::encode(value)).filter(|encoded| encoded != value);
        let both = |value: &str| [Some(value.to_owned()), encoded(value)].into_iter().flatten();
        let added: Vec<String> = values.into_iter().flat_map(|value| both(value.as_ref())).collect();
        if !added.is_empty() {
            self.masks.rcu(|masks| masks.with_values(&added));
        }
    }

    /// Whether the header `name` (any case) is masked: always-masked, or in `redact.headers`.
    #[must_use]
    pub fn hides_header(&self, name: &str) -> bool {
        self.masks.load().hides_header(&name.to_ascii_lowercase())
    }

    /// `text` with every secret value masked: the built-in masking only, for what cannot
    /// wait; events get the rules too.
    #[must_use]
    pub fn text(&self, text: &str) -> String {
        self.masks.load().without_values(text)
    }

    /// `value` with every secret value and hidden field masked: the built-in masking only.
    #[must_use]
    pub fn value(&self, value: Value) -> Value {
        self.masks.load().value(value)
    }

    /// `value` with the built-in masking, then the rules in order: what leaves the run as an
    /// event's value would, for a value stored outside one (an agent call's arguments).
    pub async fn masked(&self, value: Value) -> Value {
        let masks = self.masks.load_full();
        Masking { masks: &masks, rules: &self.rules }.value(value).await
    }

    /// `text` with the built-in masking, then the rules in order, as an event's text is.
    pub async fn masked_text(&self, text: &str) -> String {
        let masks = self.masks.load_full();
        Masking { masks: &masks, rules: &self.rules }.text(text).await
    }

    /// `exchange` masked as its `Exchanged` event is: the built-in masking, then the rules.
    pub async fn exchange(&self, exchange: Exchange) -> Exchange {
        let masks = self.masks.load_full();
        crate::exchange_mask::exchange(&Masking { masks: &masks, rules: &self.rules }, exchange).await
    }

    /// `check` masked as its `CheckEvaluated` event is: the built-in masking, then the rules.
    pub async fn checked(&self, check: CheckResult) -> CheckResult {
        let masks = self.masks.load_full();
        checked(&Masking { masks: &masks, rules: &self.rules }, check).await
    }

    /// `check` with the built-in masking: a masked header's expected and actual values
    /// replaced by [`MASKED`], and every secret value and hidden field masked in the rest, a
    /// `body.match` value as it would be at its path in the body; its diff is made again from
    /// the masked values. Its event gets the rules too.
    #[must_use]
    pub fn check(&self, mut check: CheckResult) -> CheckResult {
        let masks = self.masks.load();
        if hides_header(&masks, &check) {
            return header_masked(check);
        }
        let path = body_path(&check);
        let mask = |value: Value| unplaced(&path, masks.value(placed(&path, value)));
        let (expected, actual) = (mask(check.expected.clone()), check.actual.clone().map(mask));
        let touched = expected != check.expected || actual != check.actual;
        let error = check.error.take().map(|error| hidden_error(touched, masks.without_values(&error)));
        let score = check.score.take().map(|score| crate::score_mask::masked(&masks, score));
        rediffed(CheckResult { expected, actual, error, score, ..check })
    }

    /// `event` with what it must not show masked: the built-in masking, then the rules in
    /// order (D185).
    pub async fn event(&self, event: Event) -> Event {
        let masks = self.masks.load_full();
        let masking = Masking { masks: &masks, rules: &self.rules };
        match event {
            Event::CheckEvaluated { action, owner, check } => {
                Event::CheckEvaluated { action, owner, check: Box::new(checked(&masking, *check).await) }
            }
            Event::ActionFinished { action, owner, outcome } => {
                Event::ActionFinished { action, owner, outcome: outcome_masked(&masking, outcome).await }
            }
            Event::TestFinished { result } => Event::TestFinished { result: tested(&masking, result).await },
            exchanged @ Event::Exchanged { .. } => exchanged_masked(&masking, exchanged).await,
            Event::Warned { action, owner, warning } => {
                Event::Warned { action, owner, warning: failed(&masking, warning).await }
            }
            Event::CleanupFinished { mut cleanup } => {
                cleanup.outcome = outcome_masked(&masking, cleanup.outcome).await;
                Event::CleanupFinished { cleanup }
            }
            Event::Conversed { action, owner, transcript } => {
                let transcript = Box::new(crate::transcript_mask::masked(&masking, *transcript).await);
                Event::Conversed { action, owner, transcript }
            }
            Event::SummaryFinished { summary } => {
                Event::SummaryFinished { summary: Box::new(crate::summary_mask::masked(&masking, *summary).await) }
            }
            unmasked @ (Event::RunStarted { .. }
            | Event::FileStarted { .. }
            | Event::FileFinished { .. }
            | Event::ActionStarted { .. }
            | Event::CleanupsAbandoned { .. }
            | Event::RunFinished { .. }
            | Event::LoadTick { .. }) => unmasked,
        }
    }
}

/// Whether `check` is on a single header `masks` hides.
fn hides_header(masks: &Masks, check: &CheckResult) -> bool {
    match check.target.as_ref().map(|path| path.segments.as_slice()) {
        Some([Segment::Key(name)]) if check.kind == CheckKind::Header => masks.hides_header(&name.to_ascii_lowercase()),
        _ => false,
    }
}

/// A check on a masked header: its expected and actual values and its error masked whole, and
/// no diff.
fn header_masked(check: CheckResult) -> CheckResult {
    let masked = || Value::String(MASKED.to_owned());
    let (actual, error) = (check.actual.as_ref().map(|_| masked()), check.error.as_ref().map(|_| MASKED.to_owned()));
    CheckResult { expected: masked(), actual, error, diff: None, ..check }
}

/// `result` with its diff, if it had one, made again from its (masked) values.
fn rediffed(result: CheckResult) -> CheckResult {
    let actual = result.actual.as_ref().filter(|_| result.diff.is_some());
    let diff = actual.and_then(|actual| crate::check::diff(&result.expected, actual));
    CheckResult { diff, ..result }
}

/// `check` masked whole: the built-in masking, then the rules.
async fn checked(masking: &Masking<'_>, mut check: CheckResult) -> CheckResult {
    if hides_header(masking.masks, &check) {
        return header_masked(check);
    }
    let path = body_path(&check);
    let expected = unplaced(&path, masking.value(placed(&path, check.expected.clone())).await);
    let actual = match &check.actual {
        Some(actual) => Some(unplaced(&path, masking.value(placed(&path, actual.clone())).await)),
        None => None,
    };
    let touched = expected != check.expected || actual != check.actual;
    let error = text_of(masking, check.error.take()).await.map(|error| hidden_error(touched, error));
    let score = match check.score.take() {
        Some(score) => Some(crate::score_mask::masked_whole(masking, score).await),
        None => None,
    };
    rediffed(CheckResult { expected, actual, error, score, ..check })
}

/// The path in the body a `body.match` check reads, or in the answer an `expect.ai` check reads
/// (D1172), or an `expect.error` check under the body's `error` (D1144); empty for every other
/// check.
fn body_path(check: &CheckResult) -> Vec<Segment> {
    match &check.target {
        Some(path) if matches!(check.kind, CheckKind::Match | CheckKind::Ai) => path.segments.clone(),
        Some(path) if check.kind == CheckKind::Error => {
            std::iter::once(Segment::Key("error".to_owned())).chain(path.segments.iter().cloned()).collect()
        }
        _ => Vec::new(),
    }
}

/// `value` put back at `path`, `{"profile": {"password": value}}`, so a hidden field on the way
/// masks it as it would in the body.
fn placed(path: &[Segment], value: Value) -> Value {
    path.iter().rev().fold(value, |inner, segment| match segment {
        Segment::Key(name) => Value::Object(Map::from_iter([(name.clone(), inner)])),
        Segment::Index(_) | Segment::All => Value::Array(vec![inner]),
    })
}

/// The value at `path` in what [`placed`] built, once masked; [`MASKED`] when a field on the way
/// was masked whole.
fn unplaced(path: &[Segment], value: Value) -> Value {
    let taken = path.iter().try_fold(value, |outer, segment| match (segment, outer) {
        (Segment::Key(name), Value::Object(mut fields)) => fields.remove(name),
        (Segment::Index(_) | Segment::All, Value::Array(items)) => items.into_iter().next(),
        _ => None,
    });
    taken.unwrap_or_else(|| Value::String(MASKED.to_owned()))
}

/// A check's `error`, masked whole when masking `touched` its expected or actual value
/// anywhere inside it: the error may quote that value, or a list or map holding it.
fn hidden_error(touched: bool, error: String) -> String {
    if touched { MASKED.to_owned() } else { error }
}

/// An `Exchanged` event masked: the exchange whole, and each asking pipe's model as a text,
/// since a rewriter can be made to name a secret (D1468).
async fn exchanged_masked(masking: &Masking<'_>, event: Event) -> Event {
    let Event::Exchanged { action, owner, exchange, mut asked } = event else { return event };
    let exchange = Box::new(crate::exchange_mask::exchange(masking, *exchange).await);
    for note in &mut asked {
        note.model = text_of(masking, note.model.take()).await;
    }
    Event::Exchanged { action, owner, exchange, asked }
}

async fn text_of(masking: &Masking<'_>, text: Option<String>) -> Option<String> {
    match text {
        Some(text) => Some(masking.text(&text).await),
        None => None,
    }
}

async fn outcome_masked(masking: &Masking<'_>, outcome: ActionOutcome) -> ActionOutcome {
    match outcome {
        ActionOutcome::Failed(failure) => ActionOutcome::Failed(failed(masking, failure).await),
        ActionOutcome::Passed => ActionOutcome::Passed,
    }
}

async fn failed(masking: &Masking<'_>, failure: Failure) -> Failure {
    Failure { message: masking.text(&failure.message).await, ..failure }
}

async fn tested(masking: &Masking<'_>, mut result: TestResult) -> TestResult {
    result.failure = match result.failure {
        Some(failure) => Some(failed(masking, failure).await),
        None => None,
    };
    result.reason = text_of(masking, result.reason).await;
    result
}

/// The executor's way out for events: each passes through the [`Redactor`] onto the
/// [`EventBus`].
#[derive(Clone, Debug)]
pub struct RedactingSink {
    bus: EventBus,
    redactor: Arc<Redactor>,
}

impl RedactingSink {
    /// A sink masking with `redactor` before publishing on `bus`.
    #[must_use]
    pub const fn new(bus: EventBus, redactor: Arc<Redactor>) -> Self {
        Self { bus, redactor }
    }

    /// Publishes `event`, masked; a rule may wait on a hook first.
    pub async fn publish(&self, event: Event) {
        self.bus.publish(self.redactor.event(event).await);
    }

    /// Waits until every event published so far has reached the subscribers.
    pub async fn flush(&self) {
        self.bus.flush().await;
    }
}

#[cfg(test)]
#[path = "redactor_tests.rs"]
mod tests;
