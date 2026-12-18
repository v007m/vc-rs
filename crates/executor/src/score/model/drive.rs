//! The async driver between a model scorer's two pure halves (D1232): each pending score is
//! asked, its calls are sent through its api, every sample's at once, its answers are read, and
//! its check is settled (D1233).

use serde_json::{Number, Value, json};
use tokio::task::JoinSet;
use vc_diagnostics::Code;
use vc_model::{ApiId, CheckResult, Failure};

use super::super::Scored;
use vc_interfaces::VerdictStore;

use super::pending::{Entry, Pending};
use super::{Asks, Booking, ModelInput, ModelScorer, ModelScoring, recall, settle};
use crate::action::{Prepared, Reply};
use crate::ai::usd;
use crate::{AiAnswer, AiUsage};

/// One entry about to be asked: its scorer and its name, its input, its api and the threshold
/// in force.
struct Asking<'a> {
    scorer: &'a dyn ModelScorer,
    name: &'a str,
    input: ModelInput<'a>,
    api: ApiId,
    threshold: f64,
}

impl Pending {
    /// Asks each model score's api in written order, then every plugin score's plugin at once
    /// (D1407), and settles each check in `results`, which [`crate::check::evaluate`] gave for
    /// the same checks; gives the warnings raised (V5148, V5149).
    pub async fn drive(self, results: &mut [CheckResult]) -> Vec<Failure> {
        let mut warnings = Vec::new();
        for entry in &self.entries {
            let (judged, threshold) = self.scored(entry).await;
            let Some(result) = results.get_mut(entry.at) else { continue };
            let label = vc_model::check_label(result);
            warnings.extend(judged.refused.as_deref().map(|reason| spent(&label, reason)));
            warnings.extend(unweighed(&label, &judged.scored));
            settle::settle(result, &entry.spec, (judged.scored, threshold));
        }
        let asker = self.asker();
        warnings.extend(asker.drive(self.plugins, results).await);
        warnings
    }

    /// What `entry`'s scorer makes of its answers, and the threshold in force; `error` when it
    /// cannot be asked or a call fails.
    async fn scored(&self, entry: &Entry) -> (Judged, f64) {
        let asking = match self.asking(entry) {
            Ok(asking) => asking,
            Err(why) => return (Judged::from(Scored::Error(why)), f64::NAN),
        };
        let judged = match asking.scorer.ask(&asking.input) {
            Ok(asks) => self.answered(&asking, &asks).await,
            Err(why) => Judged::from(Scored::Error(why)),
        };
        (judged, asking.threshold)
    }

    fn asking<'a>(&'a self, entry: &'a Entry) -> Result<Asking<'a>, String> {
        let read = entry.read.as_ref().map_err(Clone::clone)?;
        let scoring = self.nested.scoring().ok_or("model scorers are not set up")?;
        let name = entry.spec.scorer.key();
        let scorer = scoring.scorers().get(name).ok_or_else(|| format!("no model scorer is registered as `{name}`"))?;
        let model = entry.spec.model.as_ref().ok_or("the score names no api")?;
        let rubric = model.rubric.as_ref().and_then(|id| self.nested.program().rubrics.get(id));
        let input = ModelInput::new(&read.of, &read.config, rubric);
        let written = entry.spec.threshold.as_ref().and_then(Number::as_f64);
        let threshold = written.unwrap_or_else(|| scorer.default_threshold(&input));
        Ok(Asking { scorer, name, input, api: model.api, threshold })
    }

