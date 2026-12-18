//! A plugin score's verdict cache key (D1408): the plugin, the integrity `vibranium.lock`
//! approved, the scorer and the masked params it is sent, so a changed plugin never reads an
//! older one's verdicts. Keeping and reading verdicts back is the model scores' own
//! ([`crate::score::model`]'s `recall`), whose `cached` mark lands on the `plugin` block.

use serde_json::Value;
use vc_interfaces::VerdictKey;

use super::ScorerPlugin;

/// The params key that changes with the manifest's `timeout`, never with what is scored.
const TIMEOUT: &str = "timeoutMs";

/// blake3 of the plugin's ID, its integrity, the scorer and `params` without `timeoutMs`, each
/// length-prefixed. The store keys it again with the cache secret.
pub fn key(scorer: &ScorerPlugin, params: &Value) -> VerdictKey {
    let mut hasher = blake3::Hasher::new_derive_key("vibranium plugin verdict key v1");
    let mut part = |bytes: &[u8]| {
        hasher.update(&u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes()).update(bytes);
    };
    let mut sent = params.clone();
    if let Some(params) = sent.as_object_mut() {
        drop(params.remove(TIMEOUT));
    }
    let id = &scorer.host().manifest().id;
    for text in [id.as_str(), scorer.integrity(), scorer.decl().name.as_str(), sent.to_string().as_str()] {
        part(text.as_bytes());
    }
    VerdictKey::new(*hasher.finalize().as_bytes())
}

#[cfg(test)]
#[path = "recall_tests.rs"]
mod tests;
