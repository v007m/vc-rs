//! The asking pipes (D1448): each puts an [`Ask`] to the render's [`crate::Answers`].

use serde_json::Value;

use crate::Ask;
use crate::pipe_fns::{PipeArgs, text};

/// What a `paraphrase` gives when the render has no answer for it (V5159 in a run).
pub const NOT_ANSWERED: &str = "paraphrase is answered only for a call's request";

/// `paraphrase('<fileId#apiId>', n)`: rewrite `n` of the text, as the run's answers give it.
pub fn paraphrase(value: &Value, args: &PipeArgs<'_>) -> Result<Value, String> {
    text(value)?;
    let ask = Ask::new("paraphrase", args.args, value.clone());
    args.answers.answer(&ask).ok_or_else(|| NOT_ANSWERED.to_owned())
}
