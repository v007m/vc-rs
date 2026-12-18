//! A stream call's answer (D425): its exchange, its `exchange` items and the failed `messages`
//! check, if any.

use serde_json::Value;
use vc_diagnostics::Code;
use vc_model::{CheckKind, CheckResult, Exchange, Failure, Origin, SourceSpan};

use super::{Answer, Ended, Session, Unmet, object};
use crate::check::Judge;

impl Ended {
    fn reason(&self) -> String {
        match self {
            Self::Done | Self::Refused(_) => "the exchange ended".to_owned(),
            Self::Failed(failure) => failure.message.clone(),
            Self::Closed => "the stream closed".to_owned(),
            Self::Dropped(error) => format!("the connection dropped ({error})"),
            Self::Unresumed(reason) => format!("the reconnect failed ({reason})"),
            Self::TimedOut(limit) => format!("the {} time limit passed", vc_model::Duration::new(*limit)),
        }
    }
}

impl Session<'_> {
    /// The call's answer: the head with every message, the `exchange` items and the failure.
    pub(super) fn answer(self, judge: &Judge<'_>, (head, ended): (Exchange, Ended)) -> Answer {
        let failed = match ended {
            Ended::Refused(reason) => self.refused(&head, &reason),
            Ended::Failed(failure) => Some(self.failure(failure)),
            ended => self.unmet(judge, &ended),
        };
        let mut exchange = Exchange { messages: self.messages, ..head };
        if !self.trailers.is_empty() {
            exchange.response.trailers = self.trailers;
        }
        Answer { exchange, items: Some(self.items), checks: failed.into_iter().collect(), conversed: None, read: None }
    }

    /// V5131 at the first `receive`; with none, at the step, and only when the head itself
    /// succeeded, as a failed head already fails its status check.
    fn refused(&self, head: &Exchange, reason: &str) -> Option<CheckResult> {
        let receive = self.asked.items().iter().zip(&self.shapes).find(|(_, shape)| shape.send.is_none());
        let succeeded = self.asked.api.success_status().matches(head.response.status.as_u16());
        let at = match receive {
            Some((item, _)) => (self.asked.origin(), item.span),
            None if succeeded => (Origin::Action(self.asked.action.0), self.asked.action.1.span),
            None => return None,
        };
        Some(failed(at, Some(Code::V5131.to_string()), format!("the stream did not open: {reason}")))
    }

    /// The failed `messages` check at the step for a failure after the stream opened, under
    /// the failure's own code (D425).
    fn failure(&self, failure: Failure) -> CheckResult {
        let at = (Origin::Action(self.asked.action.0), self.asked.action.1.span);
        failed(at, failure.code, failure.message)
    }

    /// V5130 at the `receive` still waiting, with what it expected and the messages since the
    /// last match.
    fn unmet(&self, judge: &Judge<'_>, ended: &Ended) -> Option<CheckResult> {
        let Unmet { item, entries, since } = self.cursor.unmet()?;
        let (written, shape) = (self.asked.items().get(item)?, self.shapes.get(item)?);
        let mut expected = entries.iter().filter_map(|&entry| shape.entries.get(entry));
        let mut expected = expected.by_ref().map(|matcher| judge.expected(matcher).unwrap_or_default());
        let reason = format!("no message matched before {}", ended.reason());
        let mut result = failed((self.asked.origin(), written.span), Some(Code::V5130.to_string()), reason);
        result.expected =
            if shape.grouped { Value::Array(expected.collect()) } else { expected.next().unwrap_or_default() };
        result.actual = Some(self.messages.get(since..).unwrap_or_default().iter().map(object).collect());
        Some(result)
    }
}

/// A failed messages check at `at`.
fn failed((origin, span): (Origin, SourceSpan), code: Option<String>, error: String) -> CheckResult {
    let (expected, actual, diff, target) = (Value::Null, None, None, None);
    CheckResult {
        kind: CheckKind::Messages,
        target,
        origin,
        span,
        passed: false,
        expected,
        actual,
        diff,
        error: Some(error),
        code,
        score: None,
    }
}
