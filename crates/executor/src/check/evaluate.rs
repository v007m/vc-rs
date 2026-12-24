//! A call's checks evaluated against its response, each reported on its own.

use serde_json::{Value, json};
use similar::TextDiff;
use vc_diagnostics::{Code, Severity};
use vc_model::{Check, CheckKind, CheckResult, Failure, Matcher, Score, Verdict};

use super::registry::Judged;
use super::{Judge, errors, schema};

/// How many of the ways a body breaks its schema a failed `body.schema` check reports.
const SHOWN: usize = 5;

/// What a call's checks read: the response as `${response}` binds it, and the body's size in
/// bytes; a `command:` step's, its result as `${command}` binds it (D1149).
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Subject<'s> {
    /// `status`, `headers` (lowercase names), `body` and `timing` (milliseconds); for a command,
    /// `exitCode`, `stdout` and `stderr`.
    pub response: &'s Value,
    /// The body's size in bytes.
    pub size: u64,
}

/// Each of `checks` against `subject`, in order.
pub fn evaluate(judge: &Judge<'_>, checks: &[Check], subject: Subject<'_>) -> Vec<CheckResult> {
    checks.iter().map(|check| evaluated(judge, check, subject)).collect()
}

/// The failure of the first check that did not hold, with its code.
pub fn verdict(results: &[CheckResult]) -> Option<Failure> {
    let failed = results.iter().find(|result| !result.passed)?;
    let failure = Failure::new(message(failed));
    Some(match &failed.code {
        Some(code) => failure.with_code(code.clone()),
        None => failure,
    })
}

/// What a check read and how it went, before it is reported.
struct Outcome {
    actual: Option<Value>,
    expected: Result<Value, String>,
    verdict: Result<bool, String>,
    code: Code,
    score: Option<Score>,
}

fn evaluated(judge: &Judge<'_>, check: &Check, subject: Subject<'_>) -> CheckResult {
    let Outcome { actual, expected, verdict, code, score } = outcome(judge, check, subject);
    let passed = verdict == Ok(true);
    let error = verdict.err().or_else(|| expected.as_ref().err().cloned());
    let expected = expected.unwrap_or(Value::Null);
    let compared = matches!(check.matcher, Matcher::Equals(_)) && !passed;
    CheckResult {
        kind: check.kind,
        target: check.target.clone(),
        origin: check.origin,
        span: check.span,
        passed,
        diff: actual.as_ref().filter(|_| compared).and_then(|actual| diff(&expected, actual)),
        expected,
        actual,
        error,
        code: reported_code(passed, code),
        score,
    }
}

/// The one place a check's kind decides what it reads and how it is judged.
fn outcome(judge: &Judge<'_>, check: &Check, subject: Subject<'_>) -> Outcome {
    let at = |root: &str| {
        let path = check.target.as_ref().map_or(&[][..], |path| path.segments.as_slice());
        subject.response.get(root).and_then(|value| vc_template::select(root, value, path).ok())
    };
    match check.kind {
        CheckKind::Status => matched(judge, check, at("status")),
        CheckKind::StatusMessage => matched(judge, check, at("statusMessage")),
        CheckKind::Header => matched(judge, check, at("headers")),
        CheckKind::Trailer => matched(judge, check, at("trailers")),
        CheckKind::Timing => matched(judge, check, at("timing")),
        CheckKind::Match | CheckKind::Equals => matched(judge, check, at("body")),
        CheckKind::Size => matched(judge, check, Some(Value::from(subject.size))),
        CheckKind::Cel => cel(judge, &check.matcher),
        CheckKind::Schema => schema_check(judge, check, subject.response.get("body")),
        CheckKind::Custom => pending("the custom check's script did not run", Code::V5103),
        CheckKind::Errors => errors_check(judge, check, subject.response.get("body")),
        CheckKind::Error => error_check(judge, check, subject.response.get("body")),
        CheckKind::Messages => matched(judge, check, at("messages")),
        CheckKind::ExitCode => matched(judge, check, at("exitCode")),
        CheckKind::Stdout => matched(judge, check, at("stdout")),
        CheckKind::Stderr => matched(judge, check, at("stderr")),
        CheckKind::Ai => matched(judge, check, at("ai")),
        CheckKind::Rate => matched(judge, check, at("rate")),
        CheckKind::Score => score_check(judge, &check.matcher),
    }
}

