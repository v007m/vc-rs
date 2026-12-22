//! The `vc-model` values the records carry, in their wire form. Counts past `u32::MAX` saturate;
//! durations become milliseconds.

use std::time::Duration;

use crate::results::v1 as wire;

impl From<vc_model::TestStatus> for wire::TestStatus {
    fn from(status: vc_model::TestStatus) -> Self {
        match status {
            vc_model::TestStatus::Passed => Self::Passed,
            vc_model::TestStatus::Failed => Self::Failed,
            vc_model::TestStatus::Blocked => Self::Blocked,
            vc_model::TestStatus::Flaky => Self::Flaky,
            vc_model::TestStatus::Skipped => Self::Skipped,
            vc_model::TestStatus::AllowedFailure => Self::AllowedFailure,
        }
    }
}

impl From<vc_model::RunStatus> for wire::RunStatus {
    fn from(status: vc_model::RunStatus) -> Self {
        match status {
            vc_model::RunStatus::Passed => Self::Passed,
            vc_model::RunStatus::Failed => Self::Failed,
            vc_model::RunStatus::Cancelled => Self::Cancelled,
        }
    }
}

impl From<vc_model::CheckKind> for wire::CheckKind {
    fn from(kind: vc_model::CheckKind) -> Self {
        match kind {
            vc_model::CheckKind::Status => Self::Status,
            vc_model::CheckKind::Header => Self::Header,
            vc_model::CheckKind::Schema => Self::Schema,
            vc_model::CheckKind::Match => Self::Match,
            vc_model::CheckKind::Equals => Self::Equals,
            vc_model::CheckKind::Size => Self::Size,
            vc_model::CheckKind::Timing => Self::Timing,
            vc_model::CheckKind::Cel => Self::Cel,
            vc_model::CheckKind::Custom => Self::Custom,
            vc_model::CheckKind::Errors => Self::Errors,
            vc_model::CheckKind::Messages => Self::Messages,
            vc_model::CheckKind::StatusMessage => Self::StatusMessage,
            vc_model::CheckKind::Trailer => Self::Trailer,
            vc_model::CheckKind::Error => Self::Error,
            vc_model::CheckKind::ExitCode => Self::ExitCode,
            vc_model::CheckKind::Stdout => Self::Stdout,
            vc_model::CheckKind::Stderr => Self::Stderr,
            vc_model::CheckKind::Ai => Self::Ai,
            vc_model::CheckKind::Rate => Self::Rate,
            vc_model::CheckKind::Score => Self::Score,
        }
    }
}

impl From<vc_model::Verdict> for wire::ScoreVerdict {
    fn from(verdict: vc_model::Verdict) -> Self {
        match verdict {
            vc_model::Verdict::Pass => Self::Pass,
            vc_model::Verdict::Fail => Self::Fail,
            vc_model::Verdict::Unknown => Self::Unknown,
            vc_model::Verdict::Error => Self::Error,
        }
    }
}

impl From<&vc_model::Score> for wire::Score {
    fn from(score: &vc_model::Score) -> Self {
        Self {
            scorer: score.scorer.clone(),
            value: score.value.as_ref().and_then(serde_json::Number::as_f64),
            verdict: wire::ScoreVerdict::from(score.verdict).into(),
            reason: score.reason.clone(),
            raw: score.raw.to_string(),
            threshold: score.threshold.as_ref().and_then(serde_json::Number::as_f64),
            weight: score.weight.as_f64().unwrap_or(1.0),
            gates: score.gates,
        }
    }
}

impl From<vc_model::HttpVersion> for wire::Protocol {
    fn from(protocol: vc_model::HttpVersion) -> Self {
        match protocol {
            vc_model::HttpVersion::Http1 => Self::Http1,
            vc_model::HttpVersion::Http2 => Self::Http2,
        }
    }
}

impl From<vc_model::Totals> for wire::Totals {
    fn from(totals: vc_model::Totals) -> Self {
        Self {
            passed: count(totals.passed),
            failed: count(totals.failed),
            blocked: count(totals.blocked),
            flaky: count(totals.flaky),
            skipped: count(totals.skipped),
            allowed_failures: count(totals.allowed_failures),
            summaries_failed: count(totals.summaries_failed),
        }
    }
}

impl From<&vc_model::AskedNote> for wire::Asked {
    fn from(note: &vc_model::AskedNote) -> Self {
        Self {
            pipe: note.pipe.clone(),
            api: note.api.clone(),
            model: note.model.clone(),
            variant: note.variant,
            cached: note.cached,
            cost: note.cost.map(vc_model::picodollars_usd),
            rewrites_hash: note.rewrites_hash.clone(),
        }
    }
}

impl From<vc_model::Timing> for wire::Timing {
    fn from(timing: vc_model::Timing) -> Self {
        Self {
            dns_ms: timing.dns.map(millis),
            connect_ms: timing.connect.map(millis),
            tls_ms: timing.tls.map(millis),
            first_byte_ms: millis(timing.first_byte),
            download_ms: millis(timing.download),
            total_ms: millis(timing.total),
        }
    }
}

/// The tags of `tags` a known namespace knows, in order, each with its registry title and link
/// (D1520); the others are left out.
#[must_use]
pub fn known_tags(tags: &[String]) -> Vec<wire::KnownTag> {
    let known = |tag: &String| {
        let link = vc_model::tag_link(tag)?;
        Some(wire::KnownTag { tag: tag.clone(), title: vc_model::tag_title(tag).map(str::to_owned), link })
    };
    tags.iter().filter_map(known).collect()
}

/// `n` as a wire count, saturating at `u32::MAX`.
#[must_use]
pub fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// `duration` in wire milliseconds.
#[must_use]
pub fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

#[cfg(test)]
#[path = "convert_tests.rs"]
mod tests;
