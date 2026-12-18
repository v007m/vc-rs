//! A load run's report on the wire (D678), as `vc load --json` gives it.

use vc_contracts::engine::v1 as wire;
use vc_engine::{ErrorKind, LoadAi, LoadBreach, LoadEnding, LoadReport, LoadScore, LoadTestReport};

/// `report` on the wire.
pub fn load_report(report: LoadReport) -> wire::LoadReport {
    let LoadReport { exit, scenario, name, ending, seconds, iterations, errors, rps, .. } = report;
    let iterations_per_second = report.iterations_per_second;
    let (p50_ms, p90_ms, p95_ms, p99_ms, max_ms) =
        (report.p50_ms, report.p90_ms, report.p95_ms, report.p99_ms, report.max_ms);
    wire::LoadReport {
        exit: u32::from(exit),
        scenario,
        name,
        ending: ended(ending).into(),
        seconds,
        iterations,
        errors,
        rps,
        p50_ms,
        p90_ms,
        p95_ms,
        p99_ms,
        max_ms,
        breaches: report.breaches.into_iter().map(breach).collect(),
        tests: report.tests.into_iter().map(test).collect(),
        error_kinds: report.error_kinds.into_iter().map(error_kind).collect(),
        blocked: report.blocked,
        run: report.run_id,
        seed: report.seed,
        notices: report.notices,
        iterations_per_second,
        ai: report.ai.as_ref().map(ai),
    }
}

/// How the run ended on the wire; an ending this server does not know is unspecified.
const fn ended(ending: LoadEnding) -> wire::LoadEnding {
    match ending {
        LoadEnding::Finished => wire::LoadEnding::Finished,
        LoadEnding::Aborted => wire::LoadEnding::Aborted,
        LoadEnding::Cancelled => wire::LoadEnding::Cancelled,
        LoadEnding::Blocked => wire::LoadEnding::Blocked,
        _ => wire::LoadEnding::Unspecified,
    }
}

fn breach(breach: LoadBreach) -> wire::LoadBreach {
    let LoadBreach { metric, test, actual, unit, limit, shown, .. } = breach;
    wire::LoadBreach { metric, test, actual, unit, limit_json: limit.to_string(), shown }
}

fn test(test: LoadTestReport) -> wire::LoadTestReport {
    let LoadTestReport {
        test,
        iterations,
        errors,
        rps,
        iterations_per_second,
        p50_ms,
        p90_ms,
        p95_ms,
        p99_ms,
        max_ms,
        ai: calls,
        scores,
        ..
    } = test;
    wire::LoadTestReport {
        test,
        iterations,
        errors,
        rps,
        p50_ms,
        p90_ms,
        p95_ms,
        p99_ms,
        max_ms,
        iterations_per_second,
        ai: calls.as_ref().map(ai),
        scores: scores.into_iter().map(score).collect(),
    }
}

/// The calls to `ai` apis on the wire (D1394); a number no call had is absent.
fn ai(ai: &LoadAi) -> wire::LoadAi {
    let [first_token_p50_ms, first_token_p95_ms, first_token_p99_ms] =
        ai.first_token_ms.map(|at| at.map(Some)).unwrap_or_default();
    let output = (ai.output_token_calls > 0).then_some((ai.output_tokens, ai.output_tokens_per_second));
    wire::LoadAi {
        calls: ai.calls,
        first_token_p50_ms,
        first_token_p95_ms,
        first_token_p99_ms,
        first_token_calls: ai.first_token_calls,
        per_token_p95_ms: ai.per_token_p95_ms,
        per_token_calls: ai.per_token_calls,
        output_tokens: output.map(|(tokens, _)| tokens),
        output_tokens_per_second: output.map(|(_, per_second)| per_second),
        output_token_calls: ai.output_token_calls,
        cost: ai.cost_usd(),
        priced_calls: ai.priced_calls,
    }
}

fn score(score: LoadScore) -> wire::LoadScore {
    let LoadScore { label, samples, mean, percentiles, pass_rate, unknown, .. } = score;
    let [p50, p95, p99] = percentiles.map(|at| at.map(Some)).unwrap_or_default();
    wire::LoadScore { label, samples, mean, p50, p95, p99, pass_rate, unknown }
}

fn error_kind(kind: ErrorKind) -> wire::LoadErrorKind {
    let ErrorKind { api, test, status, code, count, .. } = kind;
    wire::LoadErrorKind { api, test, status: status.map(u32::from), code, count }
}

#[cfg(test)]
#[path = "wire_load_tests.rs"]
mod tests;
