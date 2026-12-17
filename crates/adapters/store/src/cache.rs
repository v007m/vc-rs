use std::path::Path;
use std::sync::mpsc::{self, Sender};

use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use vc_interfaces::{CacheEntry, CacheKey, CacheListing, CacheStore, CacheStoreError, TakenEntries};

use crate::cache_codec::{Columns, decode_cleanups, decode_values, encode_cleanups, encode_values};
use crate::crypt::{CacheSecret, Sealer};
use crate::schema;

/// The schema of `cache.db`, one numbered step per entry; a step never changes once released.
const MIGRATIONS: &[&str] = &[
    r"
CREATE TABLE entries (
  key BLOB PRIMARY KEY, label TEXT NOT NULL, profiles TEXT NOT NULL,
  created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
  saved BLOB NOT NULL, cleanups BLOB NOT NULL
);
CREATE INDEX entries_by_expiry ON entries(expires_at);
",
    r"
CREATE TABLE verdicts (key BLOB PRIMARY KEY, used INTEGER NOT NULL, verdict BLOB NOT NULL);
CREATE INDEX verdicts_by_use ON verdicts(used);
",
];

/// Every column of an entry, in the order [`Shelf::entry`] reads them.
const COLUMNS: &str = "key, label, profiles, created_at, expires_at, saved, cleanups";

/// A job the store's thread runs against its connection.
type Job = Box<dyn FnOnce(&mut Shelf) + Send>;

/// The cross-run cache in `.vibranium/cache.db` (SQLite).
///
/// One thread owns the connection and runs the jobs each call sends it, so there is a single
/// writer without a lock. Saved values and cleanups are sealed with ChaCha20-Poly1305 under the
/// cache key, bound to their row and column; a row that no longer opens (another key, a
/// changed byte) reads as a miss and is dropped.
#[derive(Clone, Debug)]
pub struct SqliteCache {
    jobs: Sender<Job>,
}

impl SqliteCache {
    /// Opens the cache at `path` under `secret`, creating and migrating it as needed.
    ///
    /// # Errors
    ///
    /// [`CacheStoreError::Open`] when the file cannot be created, opened or migrated.
    pub fn open(path: &Path, secret: &CacheSecret) -> Result<Self, CacheStoreError> {
        let open_error = |error: schema::OpenError| CacheStoreError::Open {
            location: path.display().to_string(),
            reason: error.reason(),
        };
        let connection = schema::open_migrated(path, MIGRATIONS).map_err(open_error)?;
        let mut shelf = Shelf { connection, sealer: Sealer::new(secret), verdict_cap: VERDICT_CAP };
        let (jobs, inbox) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for job in inbox {
                job(&mut shelf);
            }
        });
        Ok(Self { jobs })
    }

    fn ask<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Shelf) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, CacheStoreError> {
        let (reply, answer) = mpsc::channel();
        let job: Job = Box::new(move |shelf| drop(reply.send(job(shelf))));
        self.jobs.send(job).map_err(|_| CacheStoreError::Stopped)?;
        let done = answer.recv().map_err(|_| CacheStoreError::Stopped)?;
        done.map_err(|error| CacheStoreError::Failed { reason: error.to_string() })
    }
}

impl CacheStore for SqliteCache {
    fn get(&self, key: &CacheKey, now_ms: u64) -> Result<Option<CacheEntry>, CacheStoreError> {
        let key = *key;
        self.ask(move |shelf| shelf.get(key, now_ms))
    }

    fn put(&self, entry: CacheEntry) -> Result<Option<CacheEntry>, CacheStoreError> {
        self.ask(move |shelf| shelf.put(&entry))
    }

    fn remove(&self, key: &CacheKey) -> Result<(), CacheStoreError> {
        let key = *key;
        self.ask(move |shelf| shelf.forget(key))
    }

    fn take_expired(&self, now_ms: u64) -> Result<TakenEntries, CacheStoreError> {
        self.ask(move |shelf| shelf.take("expires_at <= ?1", now_ms))
    }

    fn list(&self) -> Result<Vec<CacheListing>, CacheStoreError> {
        self.ask(|shelf| shelf.list())
    }

    fn clear(&self, label: Option<&str>) -> Result<TakenEntries, CacheStoreError> {
        let label = label.map(str::to_owned);
        self.ask(move |shelf| shelf.take("?1 IS NULL OR label = ?1", label))
    }
}

/// The thread's connection and sealer, and how many verdicts it keeps.
struct Shelf {
    connection: Connection,
    sealer: Sealer,
    verdict_cap: u64,
}

impl Shelf {
    fn get(&self, key: CacheKey, now_ms: u64) -> rusqlite::Result<Option<CacheEntry>> {
        let sql = format!("SELECT {COLUMNS} FROM entries WHERE key = ?1 AND expires_at > ?2");
        let row =
            self.connection.query_row(&sql, params![key.bytes(), now_ms], |row| entry(&self.sealer, row)).optional()?;
        match row {
            Some(None) => self.forget(key).map(|()| None),
            other => Ok(other.flatten()),
        }
    }

