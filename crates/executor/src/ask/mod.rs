//! Asking pipes at run time (D1448, D1462): a call marked `asks` renders its request collecting
//! what its `paraphrase` pipes ask, gets each rewrite, and renders again, for up to
//! [`MAX_ROUNDS`] rounds, since a rewrite can feed another. A round that asks nothing new ends
//! the loop; one past the last fails the call (V5159). The answers then bind every later render
//! of the action. This is I/O inside the action, as auth is; no orchestrator takes part.

mod answers;
mod desk;
mod paraphrase;
mod send;

pub use answers::AskMemo;
pub use desk::Desk;
#[cfg(test)]
pub use paraphrase::REWRITE_OPENING;

use serde_json::Value;
use vc_template::Ask;

use crate::action::Nested;

/// The most render-and-ask rounds an action makes.
pub const MAX_ROUNDS: usize = 3;

/// The pipe whose questions this module answers.
const PARAPHRASE: &str = "paraphrase";

/// One text's rewrites, by number (`None` where the rewriter gave none), with the model that
/// wrote them, what they cost and whether they came from the cache or another asker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrites {
    pub texts: Vec<Option<String>>,
    pub model: Option<String>,
    pub cost: Option<u64>,
    pub cached: bool,
}

/// The answers to every question `collect` finds, round by round. `collect` renders the call's
/// request once with the memo it is given, which collects, and gives back what was asked that
/// had no answer.
///
/// # Errors
///
/// Why a question has no answer, or that the rounds ran out.
pub async fn rounds(nested: &Nested, mut collect: impl FnMut(AskMemo) -> Vec<Ask> + Send) -> Result<AskMemo, String> {
    let mut memo = AskMemo::default();
    for _ in 0..MAX_ROUNDS {
        let asked = collect(memo.collecting());
        if asked.is_empty() {
            return Ok(memo.answering());
        }
        for ask in asked {
            let answer = answer(nested, &ask).await?;
            memo.give(ask, answer);
        }
    }
    if collect(memo.collecting()).is_empty() {
        return Ok(memo.answering());
    }
    Err(format!("the request still asks for rewrites after {MAX_ROUNDS} rounds; does a rewrite feed itself?"))
}

/// The answer to `ask`: the rewrite it names.
async fn answer(nested: &Nested, ask: &Ask) -> Result<Value, String> {
    if ask.pipe != PARAPHRASE {
        return Err(format!("the run answers no `{}` pipe", ask.pipe));
    }
    let asked = paraphrase::Asked::of(ask)?;
    let rewrites = send::rewrites(nested, &asked).await?;
    paraphrase::picked(&rewrites.texts, asked.variant)
        .map(Value::String)
        .map_err(|why| format!("`{}`: {why}", asked.api))
}
