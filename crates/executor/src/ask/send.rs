//! Getting one text's rewrites (D1461–D1465): the input masked, the rewriter's request rendered in
//! its api's isolated scope, then the run's desk (one call per text per run), the verdict store
//! (sealed rewrites from an earlier run), the run's paraphrase budget, and the call through the
//! nested sender. Rewrites are kept for the next run only when all five came back; errors never are.

use serde_json::{Value, json};
use vc_interfaces::{VerdictKey, VerdictStore};
use vc_model::{ApiId, Program};

use super::Rewrites;
use super::desk::Turn;
use super::paraphrase::{self, Asked, PARAPHRASE_PROMPT_VERSION};
use crate::action::{Nested, Prepared};
use crate::score::{Booking, Budget, ModelScoring, versioned_key};

/// The rewrites of `asked`'s text from its api.
///
/// # Errors
///
/// Why there are none, naming the api: it is not in the program, its request did not render or
/// send, it answered other than 2xx, or the run's paraphrase budget is spent.
pub async fn rewrites(nested: &Nested, asked: &Asked) -> Result<Rewrites, String> {
    let api = api_id(nested.program(), &asked.api).ok_or_else(|| format!("`{}` is not an api", asked.api))?;
    let text = nested.redactor().masked_text(&asked.text).await;
    let prepared = nested.prepare(api, paraphrase::prompt(&text))?;
    let key = versioned_key(PARAPHRASE_PROMPT_VERSION, ("paraphrase", &asked.api), std::slice::from_ref(&prepared));
    let Some((_, desk)) = nested.scoring().and_then(ModelScoring::paraphrase) else {
        return fresh(nested, (prepared, key), text.len()).await;
    };
    match desk.ask(key).await {
        Turn::Done(done) => done.map(Rewrites::shared),
        Turn::Send(ticket) => {
            let got = fresh(nested, (prepared, key), text.len()).await;
            ticket.done(got.clone());
            got
        }
    }
}

/// The api whose full ID is `name`.
fn api_id(program: &Program, name: &str) -> Option<ApiId> {
    program.apis.keys().copied().find(|id| program.str(id.sym()) == Some(name))
}

/// The rewrites kept under `key` from an earlier run, else booked on the run's paraphrase budget
/// and asked of the api with `prepared`, and kept when whole.
async fn fresh(nested: &Nested, (prepared, key): (Prepared, VerdictKey), input: usize) -> Result<Rewrites, String> {
    let scoring = nested.scoring();
    let store = scoring.and_then(ModelScoring::verdicts);
    if let Some(kept) = recalled(store, &key) {
        return Ok(kept);
    }
    let budget = scoring.and_then(ModelScoring::paraphrase).map(|(budget, _)| budget);
    if let Some(Booking::Spent { reason, .. }) = booked(budget).await {
        return Err(format!("{reason}; raise `ai.budget.paraphrase`"));
    }
    let reply = nested.send(prepared).await?;
    if let Some(budget) = budget {
        budget.spend(reply.cost.unwrap_or(0));
    }
    let model = reply.answer.model.clone().or(reply.sent_model);
    let texts = paraphrase::rewrites(&reply.answer.text, input);
    let rewrites = Rewrites { texts, model, cost: reply.cost, cached: false };
    let whole = rewrites.texts.iter().all(Option::is_some);
    if let Some(store) = store.filter(|_| whole) {
        let record = nested.redactor().masked(rewrites.record()).await;
        drop(store.put(&key, &record));
    }
    Ok(rewrites)
}

/// One call booked on `budget`; `None` when rewrites are not counted.
async fn booked(budget: Option<&Budget>) -> Option<Booking> {
    Some(budget?.book(1).await)
}

/// The rewrites kept under `key`, marked cached; `None` on a miss or a record that is not one.
fn recalled(store: Option<&dyn VerdictStore>, key: &VerdictKey) -> Option<Rewrites> {
    let record = store?.get(key).ok()??;
    let texts = record.get("rewrites")?.as_array()?;
    let texts: Vec<Option<String>> = texts.iter().map(|text| text.as_str().map(str::to_owned)).collect();
    let model = record.get("model").and_then(Value::as_str).map(str::to_owned);
    Some(Rewrites { texts, model, cost: None, cached: true })
}

impl Rewrites {
    /// What the verdict store keeps: the rewrites and the model, sealed by the store (D1464).
    fn record(&self) -> Value {
        json!({"rewrites": self.texts, "model": self.model, "cost": self.cost})
    }

    /// The same rewrites, as another asker of the run sees them: cached, at no cost.
    fn shared(self) -> Self {
        Self { cost: None, cached: true, ..self }
    }
}
