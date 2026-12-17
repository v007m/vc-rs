//! The `verdicts` table of `cache.db` (D1245): each model score's verdict, sealed and bound to
//! its row, under its key hashed again with the cache secret, so the file can neither show a
//! verdict nor confirm a guessed request. `used` counts up on every read and write; past the
//! cap, the least recently used go.

use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use vc_interfaces::{CacheStoreError, VerdictKey, VerdictStore};
use zeroize::Zeroizing;

use super::{Shelf, SqliteCache, sealed};
use crate::cache_codec::Columns;

/// How many verdicts the cache keeps.
pub const VERDICT_CAP: u64 = 20_000;

/// The next `used` count: one past the newest.
const NEXT_USE: &str = "(SELECT COALESCE(MAX(used), 0) + 1 FROM verdicts)";

impl VerdictStore for SqliteCache {
    fn get(&self, key: &VerdictKey) -> Result<Option<Value>, CacheStoreError> {
        let key = *key;
        self.ask(move |shelf| shelf.verdict(key))
    }

    fn put(&self, key: &VerdictKey, verdict: &Value) -> Result<(), CacheStoreError> {
        let (key, plain) = (*key, Zeroizing::new(verdict.to_string().into_bytes()));
        self.ask(move |shelf| shelf.keep_verdict(key, &plain))
    }

    fn clear(&self) -> Result<usize, CacheStoreError> {
        self.ask(|shelf| shelf.connection.execute("DELETE FROM verdicts", []))
    }
}

impl Shelf {
    /// The row key of `key`: keyed by the cache secret.
    fn verdict_row(&self, key: VerdictKey) -> [u8; 32] {
        self.sealer.tag(&[b"verdict", key.bytes()])
    }

    /// The verdict under `key`, marked as just used; a row that no longer opens is dropped.
    fn verdict(&self, key: VerdictKey) -> rusqlite::Result<Option<Value>> {
        let row = self.verdict_row(key);
        let read = "SELECT verdict FROM verdicts WHERE key = ?1";
        let Some(sealed): Option<Vec<u8>> = self.connection.query_row(read, [row], |found| found.get(0)).optional()?
        else {
            return Ok(None);
        };
        let opened = self.sealer.open(&Columns::Verdict.aad(&row), &sealed);
        let Some(verdict) = opened.and_then(|plain| serde_json::from_slice(&plain).ok()) else {
            return self.connection.execute("DELETE FROM verdicts WHERE key = ?1", [row]).map(|_| None);
        };
        let used = format!("UPDATE verdicts SET used = {NEXT_USE} WHERE key = ?1");
        self.connection.execute(&used, [row]).map(|_| Some(verdict))
    }

    /// Seals `plain` under `key`'s row, then drops the least recently used past the cap.
    fn keep_verdict(&self, key: VerdictKey, plain: &[u8]) -> rusqlite::Result<()> {
        let row = self.verdict_row(key);
        let verdict = sealed(&self.sealer, &Columns::Verdict.aad(&row), plain)?;
        let write = format!("INSERT OR REPLACE INTO verdicts (key, used, verdict) VALUES (?1, {NEXT_USE}, ?2)");
        self.connection.execute(&write, params![row, verdict])?;
        let evict =
            "DELETE FROM verdicts WHERE used <= (SELECT used FROM verdicts ORDER BY used DESC LIMIT 1 OFFSET ?1)";
        self.connection.execute(evict, [self.verdict_cap]).map(drop)
    }
}

#[cfg(test)]
#[path = "verdicts_tests.rs"]
mod tests;
