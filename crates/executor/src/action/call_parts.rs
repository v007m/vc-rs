//! The parts of a call's report: the checks it judges and the default status check, its saves
//! and its api's cleanup.

use std::borrow::Cow;

use vc_model::{
    Action, Api, Check, CheckKind, Failure, Matcher, Origin, Protocol, SaveSpec, SourceSpan, StatusPattern,
};

use super::{ActionRequest, request};
use crate::{PendingCleanup, Render, Saved};

/// The checks a call judges: all of the action's merged ones, or with `expect: api` in a load
/// iteration only those from the api's own `expect`; either way after the api's default status
/// check.
pub(super) fn judged<'a>(request: &ActionRequest, action: &'a Action, api: &Api) -> Cow<'a, [Check]> {
    let origin = (Origin::Api(api.id), api.span);
    if !request.frame.api_checks_only {
        return defaulted(Cow::Borrowed(&action.expect.checks), origin, api.success_status());
    }
    let own = action.expect.checks.iter().filter(|check| matches!(check.origin, Origin::Api(_))).cloned().collect();
    defaulted(Cow::Owned(own), origin, api.success_status())
}

/// An inline request's merged checks, after its `http` success status from `origin` when none
/// checks the status.
pub fn expected(action: &Action, origin: (Origin, SourceSpan)) -> Cow<'_, [Check]> {
    defaulted(Cow::Borrowed(&action.expect.checks), origin, Protocol::Http.success_status())
}

/// `checks` after a default `status: <success>` from `origin` when none checks the status.
fn defaulted(
    checks: Cow<'_, [Check]>,
    (origin, span): (Origin, SourceSpan),
    success: StatusPattern,
) -> Cow<'_, [Check]> {
    if checks.iter().any(|check| check.kind == CheckKind::Status) {
        return checks;
    }
    let matcher = Matcher::Status(vec![success]);
    let status = Check { kind: CheckKind::Status, target: None, matcher, origin, span };
    Cow::Owned(std::iter::once(status).chain(checks.iter().cloned()).collect())
}

/// The `save` values of each of `specs` in turn (an api's, then the action's), rendered
/// against the response.
pub fn saves(render: &Render<'_>, specs: &[&SaveSpec]) -> Result<Saved, Failure> {
    let mut saved = Saved::new();
    for (name, value) in specs.iter().flat_map(|spec| &spec.values) {
        let name = render.program().str(name.sym()).unwrap_or_default().to_owned();
        saved.insert(name, render.value(value).map_err(request::failed)?);
    }
    Ok(saved)
}

/// The api's `cleanup`, with its vars rendered now against the response, in name order.
pub(super) fn cleanup(render: &Render<'_>, api: &Api) -> Result<Option<PendingCleanup>, Failure> {
    let Some(action) = api.cleanup else { return Ok(None) };
    let defined = render.values().action(action).unwrap_or_default();
    let mut defined: Vec<_> = defined.iter().collect();
    defined.sort_unstable_by_key(|(name, _)| *name);
    let mut vars = Saved::new();
    for (name, value) in defined {
        vars.insert(name.clone(), render.value(value).map_err(request::failed)?);
    }
    Ok(Some(PendingCleanup::new(action).with_vars(vars)))
}
