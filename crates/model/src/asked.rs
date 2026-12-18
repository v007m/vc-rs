//! What a call's asking pipes got (D1468): one note per answer, on the call's exchange, so a
//! report shows which rewriter wrote the text sent, at what cost, and whether two runs sent the
//! same rewrites.

use serde::{Deserialize, Serialize};

/// One answer an asking pipe got for a call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct AskedNote {
    /// The pipe: `paraphrase`.
    pub pipe: String,
    /// The rewriter api's full ID: `rewriters#mini`.
    pub api: String,
    /// The model that wrote it, as the rewriter's answer or request named it; masked as a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The rewrite picked, from 1.
    pub variant: u32,
    /// Whether it came from the cache or another call of the run, at no cost.
    pub cached: bool,
    /// What its call cost, in picodollars; `None` when cached or unpriced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<u64>,
    /// The first 12 hex digits of the BLAKE3 hash of the rewrites: two runs that sent the same
    /// rewrites show the same hash.
    pub rewrites_hash: String,
}
