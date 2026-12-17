use std::path::Path;

use rusqlite::Connection;
use serde_json::{Value, json};
use vc_interfaces::{VerdictKey, VerdictStore};
use vc_testkit::verdict_store_suite;

use super::super::{MIGRATIONS, SqliteCache};
use crate::crypt::CacheSecret;
use crate::schema;

/// A critique quoting what the answer said.
const QUOTED: &str = "fail: it says Kd4R-8wNq-Yb6T (judges#strict)";

fn open(path: &Path, secret: u8) -> SqliteCache {
    SqliteCache::open(path, &CacheSecret::new([secret; 32])).unwrap()
}

fn verdict(seed: u8) -> Value {
    json!({"score": 0, "reason": QUOTED, "raw": {"judge": {"seed": seed}}})
}

fn key(seed: u8) -> VerdictKey {
    VerdictKey::new([seed; 32])
}

#[test]
fn passes_the_verdict_store_suite() {
    let dir = tempfile::tempdir().unwrap();
    let mut made = 0;
    verdict_store_suite(&mut || {
        made += 1;
        Box::new(open(&dir.path().join(format!("cache{made}.db")), 1))
    });
}

#[test]
fn keeps_verdicts_sealed_under_keys_the_secret_hashes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cache.db");
    open(&path, 1).put(&key(7), &verdict(7)).unwrap();
    let connection = Connection::open(&path).unwrap();
    let (row, sealed): (Vec<u8>, Vec<u8>) =
        connection.query_row("SELECT key, verdict FROM verdicts", [], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
    assert_ne!(row, [7; 32], "the key on disk is not the one asked with");
    assert!(!sealed.windows(9).any(|window| window == b"Kd4R-8wNq"), "the critique is not in the clear");
    assert_eq!(open(&path, 1).get(&key(7)).unwrap(), Some(verdict(7)), "it opens again");
    assert_eq!(open(&path, 2).get(&key(7)).unwrap(), None, "another secret finds nothing");
}

#[test]
fn a_verdict_that_no_longer_opens_is_a_miss_and_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cache.db");
    open(&path, 1).put(&key(1), &verdict(1)).unwrap();
    let connection = Connection::open(&path).unwrap();
    connection.execute("UPDATE verdicts SET verdict = CAST(verdict || x'00' AS BLOB)", []).unwrap();
    assert_eq!(open(&path, 1).get(&key(1)).unwrap(), None);
    let rows: u64 = connection.query_row("SELECT COUNT(*) FROM verdicts", [], |row| row.get(0)).unwrap();
    assert_eq!(rows, 0);
}

#[test]
fn past_the_cap_the_least_recently_used_verdicts_go() {
    let dir = tempfile::tempdir().unwrap();
    let cache = open(&dir.path().join("cache.db"), 1);
    cache
        .ask(|shelf| {
            shelf.verdict_cap = 2;
            Ok(())
        })
        .unwrap();
    cache.put(&key(1), &verdict(1)).unwrap();
    cache.put(&key(2), &verdict(2)).unwrap();
    assert!(cache.get(&key(1)).unwrap().is_some(), "reading 1 makes 2 the least recently used");
    cache.put(&key(3), &verdict(3)).unwrap();
    let kept: Vec<bool> = [1, 2, 3].map(|seed| cache.get(&key(seed)).unwrap().is_some()).to_vec();
    assert_eq!(kept, [true, false, true]);
    assert_eq!(super::VERDICT_CAP, 20_000);
}

#[test]
fn a_cache_from_before_verdicts_gains_the_table_and_keeps_its_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cache.db");
    let older = schema::open_migrated(&path, &MIGRATIONS[..1]).ok().unwrap();
    older.execute("INSERT INTO entries VALUES (x'00', 'users#create', 'dev', 1, 2, x'00', x'00')", []).unwrap();
    drop(older);
    let cache = open(&path, 1);
    assert_eq!(vc_interfaces::CacheStore::list(&cache).unwrap().len(), 1, "the entry stays");
    cache.put(&key(1), &verdict(1)).unwrap();
    assert_eq!(cache.get(&key(1)).unwrap(), Some(verdict(1)));
    assert_eq!(cache.clear().unwrap(), 1);
    assert_eq!(vc_interfaces::CacheStore::list(&cache).unwrap().len(), 1, "clearing verdicts leaves the entries");
}
