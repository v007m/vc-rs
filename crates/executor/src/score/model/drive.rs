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
use super::{Asks, ModelInput, ModelScorer, ModelScoring, recall, settle};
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
    /// Asks each model score's api and settles its check in `results`, which
    /// [`crate::check::evaluate`] gave for the same checks; gives the warnings raised (V5149).
    pub async fn drive(self, results: &mut [CheckResult]) -> Vec<Failure> {
        let mut warnings = Vec::new();
        for entry in &self.entries {
            let (scored, threshold) = self.scored(entry).await;
            let Some(result) = results.get_mut(entry.at) else { continue };
            warnings.extend(unweighed(&vc_model::check_label(result), &scored));
            settle::settle(result, &entry.spec, (scored, threshold));
        }
        warnings
    }

    /// What `entry`'s scorer makes of its answers, and the threshold in force; `error` when it
    /// cannot be asked or a call fails.
    async fn scored(&self, entry: &Entry) -> (Scored, f64) {
        let asking = match self.asking(entry) {
            Ok(asking) => asking,
            Err(why) => return (Scored::Error(why), f64::NAN),
        };
        let scored = match asking.scorer.ask(&asking.input) {
            Ok(asks) => self.answered(&asking, &asks).await,
            Err(why) => Scored::Error(why),
        };
        (scored, asking.threshold)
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

    /// The scorer's reading of the answers to `asks`, with what the calls tell (D1270); the
    /// verdict kept for the same requests when there is one, else kept for the next run (D1245).
    async fn answered(&self, asking: &Asking<'_>, asks: &Asks) -> Scored {
        let prepared = match self.prepared(asking.api, asks).await {
            Ok(prepared) => prepared,
            Err(why) => return Scored::Error(why),
        };
        let label = self.nested.label(asking.api);
        let (key, verdicts) = (recall::key((asking.name, &label), &prepared), self.verdicts());
        if let Some(kept) = recall::recalled(verdicts, &key) {
            return kept;
        }
        let replies = match self.sent(prepared).await {
            Ok(replies) => replies,
            Err(why) => return Scored::Error(why),
        };
        let answers: Vec<AiAnswer> = replies.iter().map(|reply| reply.answer.clone()).collect();
        let scored = detailed(asking.scorer.read(&asking.input, &answers), &label, &replies);
        recall::remember(verdicts, &key, (&scored, self.nested.redactor())).await;
        scored
    }

    /// The run's verdict cache; `None` when it keeps none.
    fn verdicts(&self) -> Option<&dyn VerdictStore> {
        self.nested.scoring().and_then(ModelScoring::verdicts)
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
        while let Some(joined) = calls.join_next().await {
            replies.push(joined.map_err(|error| format!("a model call stopped: {error}"))?);
        }
        replies.sort_by_key(|(at, _)| *at);
        replies.into_iter().map(|(_, reply)| reply).collect()
    }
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
