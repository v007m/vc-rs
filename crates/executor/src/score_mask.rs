//! Masking a score (D1172): its reason and its detail are output like a check's values, so every
//! secret value, hidden field and rule match in them is masked; its other fields are the
//! scorer's and the entry's own.

use vc_model::Score;

use crate::mask::{Masking, Masks};

/// `score` with the built-in masking.
pub fn masked(masks: &Masks, score: Score) -> Score {
    let reason = masks.without_values(&score.reason);
    Score { reason, raw: masks.value(score.raw), ..score }
}

/// `score` with the built-in masking, then the rules.
pub async fn masked_whole(masking: &Masking<'_>, score: Score) -> Score {
    let reason = masking.text(&score.reason).await;
    Score { reason, raw: masking.value(score.raw).await, ..score }
}

#[cfg(test)]
#[path = "score_mask_tests.rs"]
mod tests;
