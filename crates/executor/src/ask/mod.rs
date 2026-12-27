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
use vc_model::AskedNote;
use vc_template::Ask;

use crate::action::Nested;

/// The most render-and-ask rounds an action makes.
pub const MAX_ROUNDS: usize = 3;

/// The pipe whose questions this module answers.
const PARAPHRASE: &str = "paraphrase";

/// The hex digits of a note's rewrites hash.
const HASH_DIGITS: usize = 12;

/// One text's rewrites, by number (`None` where the rewriter gave none), with the model that
/// wrote them, what they cost and whether they came from the cache or another asker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrites {
    pub texts: Vec<Option<String>>,
    pub model: Option<String>,
    pub cost: Option<u64>,
    pub cached: bool,
}

/// The answers to every question `collect` finds, round by round, besides those `memo` holds.
/// `collect` renders the call's request once with the memo it is given, which collects, and
/// gives back what was asked that had no answer.
///
/// # Errors
///
/// Why a question has no answer, or that the rounds ran out. The notes are one per answer, in the
/// order asked.
pub async fn rounds(
    nested: &Nested,
    mut memo: AskMemo,
    mut collect: impl FnMut(AskMemo) -> Vec<Ask> + Send,
) -> Result<(AskMemo, Vec<AskedNote>), String> {
    let mut notes = Vec::new();
    for _ in 0..MAX_ROUNDS {
        let asked = collect(memo.collecting());
        if asked.is_empty() {
            return Ok((memo.answering(), notes));
        }
        for ask in asked {
            let (answer, note) = answer(nested, &ask).await?;
            memo.give(ask, answer);
            notes.push(note);
        }
    }
    if collect(memo.collecting()).is_empty() {
        return Ok((memo.answering(), notes));
    }
    Err(format!("the request still asks for rewrites after {MAX_ROUNDS} rounds; does a rewrite feed itself?"))
}

/// The answer to `ask`, the rewrite it names, and the note reports keep of it (D1468).
async fn answer(nested: &Nested, ask: &Ask) -> Result<(Value, AskedNote), String> {
    if ask.pipe != PARAPHRASE {
        return Err(format!("the run answers no `{}` pipe", ask.pipe));
    }
    let asked = paraphrase::Asked::of(ask)?;
    let rewrites = send::rewrites(nested, &asked).await?;
    let picked = paraphrase::picked(&rewrites.texts, asked.variant).map_err(|why| format!("`{}`: {why}", asked.api))?;
    Ok((Value::String(picked), rewrites.note(&asked)))
}

impl Rewrites {
    /// The note of the rewrite `asked` picked from these.
    fn note(&self, asked: &paraphrase::Asked) -> AskedNote {
        let texts = serde_json::to_string(&self.texts).unwrap_or_default();
        AskedNote {
            pipe: PARAPHRASE.to_owned(),
            api: asked.api.clone(),
            model: self.model.clone(),
            variant: u32::try_from(asked.variant).unwrap_or(u32::MAX),
            cached: self.cached,
            cost: self.cost,
            rewrites_hash: blake3::hash(texts.as_bytes()).to_hex()[..HASH_DIGITS].to_owned(),
        }
    }
}