    /// The scorer's reading of the answers to `asks`, with what the calls tell (D1270): the
    /// verdict kept for the same requests when there is one (D1245), else the calls booked on
    /// the run's budget (D1246) and sent, and the verdict kept for the next run. A load run's
    /// scores are `unknown`, with no call (D1250).
    async fn answered(&self, asking: &Asking<'_>, asks: &Asks) -> Judged {
        let label = self.nested.label(asking.api);
        if self.scoring().is_some_and(ModelScoring::load) {
            return Judged::from(unjudged(asking.name, "model scores are not judged in a load run", &label));
        }
        let prepared = match self.prepared(asking.api, asks).await {
            Ok(prepared) => prepared,
            Err(why) => return Judged::from(Scored::Error(why)),
        };
        let key = recall::key((asking.name, &label), &prepared);
        if let Some(kept) = recall::recalled(self.verdicts(), &key) {
            return Judged::from(kept);
        }
        if let Booking::Spent { reason, first } = self.booked(prepared.len()).await {
            let refused = first.then(|| reason.clone());
            return Judged { scored: over_budget(unjudged(asking.name, &reason, &label)), refused };
        }
        let scored = self.judged(asking, prepared, &label).await;
        recall::remember(self.verdicts(), &key, (&scored, self.nested.redactor())).await;
        Judged::from(scored)
    }

    /// The scorer's reading of the answers to `prepared`, with what the calls tell.
    async fn judged(&self, asking: &Asking<'_>, prepared: Vec<Prepared>, label: &str) -> Scored {
        let replies = match self.sent(prepared).await {
            Ok(replies) => replies,
            Err(why) => return Scored::Error(why),
        };
        let answers: Vec<AiAnswer> = replies.iter().map(|reply| reply.answer.clone()).collect();
        detailed(asking.scorer.read(&asking.input, &answers), label, &replies)
    }

    /// `calls` booked on the run's budget; booked when calls are not counted.
    async fn booked(&self, calls: usize) -> Booking {
        match self.scoring().and_then(ModelScoring::budget) {
            Some(budget) => budget.book(calls).await,
            None => Booking::Booked,
        }
    }

    /// The run's model scoring; `None` when the host set none up.
    const fn scoring(&self) -> Option<&ModelScoring> {
        self.nested.scoring()
    }

    /// The run's verdict cache; `None` when it keeps none.
    fn verdicts(&self) -> Option<&dyn VerdictStore> {
        self.scoring().and_then(ModelScoring::verdicts)
    }

    /// Every call `asks` makes, sample by sample (D1241), each prompt masked again, by the rules
    /// too, before it renders (D1244).
    ///
    /// # Errors
    ///
    /// The first call, in order, that did not render.
    async fn prepared(&self, api: ApiId, asks: &Asks) -> Result<Vec<Prepared>, String> {
        let mut prepared = Vec::with_capacity(asks.calls());
        for prompt in (0..asks.samples).flat_map(|_| asks.prompts.iter()) {
            let prompt = self.nested.redactor().masked(prompt.clone()).await;
            prepared.push(self.nested.prepare(api, prompt)?);
        }
        Ok(prepared)
    }

    /// The replies to `prepared`, all sent at once, in order.
    ///
    /// # Errors
    ///
    /// The first call, in order, that got no answer.
    async fn sent(&self, prepared: Vec<Prepared>) -> Result<Vec<Reply>, String> {
        let mut calls = JoinSet::new();
        let count = prepared.len();
        for (at, call) in prepared.into_iter().enumerate() {
            let nested = self.nested.clone();
            drop(calls.spawn(async move { (at, nested.send(call).await) }));
        }
        let mut replies = Vec::with_capacity(count);
        let budget = self.scoring().and_then(ModelScoring::budget);
        while let Some(joined) = calls.join_next().await {
            let (at, reply) = joined.map_err(|error| format!("a model call stopped: {error}"))?;
            if let (Some(budget), Ok(reply)) = (budget, &reply) {
                budget.spend(reply.cost.unwrap_or(0));
            }
            replies.push((at, reply));
        }
        replies.sort_by_key(|(at, _)| *at);
        replies.into_iter().map(|(_, reply)| reply).collect()
    }
}

/// What an entry's scorer made of it, and the reason the run's budget first refused a score,
/// when it refused this one first (V5148).
pub(in crate::score) struct Judged {
    pub scored: Scored,
    pub refused: Option<String>,
}

