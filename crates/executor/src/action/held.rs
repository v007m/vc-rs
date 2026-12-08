//! What a response's GraphQL errors hold back (D345, D361): an api's default `save` and its
//! `cleanup` wait for a response without errors, and a response its runtime cannot read fails the
//! call (V5124). The errors themselves fail the call through the default `errors` check (D855).

use serde_json::Value;
use vc_diagnostics::Code;
use vc_model::{Api, CheckKind, CheckResult, Failure, Origin, SourceSpan};

/// A response's errors as its runtime read them.
#[derive(Debug)]
pub struct Held {
    errors: Vec<Value>,
    unread: Option<Failure>,
}

impl Held {
    /// The errors `read` gave, or the failure of a response it could not read.
    pub fn new(read: Result<Vec<Value>, Failure>) -> Self {
        match read {
            Ok(errors) => Self { errors, unread: None },
            Err(failure) => Self { errors: Vec::new(), unread: Some(failure) },
        }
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

    /// `checks` for a response its runtime could not read: no judged `expect.errors` check can
    /// be judged on that body, so they all give way to one failed V5124 result, first, at `at`,
    /// the call's origin and span; the call's verdict is V5124 and it shows with any other check
    /// that failed, in written order.
    pub fn reported(&self, checks: Vec<CheckResult>, at: (Origin, SourceSpan)) -> Vec<CheckResult> {
        let Some(failure) = &self.unread else { return checks };
        let unread = CheckResult {
            kind: CheckKind::Errors,
            target: None,
            origin: at.0,
            span: at.1,
            passed: false,
            expected: Value::String("a GraphQL response".to_owned()),
            actual: Some(Value::String(failure.message.clone())),
            diff: None,
            error: Some(failure.message.clone()),
            code: failure.code.clone(),
        };
        let rest = checks.into_iter().filter(|check| check.kind != CheckKind::Errors);
        std::iter::once(unread).chain(rest).collect()
    }

    /// The default `errors` check (D855) at `at`, the api's origin and span: a failed V5123
    /// listing the response's errors, when it has some and none of `checks` judged them.
    pub fn defaulted(&self, checks: &[CheckResult], at: (Origin, SourceSpan)) -> Option<CheckResult> {
        if self.errors.is_empty() || checks.iter().any(|check| check.kind == CheckKind::Errors) {
            return None;
        }
        Some(CheckResult {
            kind: CheckKind::Errors,
            target: None,
            origin: at.0,
            span: at.1,
            passed: false,
            expected: Value::Array(Vec::new()),
            actual: Some(Value::Array(self.errors.clone())),
            diff: None,
            error: None,
            code: Some(Code::V5123.to_string()),
        })
    }
}

#[cfg(test)]
#[path = "held_tests.rs"]
mod tests;
