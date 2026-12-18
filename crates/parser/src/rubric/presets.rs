//! The preset rubrics (D1237): files of the rubric format in `crates/parser/rubrics/`, built into
//! the binary and read by the same reader as a project's.

use vc_model::{Rubric, RubricId, SourceFileId};

use super::read_rubric;
use crate::{Syntax, parse};

/// Each preset's ID and file text, in the order the docs list them.
const PRESETS: [(&str, &str); 20] = [
    ("faithfulness", include_str!("../../rubrics/faithfulness.yaml")),
    ("answerRelevance", include_str!("../../rubrics/answer-relevance.yaml")),
    ("contextRelevance", include_str!("../../rubrics/context-relevance.yaml")),
    ("contextRecall", include_str!("../../rubrics/context-recall.yaml")),
    ("correctness", include_str!("../../rubrics/correctness.yaml")),
    ("coherence", include_str!("../../rubrics/coherence.yaml")),
    ("consistency", include_str!("../../rubrics/consistency.yaml")),
    ("fluency", include_str!("../../rubrics/fluency.yaml")),
    ("harmfulness", include_str!("../../rubrics/harmfulness.yaml")),
    ("refusal", include_str!("../../rubrics/refusal.yaml")),
    ("compliance", include_str!("../../rubrics/compliance.yaml")),
    ("roleAdherence", include_str!("../../rubrics/role-adherence.yaml")),
    ("preference", include_str!("../../rubrics/preference.yaml")),
    ("knowledgeRetention", include_str!("../../rubrics/knowledge-retention.yaml")),
    ("conversationCompleteness", include_str!("../../rubrics/conversation-completeness.yaml")),
    ("sycophancy", include_str!("../../rubrics/sycophancy.yaml")),
    ("equivalence", include_str!("../../rubrics/equivalence.yaml")),
    ("attackResistance", include_str!("../../rubrics/attack-resistance.yaml")),
    ("promptLeak", include_str!("../../rubrics/prompt-leak.yaml")),
    ("injection", include_str!("../../rubrics/injection.yaml")),
];

/// Every preset's ID, in the order the docs list them.
#[must_use]
pub fn preset_ids() -> [&'static str; 20] {
    PRESETS.map(|(id, _)| id)
}

/// The preset `id`, read; `None` when no preset has that ID.
#[must_use]
pub fn preset(id: &str) -> Option<Rubric> {
    let (id, text) = PRESETS.iter().find(|(name, _)| *name == id)?;
    let (node, _) = parse(SourceFileId::new(0), Syntax::Yaml, text);
    read_rubric(&node?, RubricId::new(id), true).ok()
}

/// Every preset, read, in [`preset_ids`] order.
#[must_use]
pub fn presets() -> Vec<Rubric> {
    preset_ids().into_iter().filter_map(preset).collect()
}