impl From<Scored> for Judged {
    fn from(scored: Scored) -> Self {
        Self { scored, refused: None }
    }
}

/// An `unknown` that asked no model, for `reason`, with the api and no calls (D1247).
fn unjudged(scorer: &str, reason: &str, api: &str) -> Scored {
    let raw = json!({ scorer: {} });
    detailed(Scored::Unknown { reason: format!("unknown: {reason}"), raw }, api, &[])
}

/// `scored`, an `unknown` the run's budget refused, with `budgetSpent: true` in its block, which
/// the run summary counts (D1294).
pub(in crate::score) fn over_budget(mut scored: Scored) -> Scored {
    if let Scored::Unknown { raw, .. } = &mut scored {
        let block = raw.as_object_mut().and_then(|raw| raw.values_mut().next()).and_then(Value::as_object_mut);
        if let Some(block) = block {
            block.insert("budgetSpent".to_owned(), Value::Bool(true));
        }
    }
    scored
}

/// V5148, once a run: the budget is spent, so this and every later model or plugin score is `unknown`.
pub(in crate::score) fn spent(label: &str, reason: &str) -> Failure {
    let message = format!("expect.{label}: {reason}, so this and every later model or plugin score is unknown");
    Failure::new(message).with_code(Code::V5148.to_string())
}

/// `scored` with the api after its reason, and in its block of `raw` the api, the model, the
/// calls, whether it was cached, its cost and its tokens (D1248, D1270).
fn detailed(scored: Scored, api: &str, replies: &[Reply]) -> Scored {
    match scored {
        Scored::Value { score, reason, raw } => {
            Scored::Value { score, reason: format!("{reason} ({api})"), raw: with_calls(raw, api, replies) }
        }
        Scored::Unknown { reason, raw } => {
            Scored::Unknown { reason: format!("{reason} ({api})"), raw: with_calls(raw, api, replies) }
        }
        error @ Scored::Error(_) => error,
    }
}

/// `raw`, whose one block is the scorer's (`judge` or `embedding`), with what the calls tell.
fn with_calls(mut raw: Value, api: &str, replies: &[Reply]) -> Value {
    let model = replies.iter().find_map(|reply| reply.answer.model.clone().or_else(|| reply.sent_model.clone()));
    let cost = replies.iter().filter_map(|reply| reply.cost).reduce(u64::saturating_add);
    let tokens = |count: fn(&AiUsage) -> Option<u64>| {
        replies.iter().filter_map(|reply| count(&reply.answer.usage)).reduce(u64::saturating_add)
    };
    let block = raw.as_object_mut().and_then(|raw| raw.values_mut().next()).and_then(Value::as_object_mut);
    if let Some(block) = block {
        block.extend([
            ("api".to_owned(), json!(api)),
            ("model".to_owned(), json!(model)),
            ("calls".to_owned(), json!(replies.len())),
            ("cached".to_owned(), json!(false)),
            ("cost".to_owned(), cost.map_or(Value::Null, usd)),
            ("inputTokens".to_owned(), json!(tokens(|usage| usage.input_tokens))),
            ("outputTokens".to_owned(), json!(tokens(|usage| usage.output_tokens))),
        ]);
    }
    raw
}

/// V5149 when a judge asked for logprobs read an answer without them from its text (D1276).
fn unweighed(label: &str, scored: &Scored) -> Option<Failure> {
    let (Scored::Value { raw, .. } | Scored::Unknown { raw, .. }) = scored else { return None };
    let missing = raw.pointer("/judge/logprobs").and_then(Value::as_str) == Some("missing");
    let message = format!(
        "expect.{label}: the judge was asked for logprobs and answered without them, so its verdict is read from its text"
    );
    missing.then(|| Failure::new(message).with_code(Code::V5149.to_string()))
}

#[cfg(test)]
#[path = "drive_tests.rs"]
mod tests;
