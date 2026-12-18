//! Masking a conversation (D1367): its texts, tool arguments, results and errors come from the
//! model, the tools and the test's vars, so each is masked as a body is, by the known secrets,
//! `redact.fields` and the rules. The tool names, model and finish reasons the model sent are
//! masked as texts too, since a model can be made to name a secret (D1386). Stop word, counts,
//! usage and cost stay.

use vc_model::{ToolRecord, Transcript, TranscriptTurn};

use crate::mask::Masking;

/// `transcript` with the built-in masking, then the rules.
pub async fn masked(masking: &Masking<'_>, mut transcript: Transcript) -> Transcript {
    if let Some(opening) = transcript.opening.as_mut() {
        *opening = masking.text(opening).await;
    }
    for turn in &mut transcript.turns {
        mask_turn(masking, turn).await;
    }
    transcript
}

async fn mask_turn(masking: &Masking<'_>, turn: &mut TranscriptTurn) {
    turn.text = masking.text(&turn.text).await;
    for word in [turn.model.as_mut(), turn.finish_reason.as_mut()].into_iter().flatten() {
        *word = masking.text(word).await;
    }
    if let Some(user) = turn.user.as_mut() {
        user.text = masking.text(&user.text).await;
    }
    for tool in &mut turn.tools {
        mask_tool(masking, tool).await;
    }
}

async fn mask_tool(masking: &Masking<'_>, tool: &mut ToolRecord) {
    tool.name = masking.text(&tool.name).await;
    tool.args = masking.value(tool.args.take()).await;
    tool.result = masking.value(tool.result.take()).await;
    if let Some(error) = tool.error.as_mut() {
        *error = masking.text(error).await;
    }
}

#[cfg(test)]
#[path = "transcript_mask_tests.rs"]
mod tests;
