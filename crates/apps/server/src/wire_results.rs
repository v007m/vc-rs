//! A run's results in their wire form (C6c): an exchange, a check, a finished test and a failure,
//! as `vibranium.results.v1` carries them in the `Run` stream. The run's redactor masked them
//! before they reached the feed; nothing here adds a value the run did not send.

use vc_contracts::millis;
use vc_contracts::results::v1 as results;
use vc_engine::{
    ActionId, Bodies, CheckResult, Exchange, Failure, Names, Origin, SummaryResult, TestResult, Transcript,
    check_parts, cut_body,
};

use crate::wire_diagnostics;

/// `exchange`, which `action` made. Its bodies are sent only with `history.bodies: all`, each cut
/// to `history.maxBodySize` as the history cuts it, so one large body cannot outgrow the stream's
/// envelope; `body_truncated` says if either was. With `none` or `failures` both are left empty,
/// as the history stores a body it does not keep: whether an exchange failed is known only once
/// its action or test ends, so the bodies `failures` keeps come from the stored run (`GetRun`).
pub fn exchange(names: &Names, action: ActionId, exchange: &Exchange) -> results::Exchange {
    let (request, response) = (&exchange.request, &exchange.response);
    let history = names.program().config.history;
    let max = (history.bodies == Bodies::All).then(|| history.max_body());
    let (request_body, request_cut) = max.map_or((None, false), |max| cut_body(&request.body, max));
    let (response_body, response_cut) = max.map_or((None, false), |max| cut_body(&response.body, max));
    let (method, url) = request.shown();
    results::Exchange {
        action: names.action(action),
        api: names.api_of(action),
        method: method.to_owned(),
        url,
        status: Some(u32::from(response.status.as_u16())),
        timing: Some(exchange.timing.into()),
        request_headers: headers(request.headers.iter()),
        response_headers: headers(response.headers.iter()),
        request_body: request_body.map(String::into_bytes).unwrap_or_default(),
        response_body: response_body.map(String::into_bytes).unwrap_or_default(),
        body_truncated: request_cut || response_cut,
        wire_size: response.wire_size,
        connection_reused: exchange.connection.reused,
        protocol: results::Protocol::from(exchange.connection.protocol).into(),
        asked: Vec::new(),
    }
}

/// A looped call's conversation (D1368). Its texts, arguments and results are sent only with
/// `history.bodies: all`, as an exchange's bodies are: they hold what the bodies hold (D1367).
pub fn transcript(bodies: Bodies, transcript: &Transcript) -> results::Transcript {
    if bodies == Bodies::All {
        return results::Transcript::from(transcript);
    }
    results::Transcript::from(&transcript.clone().without_texts())
}

/// Header pairs as they were sent; a value that is not UTF-8 is shown lossily.
fn headers<K: AsRef<str>, V: AsRef<[u8]>>(pairs: impl Iterator<Item = (K, V)>) -> Vec<results::Header> {
    let header = |(name, value): (K, V)| results::Header {
        name: name.as_ref().to_owned(),
        value: String::from_utf8_lossy(value.as_ref()).into_owned(),
    };
    pairs.map(header).collect()
}

/// `check`, with where it was written and its expected and actual values as JSON text.
pub fn check(names: &Names, check: &CheckResult) -> results::Check {
    results::Check {
        kind: results::CheckKind::from(check.kind).into(),
        target: check_parts(check).1,
        origin: origin(names, check.origin),
        span: Some(wire_diagnostics::span(&names.program().files, check.span)),
        passed: check.passed,
        expected: check.expected.to_string(),
        actual: check.actual.as_ref().map(ToString::to_string),
        diff: check.diff.clone(),
        error: check.error.clone(),
        code: check.code.clone(),
        score: check.score.as_ref().map(results::Score::from),
    }
}

/// Where an expectation was written, as the reporters show it: `api users#create`,
/// `test users.crud#getsUser`, `action createUser`.
fn origin(names: &Names, origin: Origin) -> String {
    match origin {
        Origin::Api(api) => format!("api {}", names.text(api.sym())),
        Origin::Test(test) => format!("test {}", names.test(test)),
        Origin::Action(action) => format!("action {}", names.action(action)),
    }
}

/// A finished test, timed by the executor. Its checks and exchanges came earlier in the stream
/// as their own events.
pub fn test(names: &Names, result: &TestResult) -> results::Test {
    let (example_row, repeat_index) = names.slot(result);
    results::Test {
        id: names.test(result.test).to_owned(),
        label: names.instance(result),
        example_row,
        repeat_index,
        status: results::TestStatus::from(result.status).into(),
        attempts: result.attempts,
        duration_ms: millis(result.duration),
        failure: result.failure.as_ref().map(|found| failure(names, found)),
        blocked_by: None,
        skip_reason: result.reason.clone(),
        reason: result.reason.clone(),
        checks: Vec::new(),
        exchanges: Vec::new(),
        cell: names.cell(result),
    }
}

/// A test's summary (D1323), its group and category names masked as the run sent them.
pub fn summary(names: &Names, summary: &SummaryResult) -> results::Summary {
    results::Summary {
        test: names.test(summary.test).to_owned(),
        status: results::SummaryStatus::from(summary.status).into(),
        cells: summary.cells.iter().map(results::CellSummary::from).collect(),
        failure: summary.failure.as_ref().map(|found| failure(names, found)),
        planned: summary.planned,
        ran: summary.ran,
        total: summary.scope.total,
        picked: summary.scope.picked,
        narrowed: summary.scope.narrowed,
    }
}

/// `failure`, with the action it names by its label.
pub fn failure(names: &Names, failure: &Failure) -> results::Failure {
    results::Failure {
        action: failure.action.map(|action| names.action(action)),
        code: failure.code.clone(),
        message: failure.message.clone(),
    }
}
