//! The verdict cache (D1245): what a `judge` or `embedding` score made of the requests it
//! sent, kept between runs in `.vibranium/cache.db`, so a rerun asks no model for an answer
//! it has judged before.
//!
//! A store keeps verdicts sealed at rest and stores each under a hash keyed by its own secret,
//! so the file can neither show a verdict nor confirm a guessed request.

/// Keeps model scores' verdicts between runs. `vc-testkit` has a memory fake, and every
/// implementation runs `verdict_store_suite` (D112).
pub trait VerdictStore: Send + Sync {
    /// The verdict under `key`, marked as just used; `None` when there is none or it can no
    /// longer be read (another secret, a damaged row).
    ///
    /// # Errors
    ///
    /// [`super::CacheStoreError`] when the store cannot be read.
    fn get(&self, key: &VerdictKey) -> Result<Option<serde_json::Value>, super::CacheStoreError>;

    /// Stores `verdict` under `key`, replacing any verdict there, and drops the least recently
    /// used verdicts past the store's cap.
    ///
    /// # Errors
    ///
    /// [`super::CacheStoreError`] when the store cannot be written.
    fn put(&self, key: &VerdictKey, verdict: &serde_json::Value) -> Result<(), super::CacheStoreError>;

    /// Removes every verdict; gives how many there were.
    ///
    /// # Errors
    ///
    /// [`super::CacheStoreError`] when the store cannot be written.
    fn clear(&self) -> Result<usize, super::CacheStoreError>;
}

/// A verdict's key: blake3 of the prompt version, the scorer, the api and the requests sent,
/// without their headers. A store keys it again with its secret before it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VerdictKey(super::CacheKey);

impl VerdictKey {
    /// The key with these bytes.
    #[must_use]
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(super::CacheKey::new(bytes))
    }

    /// Its bytes.
    #[must_use]
    pub const fn bytes(&self) -> &[u8; 32] {
        self.0.bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::VerdictKey;

    #[test]
    fn a_key_shows_only_its_first_bytes() {
        let key = VerdictKey::new([0xab; 32]);
        assert_eq!((format!("{key:?}"), key.bytes()), ("VerdictKey(CacheKey(abababab…))".to_owned(), &[0xab; 32]));
    }
}
