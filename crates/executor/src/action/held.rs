//! What a response's errors hold back (D345, D361): an api's default `save` and its `cleanup` wait
//! for a response without errors, and a response its runtime cannot read fails the call (V5124,
//! V5139, V5143). The errors themselves fail the call through the default check (D855): a `graphql`
//! response's `errors`, a `jsonrpc` answer's `error` (D1144).

use serde_json::Value;
use vc_diagnostics::Code;
use vc_model::{Api, CheckKind, CheckResult, Failure, Origin, Protocol, SourceSpan};

/// How one type's errors are judged: the check that reads them, what a readable response is, and
/// the default check that fails the call when no check of that kind is written.
#[derive(Debug)]
struct Judging {
    /// The `expect` key that judges the errors.
    kind: CheckKind,
    /// Another key that reads what the runtime could not, which gives way with it.
    also: Option<CheckKind>,
    /// What its runtime reads, for a response it could not.
    readable: &'static str,
    /// The default check's code.
    code: Code,
    /// The default check's expected and actual values and its reason, from the errors.
    failed: fn(&[Value]) -> DefaultCheck,
}

/// A default check's expected and actual values, and the reason it failed when it has its own.
type DefaultCheck = (Value, Value, Option<String>);

/// The `graphql` errors (D855), which the other types that read errors share.
const LISTED: Judging =
    Judging { kind: CheckKind::Errors, also: None, readable: "a GraphQL response", code: Code::V5123, failed: listed };

/// The types whose errors are judged in their own way; any other is judged as [`LISTED`].
const JUDGING: [(Protocol, Judging); 1] = [(
    Protocol::Jsonrpc,
    Judging { kind: CheckKind::Error, also: None, readable: "a JSON-RPC answer", code: Code::V5139, failed: answered },
)];

/// An `ai` api's answer (D1173): a response that does not fit its format gives way to no
/// `expect.ai` check, nor to any `expect.scores` entry (D1215). Its type, `http` or `sse`, reads
/// no errors.
const ANSWERED: Judging = Judging {
    kind: CheckKind::Ai,
    also: Some(CheckKind::Score),
    readable: "an answer in the api's `ai.format`",
    code: Code::V5143,
    failed: listed,
};

/// A response's errors as its runtime read them.
#[derive(Debug)]
pub struct Held {
    errors: Vec<Value>,
    unread: Option<Failure>,
    judging: &'static Judging,
}

impl Held {
    /// The errors `read` gave, or the failure of a response it could not read, judged as a
    /// `graphql` response's are.
    pub fn new(read: Result<Vec<Value>, Failure>) -> Self {
        match read {
            Ok(errors) => Self { errors, unread: None, judging: &LISTED },
            Err(failure) => Self { errors: Vec::new(), unread: Some(failure), judging: &LISTED },
        }
    }

    /// The same errors, judged as `api`'s type judges them, or as an answer when it has an `ai`
    /// block.
    pub fn judged_as(self, api: &Api) -> Self {
        let typed =
            || JUDGING.iter().find(|(judged, _)| *judged == api.protocol).map_or(&LISTED, |(_, judging)| judging);
        let judging = if api.ai.is_some() { &ANSWERED } else { typed() };
        Self { judging, ..self }
    }

    /// Whether the response was read and has no errors, so the api's `cleanup` may be registered.
    pub const fn clean(&self) -> bool {
        self.unread.is_none() && self.errors.is_empty()
    }

    /// Whether `api`'s `save` may run once its `saveOn` matched: an explicit `saveOn` is status
    /// only, the default one needs no errors.
    pub const fn saves(&self, api: &Api) -> bool {
        api.save_on_written || self.errors.is_empty()
    }

    /// `checks` for a response its runtime could not read: no check of its errors can be judged
    /// on that body, so they all give way to one failed result with the runtime's code, first, at
    /// `at`, the call's origin and span; it shows with any other check that failed, in written
    /// order.
    pub fn reported(&self, checks: Vec<CheckResult>, at: (Origin, SourceSpan)) -> Vec<CheckResult> {
        let Some(failure) = &self.unread else { return checks };
        let kind = self.judging.kind;
        let unread = CheckResult {
            kind,
            target: None,
            origin: at.0,
            span: at.1,
            passed: false,
            expected: Value::String(self.judging.readable.to_owned()),
            actual: Some(Value::String(failure.message.clone())),
            diff: None,
            error: Some(failure.message.clone()),
            code: failure.code.clone(),
            score: None,
        };
        let also = self.judging.also;
        let rest = checks.into_iter().filter(|check| check.kind != kind && Some(check.kind) != also);
        std::iter::once(unread).chain(rest).collect()
    }

    /// The default check of the errors (D855, D1144) at `at`, the api's origin and span: a failed
    /// one showing the response's errors, when it has some and none of `checks` judged them.
    pub fn defaulted(&self, checks: &[CheckResult], at: (Origin, SourceSpan)) -> Option<CheckResult> {
        let kind = self.judging.kind;
        if self.errors.is_empty() || checks.iter().any(|check| check.kind == kind) {
            return None;
        }
        let (expected, actual, error) = (self.judging.failed)(&self.errors);
        Some(CheckResult {
            kind,
            target: None,
            origin: at.0,
            span: at.1,
            passed: false,
            expected,
            actual: Some(actual),
            diff: None,
            error,
            code: Some(self.judging.code.to_string()),
            score: None,
        })
    }
}

/// A GraphQL response's errors, which were expected to be none.
fn listed(errors: &[Value]) -> DefaultCheck {
    (Value::Array(Vec::new()), Value::Array(errors.to_vec()), None)
}

/// A JSON-RPC answer's one `error`, named by its code and message.
fn answered(errors: &[Value]) -> DefaultCheck {
    let error = errors.first().cloned().unwrap_or(Value::Null);
    let part = |key| error.get(key).map_or_else(|| "?".to_owned(), vc_template::preview);
    let named = error
        .get("message")
        .and_then(Value::as_str)
        .map_or_else(|| part("code"), |message| format!("{} {message}", part("code")));
    let reason =
        format!("the answer is a JSON-RPC error: {named}; check it with `expect.error` if the call is meant to fail");
    (Value::Null, error, Some(reason))
}

#[cfg(test)]
#[path = "held_tests.rs"]
mod tests;
