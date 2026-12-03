use std::path::Path;
use std::sync::{Arc, Barrier};

use super::{MIGRATIONS, applied, open_for_reading, open_for_writing};

/// A history file an older `vc` wrote, before the `allowed_failures` and `label` columns,
/// with one run and one test.
fn older_file(path: &Path) {
    let connection = super::open_migrated(path, &MIGRATIONS[..2]).ok().unwrap();
    connection
        .execute_batch(
            "INSERT INTO runs (started_at, profiles, selector, vc_version, config_hash, kind, passed)
             VALUES (1, '[]', '', '2.0.0', 'x', 'functional', 3);
             INSERT INTO test_results (run_id, test_id, example_row, status, duration_ms)
             VALUES (1, 'users.crud#rejectsBadEmail', 1, 'passed', 2.0);",
        )
        .unwrap();
}

fn label(connection: &rusqlite::Connection) -> Option<String> {
    connection.query_row("SELECT label FROM test_results", [], |row| row.get(0)).unwrap()
}

#[cfg(unix)]
fn allowed_failures(connection: &rusqlite::Connection) -> Option<i64> {
    connection.query_row("SELECT allowed_failures FROM runs", [], |row| row.get(0)).unwrap()
}

#[test]
fn a_new_file_gets_every_migration_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".vibranium/history.db");
    drop(open_for_writing(&path).unwrap());
    let connection = open_for_writing(&path).unwrap();
    let versions: u64 = connection.query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| row.get(0)).unwrap();
    assert_eq!(versions, u64::try_from(MIGRATIONS.len()).unwrap());
    let mode: String = connection.query_row("PRAGMA journal_mode", [], |row| row.get(0)).unwrap();
    assert_eq!(mode, "wal");
}

#[test]
fn step_two_adds_the_approval_queue_to_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    drop(super::open_migrated(&path, &MIGRATIONS[..1]).ok().unwrap());
    let connection = open_for_writing(&path).unwrap();
    let tables: u64 = connection
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name IN ('approvals', 'approval_rules')", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(tables, 2);
}

#[test]
fn a_reader_brings_an_older_file_up_to_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    drop(super::open_migrated(&path, &MIGRATIONS[..2]).ok().unwrap());
    let connection = open_for_reading(&path).unwrap().unwrap();
    let column: u64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'allowed_failures'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(column, 1);
    let findings: u64 = connection
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'load_findings'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(findings, 1);
}

#[test]
fn step_four_adds_an_empty_label_to_the_tests_of_an_older_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    older_file(&path);
    let connection = open_for_writing(&path).unwrap();
    assert_eq!(label(&connection), None);
    connection.execute("UPDATE test_results SET label = 'users.crud#rejectsBadEmail › Oslo'", []).unwrap();
    assert_eq!(label(&connection).as_deref(), Some("users.crud#rejectsBadEmail › Oslo"));
}

#[test]
fn applied_counts_the_steps_a_file_has_had() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    let empty = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(applied(&empty).unwrap(), 0);
    drop(empty);
    older_file(&path);
    assert_eq!(applied(&open_for_reading(&path).unwrap().unwrap()).unwrap(), MIGRATIONS.len());
}

#[test]
fn writers_and_readers_opening_an_older_file_at_once_apply_each_step_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = Arc::new(dir.path().join("history.db"));
    older_file(&path);
    let start = Arc::new(Barrier::new(8));
    let opens: Vec<_> = (0..8)
        .map(|index| {
            let (path, start) = (Arc::clone(&path), Arc::clone(&start));
            std::thread::spawn(move || {
                start.wait();
                if index % 2 == 0 { open_for_writing(&path).map(drop) } else { open_for_reading(&path).map(drop) }
            })
        })
        .collect();
    for open in opens {
        assert!(open.join().unwrap().is_ok());
    }
    let connection = open_for_reading(&path).unwrap().unwrap();
    assert_eq!(applied(&connection).unwrap(), MIGRATIONS.len());
}