/// An `expect.errors` check on the body's normalised errors; a body that is not a GraphQL
/// response, or whose `errors` is not a list, fails with what it is (D345).
fn errors_check(judge: &Judge<'_>, check: &Check, body: Option<&Value>) -> Outcome {
    match errors::normalised(body) {
        Ok(errors) => Outcome { code: Code::V5123, ..matched(judge, check, Some(Value::Array(errors))) },
        Err(what) => Outcome {
            actual: Some(Value::String(what.to_owned())),
            expected: judge.expected(&check.matcher),
            verdict: Ok(false),
            code: Code::V5123,
            score: None,
        },
    }
}

/// An `expect.error` check on a JSON-RPC answer's `error`, read as `body.match` reads the body
/// (D1144); an answer without one fails with what it has instead.
fn error_check(judge: &Judge<'_>, check: &Check, body: Option<&Value>) -> Outcome {
    let Some(error) = body.and_then(|body| body.get("error")).filter(|error| !error.is_null()) else {
        let result = body.and_then(|body| body.get("result"));
        let what =
            if result.is_some() { "the answer has a `result`, not an `error`" } else { "the answer has no `error`" };
        return Outcome {
            actual: result.cloned(),
            expected: judge.expected(&check.matcher),
            verdict: Err(what.to_owned()),
            code: Code::V5101,
            score: None,
        };
    };
    let path = check.target.as_ref().map_or(&[][..], |path| path.segments.as_slice());
    matched(judge, check, vc_template::select("error", error, path).ok())
}

/// `check` on `actual`; a failure shows what its matcher reports, else `actual`.
fn matched(judge: &Judge<'_>, check: &Check, actual: Option<Value>) -> Outcome {
    let (verdict, detail) = match judge.judged(&check.matcher, actual.as_ref()) {
        Ok(Judged { holds, detail }) => (Ok(holds), detail),
        Err(error) => (Err(error), None),
    };
    let expected = judge.expected(&check.matcher);
    Outcome { actual: detail.or(actual), expected, verdict, code: Code::V5101, score: None }
}

/// A CEL check: the expression must evaluate to `true`.
fn cel(judge: &Judge<'_>, matcher: &Matcher) -> Outcome {
    let Matcher::Equals(expression) = matcher else { return pending("a CEL check holds one expression", Code::V5102) };
    let actual = judge.render(expression);
    let verdict = actual.as_ref().map(|value| *value == Value::Bool(true)).map_err(Clone::clone);
    Outcome { actual: actual.ok(), expected: Ok(Value::Bool(true)), verdict, code: Code::V5102, score: None }
}

/// A `body.schema` check: the body must match the JSON Schema the check names (D201). Up to
/// [`SHOWN`] of the ways it does not are reported.
fn schema_check(judge: &Judge<'_>, check: &Check, body: Option<&Value>) -> Outcome {
    let Some(key) = schema::key(check) else { return pending("a schema check names one schema", Code::V5101) };
    let verdict = judge.schema(key, body.unwrap_or(&Value::Null)).and_then(|broken| reported(&broken));
    Outcome {
        actual: body.cloned(),
        expected: Ok(Value::String(key.to_owned())),
        verdict,
        code: Code::V5101,
        score: None,
    }
}

/// Holds when nothing is `broken`; otherwise fails with the first [`SHOWN`] reasons.
fn reported(broken: &[String]) -> Result<bool, String> {
    if broken.is_empty() {
        return Ok(true);
    }
    let shown = broken.iter().take(SHOWN).map(String::as_str).collect::<Vec<_>>().join("; ");
    let more = broken.len().saturating_sub(SHOWN);
    Err(if more == 0 { shown } else { format!("{shown} (and {more} more)") })
}

