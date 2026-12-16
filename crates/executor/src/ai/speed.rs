//! How fast an `ai` api answered (D1175): a stream's token timings, read from when each message
//! arrived and what it carried, and the output rate. Each is null where it cannot be told: no
//! token, a single one, or no output count.

use std::time::Duration;

use serde_json::{Map, Value, json};
use vc_model::Exchange;

use super::{AiMark, AiStreamed};

/// When a stream's tokens arrived, as offsets from the request's start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TokenTimes {
    /// The first reasoning or answer token: `timing.firstToken`.
    first: Option<Duration>,
    /// The first answer token: `timing.firstAnswerToken`.
    first_answer: Option<Duration>,
    /// The last token of either kind.
    last: Option<Duration>,
}

impl TokenTimes {
    /// The times of the messages of `exchange` that `marks` marks, mark `i` being message `i`'s.
    fn of(marks: &[AiMark], exchange: &Exchange) -> Self {
        let mut times = Self::default();
        for (mark, message) in marks.iter().zip(&exchange.messages) {
            if *mark == AiMark::Nothing {
                continue;
            }
            let _: &mut Duration = times.first.get_or_insert(message.at);
            if *mark == AiMark::Answer {
                let _: &mut Duration = times.first_answer.get_or_insert(message.at);
            }
            times.last = Some(message.at);
        }
        times
    }

    /// The mean gap between the `output` tokens after the first: `timing.perToken`.
    fn per_token(self, output: Option<u64>) -> Option<Duration> {
        self.span(output).map(|(span, gaps)| span / gaps)
    }

    /// The output tokens a second after the first token: `rate.outputTokens`; null too when
    /// they all came at once.
    fn rate(self, output: Option<u64>) -> Option<f64> {
        let (span, gaps) = self.span(output)?;
        (!span.is_zero()).then(|| f64::from(gaps) / span.as_secs_f64())
    }

    /// The time from the first token to the last and the gaps between `output` tokens, when
    /// there are two or more.
    fn span(self, output: Option<u64>) -> Option<(Duration, u32)> {
        let gaps = u32::try_from(output?.checked_sub(1)?).ok().filter(|gaps| *gaps > 0)?;
        Some((self.last?.checked_sub(self.first?)?, gaps))
    }

    /// `timing` with the token timings, in milliseconds, or null.
    fn insert(self, timing: &mut Map<String, Value>, output: Option<u64>) {
        let per_token = self.per_token(output);
        let phases = [("firstToken", self.first), ("firstAnswerToken", self.first_answer), ("perToken", per_token)];
        for (phase, time) in phases {
            drop(timing.insert(phase.to_owned(), time.map_or(Value::Null, millis)));
        }
    }
}

/// Adds `rate` to an `ai` api's `root` and, when it read a stream, the token timings to its
/// `timing`; `read` is the answer, when the response fit its format. A whole body's rate is
/// its output tokens over `timing.total`.
pub fn add_speed(root: &mut Value, exchange: &Exchange, read: Option<&AiStreamed>) {
    let output = read.and_then(|read| read.answer.usage.output_tokens);
    let rate = if root.get("messages").is_some() {
        let times = read.map(|read| TokenTimes::of(&read.marks, exchange)).unwrap_or_default();
        if let Some(timing) = root.get_mut("timing").and_then(Value::as_object_mut) {
            times.insert(timing, output);
        }
        times.rate(output)
    } else {
        whole_rate(output, exchange.timing.total)
    };
    if let Some(object) = root.as_object_mut() {
        drop(object.insert("rate".to_owned(), json!({ "outputTokens": rate })));
    }
}

/// `output` tokens a second over `total`; null without a count or a time.
fn whole_rate(output: Option<u64>, total: Duration) -> Option<f64> {
    let tokens = u32::try_from(output?).ok().map(f64::from)?;
    (!total.is_zero()).then(|| tokens / total.as_secs_f64())
}

fn millis(time: Duration) -> Value {
    json!(time.as_secs_f64() * 1000.0)
}

#[cfg(test)]
#[path = "speed_tests.rs"]
mod tests;
