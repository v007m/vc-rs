//! Masking a summary (D1318): its cell labels, group names and categories come from vars and
//! example rows, and its failure quotes them, so each is masked as output text is.

use vc_model::{CellSummary, SummaryPart, SummaryResult};

use crate::mask::Masking;

/// `summary` with the built-in masking, then the rules.
pub async fn masked(masking: &Masking<'_>, mut summary: SummaryResult) -> SummaryResult {
    for cell in &mut summary.cells {
        mask_cell(masking, cell).await;
    }
    if let Some(failure) = summary.failure.as_mut() {
        failure.message = masking.text(&failure.message).await;
    }
    summary
}

async fn mask_cell(masking: &Masking<'_>, cell: &mut CellSummary) {
    cell.label = masking.text(&cell.label).await;
    let parts = cell.entries.iter_mut().flat_map(|entry| entry.groups.iter_mut().chain(entry.shares.iter_mut()));
    for part in parts.collect::<Vec<&mut SummaryPart>>() {
        part.name = masking.text(&part.name).await;
    }
}

#[cfg(test)]
#[path = "summary_mask_tests.rs"]
mod tests;