fn pending(message: &str, code: Code) -> Outcome {
    Outcome { actual: None, expected: Ok(Value::Null), verdict: Err(message.to_owned()), code, score: None }
}

/// An `expect.scores` entry (D1193, D1194): it reads `expected {"$gte":t}, got s`. A model
/// scorer's is left pending until its api answers (D1233), a plugin scorer's until its plugin
/// does (D1407).
fn score_check(judge: &Judge<'_>, matcher: &Matcher) -> Outcome {
    let Matcher::Score(spec) = matcher else { return pending("a score check holds one scorer", Code::V5146) };
    if spec.scorer.settles_later() {
        let message =
            if spec.plugin.is_some() { "the plugin scorer did not run" } else { "the model scorer did not run" };
        return pending(message, Code::V5146);
    }
    let (score, threshold) = crate::score::scored(judge, spec);
    let (verdict, code) = score_verdict(&score);
    Outcome {
        actual: Some(score.value.clone().map_or(Value::Null, Value::Number)),
        expected: Ok(threshold.map_or(Value::Null, |threshold| json!({"$gte": threshold}))),
        verdict,
        code,
        score: Some(score),
    }
}

/// Whether a score's check holds, and its code. Only an entry with a threshold and a weight that
/// is not 0 can fail its call: below the threshold with V5145, or with V5146 when its scorer
/// could not score (D1194). An `unknown` score never fails it, and warns with V5147 (D1247).
pub fn score_verdict(score: &Score) -> (Result<bool, String>, Code) {
    match score.verdict {
        Verdict::Unknown => (Ok(true), Code::V5147),
        _ if !score.gates => (Ok(true), Code::V5145),
        Verdict::Error => (Err(score.reason.clone()), Code::V5146),
        other => (Ok(other == Verdict::Pass), Code::V5145),
    }
}

/// The code a check reports: its own when it did not hold, and a warning's even when it did.
pub fn reported_code(passed: bool, code: Code) -> Option<String> {
    (!passed || code.default_severity() == Severity::Warning).then(|| code.to_string())
}

/// A unified diff of two objects or lists as pretty JSON; `None` for anything else.
pub fn diff(expected: &Value, actual: &Value) -> Option<String> {
    let structured = |value: &Value| value.is_object() || value.is_array();
    if !structured(expected) || !structured(actual) {
        return None;
    }
    let pretty = |value: &Value| serde_json::to_string_pretty(value).unwrap_or_default();
    let (expected, actual) = (pretty(expected), pretty(actual));
    Some(TextDiff::from_lines(&expected, &actual).unified_diff().header("expected", "actual").to_string())
}

/// What a check read, for its message: timings are milliseconds, rounded to two places (P7e).
fn shown(kind: CheckKind, actual: &Value) -> String {
    kind.readout(actual).unwrap_or_else(|| vc_template::preview(actual))
}

/// A check's `expect` key, the one its run label and its history row carry; a `custom` check
/// adds the function it names.
fn check_label(result: &CheckResult) -> String {
    let label = vc_model::check_label(result);
    match (result.kind, &result.target) {
        (CheckKind::Custom, Some(path)) => format!("{label}{}", vc_template::path_text(&path.segments)),
        _ => label,
    }
}

/// `expect.status: expected 2xx, got 404`, with the diff or the reason it could not be evaluated.
fn message(result: &CheckResult) -> String {
    let label = format!("expect.{}", check_label(result));
    if let Some(error) = &result.error {
        return format!("{label}: {error}");
    }
    let got = result.actual.as_ref().map_or_else(|| "nothing".to_owned(), |actual| shown(result.kind, actual));
    let expected =
        result.kind.expected_readout(&result.expected).unwrap_or_else(|| vc_template::preview(&result.expected));
    let message = format!("{label}: expected {expected}, got {got}");
    let message = match &result.score {
        Some(score) => format!("{message} ({})", score.reason),
        None => message,
    };
    match &result.diff {
        Some(diff) => format!("{message}\n{diff}"),
        None => message,
    }
}
