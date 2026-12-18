//! The verdict cache's side of the driver (D1245): a score's key, from the requests it sends,
//! and its verdict kept and read back. Only a value or `unknown` is kept, masked; an `error`
//! never is. A cache that fails is a miss: the score is judged afresh.

use serde_json::{Value, json};
use vc_interfaces::{VerdictKey, VerdictStore};

use super::super::Scored;
use super::judge::PROMPT_VERSION;
use crate::Redactor;
use crate::action::Prepared;

/// blake3 of the prompt version, the scorer, the api's full ID, and each request's method, URL
/// and body, in order, then the lock integrity of the format plugin reading its answer when one
/// does (D1439), each length-prefixed. Headers, which carry the api's credentials, stay
/// out; the store keys it again with the cache secret.
pub fn key(named: (&str, &str), prepared: &[Prepared]) -> VerdictKey {
    versioned_key(PROMPT_VERSION, named, prepared)
}

/// [`key`] under a prompt `version` of another template: a rewriter's (D1464).
pub fn versioned_key(version: u32, (scorer, api): (&str, &str), prepared: &[Prepared]) -> VerdictKey {
    let mut hasher = blake3::Hasher::new_derive_key("vibranium verdict key v1");
    let mut part = |bytes: &[u8]| {
        hasher.update(&u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes()).update(bytes);
    };
    for text in [version.to_string().as_str(), scorer, api] {
        part(text.as_bytes());
    }
    for (request, integrity) in prepared.iter().map(|prepared| (prepared.request(), prepared.integrity())) {
        part(request.method.as_str().as_bytes());
        part(request.uri.to_string().as_bytes());
        part(&request.body);
        if let Some(integrity) = integrity {
            part(integrity.as_bytes());
        }
    }
    VerdictKey::new(*hasher.finalize().as_bytes())
}

/// The verdict kept under `key`, marked `cached`; `None` on a miss.
pub fn recalled(verdicts: Option<&dyn VerdictStore>, key: &VerdictKey) -> Option<Scored> {
    let mut record = verdicts?.get(key).ok()??;
    let reason = record.get("reason")?.as_str()?.to_owned();
    let raw = cached(record.get_mut("raw").map(Value::take)?);
    match record.get("score")? {
        Value::Null => Some(Scored::Unknown { reason, raw }),
        value => Some(Scored::Value { score: value.as_f64()?, reason, raw }),
    }
}

/// Keeps `scored` under `key`, masked as an event's values are; an `error` is never kept.
pub async fn remember(store: Option<&dyn VerdictStore>, key: &VerdictKey, (scored, redactor): (&Scored, &Redactor)) {
    let record = match scored {
        Scored::Value { score, reason, raw } => json!({"score": score, "reason": reason, "raw": raw}),
        Scored::Unknown { reason, raw } => json!({"score": null, "reason": reason, "raw": raw}),
        Scored::Error(_) => return,
    };
    if let Some(store) = store {
        drop(store.put(key, &redactor.masked(record).await));
    }
}

/// `raw` with its scorer's block marked `cached`.
fn cached(mut raw: Value) -> Value {
    let block = raw.as_object_mut().and_then(|raw| raw.values_mut().next()).and_then(Value::as_object_mut);
    if let Some(block) = block {
        block.insert("cached".to_owned(), Value::Bool(true));
    }
    raw
}

#[cfg(test)]
#[path = "recall_tests.rs"]
mod tests;