#[cfg(unix)]
#[test]
fn a_reader_that_cannot_write_reads_an_older_file_as_it_is() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    older_file(&path);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
    if std::fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    let connection = open_for_reading(&path).unwrap().unwrap();
    assert_eq!(applied(&connection).unwrap(), 2);
    assert_eq!(allowed_failures(&connection), None);
    assert_eq!(label(&connection), None);
    let findings: i64 = connection.query_row("SELECT COUNT(*) FROM load_findings", [], |row| row.get(0)).unwrap();
    assert_eq!(findings, 0);
    let sampled: Option<i64> =
        connection.query_row("SELECT MAX(load_finding_id) FROM exchanges", [], |row| row.get(0)).unwrap();
    assert_eq!(sampled, None);
    let passed: i64 = connection.query_row("SELECT passed FROM runs", [], |row| row.get(0)).unwrap();
    assert_eq!(passed, 3);
    let schedule: Option<String> = connection.query_row("SELECT schedule FROM runs", [], |row| row.get(0)).unwrap();
    assert_eq!(schedule, None, "two columns added to one table read as `NULL` side by side");
}

#[test]
fn a_missing_file_is_not_created_by_a_reader() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    assert!(open_for_reading(&path).unwrap().is_none());
    assert!(!path.exists());
}

/// Pruning deletes runs and cascades through every foreign key, so each one needs an index
/// that starts with its column, or the column must be the table's rowid: without one SQLite
/// scans the whole child table per deleted row.
#[test]
fn every_foreign_key_has_an_index() {
    let dir = tempfile::tempdir().unwrap();
    let connection = open_for_writing(&dir.path().join("history.db")).unwrap();
    let unindexed: Vec<String> = connection
        .prepare(
            "SELECT t.name || '.' || f.\"from\" FROM sqlite_master t, pragma_foreign_key_list(t.name) f
             WHERE t.type = 'table' AND NOT EXISTS (
               SELECT 1 FROM pragma_index_list(t.name) i, pragma_index_info(i.name) c
               WHERE c.seqno = 0 AND c.name = f.\"from\")
             AND NOT EXISTS (SELECT 1 FROM pragma_table_info(t.name) p WHERE p.name = f.\"from\" AND p.pk = 1)",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(unindexed, Vec::<String>::new());
}

fn rules(connection: &rusqlite::Connection) -> Vec<(String, String, String)> {
    let mut statement =
        connection.prepare("SELECT profile, tool, effect FROM approval_rules ORDER BY profile, tool, effect").unwrap();
    statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap().map(Result::unwrap).collect()
}

#[test]
fn the_effect_step_migrates_method_rules_and_requests_and_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    let before = super::open_migrated(&path, &MIGRATIONS[..MIGRATIONS.len() - 1]).ok().unwrap();
    before
        .execute_batch(
            "INSERT INTO approval_rules VALUES
               ('p', 't', 'GET', 1, 'a'), ('p', 't', 'HEAD', 1, 'a'), ('p', 't', 'POST', 1, 'a'),
               ('p', 't', 'PUT', 2, 'a'), ('p', 't', 'PATCH', 3, 'a'), ('p', 't', 'DELETE', 4, 'a'),
               ('p', 't', 'TRACE', 5, 'a'), ('q', 't', 'OPTIONS', 6, 'a');
             INSERT INTO approvals (created_at, agent, tool, profile, methods, summary, arguments, status)
             VALUES (1, 'c', 't', 'p', '[\"PUT\",\"POST\",\"DELETE\"]', 's', '{}', 'pending'),
                    (2, 'c', 't', 'p', '[]', 's', '{}', 'pending');",
        )
        .unwrap();
    drop(before);
    for _ in 0..2 {
        let connection = open_for_writing(&path).unwrap();
        let expected: Vec<(String, String, String)> = [("p", "change"), ("p", "delete"), ("p", "read"), ("q", "read")]
            .map(|(profile, effect)| (profile.to_owned(), "t".to_owned(), effect.to_owned()))
            .to_vec();
        assert_eq!(rules(&connection), expected, "TRACE is dropped, PUT, POST and PATCH collapse to one change");
        let stored: Vec<String> = connection
            .prepare("SELECT effects FROM approvals ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(stored, [r#"["change","delete"]"#, "[]"]);
    }
}