    /// Stores `fresh` in place of the row under its key, and the entry that row held, live or
    /// expired, as a tombstone when it still opens; gives back the tombstone. It reads under the
    /// write lock, so a writer in another process makes it wait on the busy timeout, not fail.
    fn put(&mut self, fresh: &CacheEntry) -> rusqlite::Result<Option<CacheEntry>> {
        let Self { connection, sealer, .. } = self;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let read = format!("SELECT {COLUMNS} FROM entries WHERE key = ?1");
        let replaced = transaction.query_row(&read, [fresh.key.bytes()], |row| entry(sealer, row)).optional()?;
        write(&transaction, sealer, fresh)?;
        let buried = replaced.flatten().map(|old| tombstone(sealer, old, fresh.listing.created_ms));
        if let Some(buried) = &buried {
            write(&transaction, sealer, buried)?;
        }
        transaction.commit()?;
        Ok(buried)
    }

    /// Removes the rows `filter` picks and gives back the ones that still open, oldest first,
    /// with the count of those that do not. Under the write lock, as [`Shelf::put`].
    fn take(&mut self, filter: &str, value: impl rusqlite::ToSql) -> rusqlite::Result<TakenEntries> {
        let Self { connection, sealer, .. } = self;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sql = format!("SELECT {COLUMNS} FROM entries WHERE {filter} ORDER BY created_at, key");
        let rows = {
            let mut statement = transaction.prepare(&sql)?;
            let read = statement.query_map([&value], |row| entry(sealer, row))?;
            read.collect::<rusqlite::Result<Vec<_>>>()?
        };
        transaction.execute(&format!("DELETE FROM entries WHERE {filter}"), [&value])?;
        transaction.commit()?;
        let unopened = rows.iter().filter(|row| row.is_none()).count();
        Ok(TakenEntries { entries: rows.into_iter().flatten().collect(), unopened })
    }

    fn list(&self) -> rusqlite::Result<Vec<CacheListing>> {
        let sql = "SELECT label, profiles, created_at, expires_at FROM entries ORDER BY created_at, key";
        let mut statement = self.connection.prepare(sql)?;
        let listed = statement.query_map([], |row| listing(row, 0))?;
        listed.collect()
    }

    fn forget(&self, key: CacheKey) -> rusqlite::Result<()> {
        self.connection.execute("DELETE FROM entries WHERE key = ?1", [key.bytes()]).map(drop)
    }
}

/// Writes `entry` over the row under its key, its values sealed.
fn write(connection: &Connection, sealer: &Sealer, entry: &CacheEntry) -> rusqlite::Result<()> {
    let key = entry.key.bytes();
    let saved = sealed(sealer, &Columns::Saved.aad(key), &encode_values(&entry.saved))?;
    let cleanups = sealed(sealer, &Columns::Cleanups.aad(key), &encode_cleanups(&entry.cleanups))?;
    let listing = &entry.listing;
    let sql = format!("INSERT OR REPLACE INTO entries ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)");
    let values = params![key, listing.label, listing.profiles, listing.created_ms, listing.expires_ms, saved, cleanups];
    connection.execute(&sql, values).map(drop)
}

/// `replaced` as a tombstone: expired at `made_ms`, when the entry replacing it was made, under
/// a key the sealer derives from the entry, so two tombstones share a key only when they would
/// clean up the same thing.
fn tombstone(sealer: &Sealer, replaced: CacheEntry, made_ms: u64) -> CacheEntry {
    let parts = [
        replaced.key.bytes().as_slice(),
        &replaced.listing.created_ms.to_le_bytes(),
        &encode_values(&replaced.saved),
        &encode_cleanups(&replaced.cleanups),
    ];
    let key = CacheKey::new(sealer.tag(&parts));
    let expires_ms = replaced.listing.expires_ms.min(made_ms);
    CacheEntry { key, listing: CacheListing { expires_ms, ..replaced.listing }, ..replaced }
}

fn sealed(sealer: &Sealer, aad: &[u8], plain: &[u8]) -> rusqlite::Result<Vec<u8>> {
    sealer
        .seal(aad, plain)
        .ok_or_else(|| rusqlite::Error::ToSqlConversionFailure("the cache cipher refused a value".into()))
}

/// The entry in `row`; `None` when its values no longer open or decode.
fn entry(sealer: &Sealer, row: &Row<'_>) -> rusqlite::Result<Option<CacheEntry>> {
    let bytes: Vec<u8> = row.get(0)?;
    let Ok(key) = <[u8; 32]>::try_from(bytes.as_slice()) else { return Ok(None) };
    let saved: Vec<u8> = row.get(5)?;
    let cleanups: Vec<u8> = row.get(6)?;
    let saved = sealer.open(&Columns::Saved.aad(&key), &saved).and_then(|plain| decode_values(&plain));
    let cleanups = sealer.open(&Columns::Cleanups.aad(&key), &cleanups).and_then(|plain| decode_cleanups(&plain));
    let listing = listing(row, 1)?;
    Ok(saved.zip(cleanups).map(|(saved, cleanups)| CacheEntry { key: CacheKey::new(key), listing, saved, cleanups }))
}

/// The listing in the four columns of `row` from `first`.
fn listing(row: &Row<'_>, first: usize) -> rusqlite::Result<CacheListing> {
    Ok(CacheListing {
        label: row.get(first)?,
        profiles: row.get(first + 1)?,
        created_ms: row.get(first + 2)?,
        expires_ms: row.get(first + 3)?,
    })
}

#[path = "verdicts.rs"]
mod verdicts;
use verdicts::VERDICT_CAP;

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
