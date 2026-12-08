//! V2303: an expected status of the wrong kind for its api (D824). A `grpc` api answers with a
//! gRPC code (`NOT_FOUND`), never an HTTP status; any other api answers with an HTTP status, never
//! a gRPC code. Either one written on the other could never match.

use std::collections::BTreeSet;

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{ActionKind, Api, Check, CheckKind, Matcher, Protocol, SourceSpan, StatusPattern};

use super::{Lint, LintCx};

/// Reports each written status, in an api's `expect` or `saveOn` or a call's, that its api's type
/// never answers with.
pub struct StatusKinds;

impl Lint for StatusKinds {
    fn code(&self) -> Code {
        Code::V2303
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let program = cx.program;
        let calls = program.actions.iter().filter_map(|action| match action.kind {
            ActionKind::Call(api) => Some((program.apis.get(&api)?, &action.expect.checks)),
            _ => None,
        });
        let own = program.apis.values().map(|api| (api, &api.expect.checks));
        let mut seen = BTreeSet::new();
        let mut found = Vec::new();
        for (api, checks) in own.chain(calls) {
            let wrong = checks.iter().filter_map(|check| misfit(api, check));
            found.extend(wrong.filter(|(span, _)| seen.insert(*span)).map(|(span, pattern)| report(span, pattern)));
        }
        let save_on = program.apis.values().filter(|api| api.save_on_written);
        found.extend(save_on.filter_map(|api| Some(report(api.span, wrong_kind(api, &api.save_on)?))));
        found
    }
}

/// The first of `check`'s statuses that `api` never answers with, at the check's line.
fn misfit(api: &Api, check: &Check) -> Option<(SourceSpan, StatusPattern)> {
    (check.kind == CheckKind::Status).then_some(())?;
    Some((check.span, wrong_kind(api, &check.matcher)?))
}

/// The first status `matcher` lists that is the wrong kind for `api`.
fn wrong_kind(api: &Api, matcher: &Matcher) -> Option<StatusPattern> {
    let Matcher::Status(patterns) = matcher else { return None };
    let grpc = api.protocol == Protocol::Grpc;
    patterns.iter().copied().find(|pattern| pattern.is_grpc() != grpc)
}

fn report(span: SourceSpan, pattern: StatusPattern) -> Diagnostic {
    let (message, help) = if pattern.is_grpc() {
        (
            format!("`{pattern}` is a gRPC code, but the api is not a `grpc` api"),
            "write an HTTP status: a code from 100 to 599 (`201`) or a class (`2xx`)",
        )
    } else {
        (
            format!("`{pattern}` is an HTTP status, but the api is a `grpc` api, which answers with a gRPC code"),
            "write a gRPC code by name, such as `OK` or `NOT_FOUND`",
        )
    };
    Diagnostic::new(Code::V2303, span, message).label("never matches").help(help)
}

#[cfg(test)]
#[path = "status_kinds_tests.rs"]
mod tests;
