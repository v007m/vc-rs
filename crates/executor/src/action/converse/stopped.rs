//! The default check of a looped call (D1352): `ai.loop.stopped: {$ne: max}`, added the way the
//! default status check is, unless an `expect.ai` check of the call names `loop.stopped`. When it
//! fails, it says so as V5153, with the tools the model was still calling.

use std::borrow::Cow;

use vc_diagnostics::Code;
use vc_model::{
    Action, ActionId, Check, CheckKind, CheckResult, Matcher, MatcherArg, MatcherCall, Origin, Path, Segment,
    SourceSpan, Stopped, Template, TemplateValue, Transcript,
};

/// `checks` with the default `ai.loop.stopped: {$ne: max}` after them, when `action` loops and
/// none of them names `loop.stopped`.
pub fn defaulted<'a>(checks: Cow<'a, [Check]>, (id, action): (ActionId, &Action)) -> Cow<'a, [Check]> {
    let Some(spec) = &action.agent_loop else { return checks };
    if checks.iter().any(|check| check.kind == CheckKind::Ai && names_stopped(check.target.as_ref())) {
        return checks;
    }
    let mut checks = checks.into_owned();
    checks.push(default_check(id, spec.span));
    Cow::Owned(checks)
}

/// Words the default check's failure, when it failed, as V5153: the `max` and the tools the
/// model's last turn still called.
pub fn worded(checks: &mut [CheckResult], (action, transcript): (&Action, Option<&Transcript>)) {
    let (Some(spec), Some(transcript)) = (&action.agent_loop, transcript) else { return };
    let ours = |result: &CheckResult| {
        !result.passed && result.span == spec.span && result.target.as_ref() == Some(&stopped_path())
    };
    let Some(result) = checks.iter_mut().find(|result| ours(result)) else { return };
    let names: Vec<&str> = transcript
        .turns
        .last()
        .map_or_else(Vec::new, |turn| turn.tools.iter().map(|tool| tool.name.as_str()).collect());
    let still = if names.is_empty() { String::new() } else { format!(" ({})", names.join(", ")) };
    let message = format!("the loop stopped at `max: {}` with the model still calling tools{still}", spec.max);
    result.error = Some(message);
    result.code = Some(Code::V5153.to_string());
}

/// Whether `target` starts with `loop.stopped`.
fn names_stopped(target: Option<&Path>) -> bool {
    target.is_some_and(|path| path.segments.starts_with(&stopped_path().segments))
}

fn stopped_path() -> Path {
    Path { segments: vec![Segment::Key("loop".to_owned()), Segment::Key("stopped".to_owned())] }
}

fn default_check(id: ActionId, span: SourceSpan) -> Check {
    let max = Template { parts: vec![vc_model::Part::Literal(Stopped::Max.key().to_owned())] };
    let ne = MatcherCall { name: "ne".to_owned(), arg: MatcherArg::Value(TemplateValue::String(max)), span };
    let (kind, target, matcher) = (CheckKind::Ai, Some(stopped_path()), Matcher::All(vec![ne]));
    Check { kind, target, matcher, origin: Origin::Action(id), span }
}
