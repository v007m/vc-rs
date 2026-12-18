use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use vc_interfaces::HistoryError;

use crate::codec::{Location, now_ms};

/// How long a connection waits for another process's write lock before it gives up.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The schema, one numbered step per entry; a step never changes once released.
pub const MIGRATIONS: &[&str] = &[
    r"
CREATE TABLE runs (
  id INTEGER PRIMARY KEY, started_at INTEGER NOT NULL, finished_at INTEGER,
  profiles TEXT NOT NULL, selector TEXT NOT NULL, git_commit TEXT, git_branch TEXT,
  seed INTEGER, vc_version TEXT NOT NULL, config_hash TEXT NOT NULL,
  passed INTEGER, failed INTEGER, blocked INTEGER, skipped INTEGER, flaky INTEGER,
  kind TEXT NOT NULL, status TEXT
);
CREATE TABLE test_results (
  id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  test_id TEXT NOT NULL, example_row INTEGER, repeat_index INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL, duration_ms REAL NOT NULL, attempts INTEGER NOT NULL DEFAULT 1,
  blocked_by TEXT, skip_reason TEXT, skip_until TEXT, message TEXT
);
CREATE TABLE checks (
  test_result_id INTEGER NOT NULL REFERENCES test_results(id) ON DELETE CASCADE,
  kind TEXT NOT NULL, path TEXT, expected TEXT, actual TEXT, passed INTEGER NOT NULL,
  origin TEXT NOT NULL, file TEXT NOT NULL, line INTEGER NOT NULL
);
CREATE TABLE exchanges (
  id INTEGER PRIMARY KEY, test_result_id INTEGER REFERENCES test_results(id) ON DELETE CASCADE,
  run_id INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  action TEXT NOT NULL, api_id TEXT, method TEXT NOT NULL, url TEXT NOT NULL,
  status INTEGER, dns_ms REAL, connect_ms REAL, tls_ms REAL, first_byte_ms REAL, download_ms REAL, total_ms REAL,
  request_headers TEXT, response_headers TEXT, request_body BLOB, response_body BLOB, body_truncated INTEGER
);
CREATE TABLE load_intervals (
  run_id INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE, test_id TEXT NOT NULL, second INTEGER NOT NULL,
  count INTEGER NOT NULL, errors INTEGER NOT NULL, histogram BLOB NOT NULL
);
CREATE TABLE agent_actions (
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, agent TEXT NOT NULL, tool TEXT NOT NULL,
  profile TEXT, arguments TEXT NOT NULL, result TEXT NOT NULL, approved_by TEXT
);
CREATE TABLE snapshots (
  run_id INTEGER PRIMARY KEY REFERENCES runs(id) ON DELETE CASCADE, data BLOB NOT NULL
);
CREATE INDEX test_results_by_test ON test_results(test_id, run_id);
CREATE INDEX test_results_by_run ON test_results(run_id);
CREATE INDEX exchanges_by_run ON exchanges(run_id);
CREATE INDEX runs_by_time ON runs(started_at);
",
    r"
CREATE TABLE approvals (
  id INTEGER PRIMARY KEY, created_at INTEGER NOT NULL, agent TEXT NOT NULL, tool TEXT NOT NULL,
  profile TEXT NOT NULL, methods TEXT NOT NULL, summary TEXT NOT NULL, arguments TEXT NOT NULL,
  status TEXT NOT NULL, decided_at INTEGER, decided_by TEXT
);
CREATE INDEX approvals_by_status ON approvals(status, id);
CREATE TABLE approval_rules (
  profile TEXT NOT NULL, tool TEXT NOT NULL, method TEXT NOT NULL,
  created_at INTEGER NOT NULL, created_by TEXT NOT NULL,
  PRIMARY KEY (profile, tool, method)
);
",
    "ALTER TABLE runs ADD COLUMN allowed_failures INTEGER;",
    "ALTER TABLE test_results ADD COLUMN label TEXT;",
    r"
CREATE TABLE load_findings (
  id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('breach', 'error')), test_id TEXT, api_id TEXT, metric TEXT,
  status INTEGER, code TEXT, count INTEGER, actual REAL, shown TEXT NOT NULL
);
CREATE INDEX load_findings_by_run ON load_findings(run_id);
",
    r"
ALTER TABLE exchanges ADD COLUMN load_finding_id INTEGER REFERENCES load_findings(id) ON DELETE SET NULL;
CREATE INDEX exchanges_by_finding ON exchanges(load_finding_id);
",
    "ALTER TABLE runs ADD COLUMN schedule TEXT;",
    r"
ALTER TABLE agent_actions ADD COLUMN took_ms INTEGER;
ALTER TABLE agent_actions ADD COLUMN ran INTEGER;
",
    r"
CREATE INDEX exchanges_by_test ON exchanges(test_result_id);
CREATE INDEX checks_by_test ON checks(test_result_id);
CREATE INDEX load_intervals_by_run ON load_intervals(run_id);
",
    r"
ALTER TABLE approvals ADD COLUMN effects TEXT;
UPDATE approvals SET effects = COALESCE((
  SELECT json_group_array(effect) FROM (
    SELECT DISTINCT CASE
      WHEN upper(value) IN ('GET', 'HEAD', 'OPTIONS') THEN 'read'
      WHEN upper(value) IN ('POST', 'PUT', 'PATCH') THEN 'change'
      WHEN upper(value) = 'DELETE' THEN 'delete'
    END AS effect
    FROM json_each(CASE WHEN json_valid(approvals.methods) THEN approvals.methods ELSE '[]' END)
  ) WHERE effect IS NOT NULL
), '[]');
ALTER TABLE approval_rules RENAME TO approval_rules_by_method;
CREATE TABLE approval_rules (
  profile TEXT NOT NULL, tool TEXT NOT NULL, effect TEXT NOT NULL,
  created_at INTEGER NOT NULL, created_by TEXT NOT NULL,
  PRIMARY KEY (profile, tool, effect)
);
INSERT OR IGNORE INTO approval_rules (profile, tool, effect, created_at, created_by)
SELECT profile, tool, CASE
    WHEN upper(method) IN ('GET', 'HEAD', 'OPTIONS') THEN 'read'
    WHEN upper(method) IN ('POST', 'PUT', 'PATCH') THEN 'change'
    ELSE 'delete'
  END, created_at, created_by
FROM approval_rules_by_method
WHERE upper(method) IN ('GET', 'HEAD', 'OPTIONS', 'POST', 'PUT', 'PATCH', 'DELETE')
ORDER BY created_at;
DROP TABLE approval_rules_by_method;
",
    r"
ALTER TABLE checks ADD COLUMN score REAL;
ALTER TABLE checks ADD COLUMN verdict TEXT;
ALTER TABLE checks ADD COLUMN gates INTEGER;
",
    r"
ALTER TABLE test_results ADD COLUMN cell INTEGER;
ALTER TABLE test_results ADD COLUMN summary INTEGER;
ALTER TABLE runs ADD COLUMN summaries_failed INTEGER;
",
];

/// What a file without `load_findings` (D322) reads in its place: the same columns, no rows.
const NO_FINDINGS: &str = "CREATE TEMP VIEW load_findings AS SELECT NULL AS id, NULL AS run_id, NULL AS kind,
  NULL AS test_id, NULL AS api_id, NULL AS metric, NULL AS status, NULL AS code, NULL AS count, NULL AS actual,
  NULL AS shown WHERE 0";

/// Why a file could not be opened: before its migrations, or while applying them.
pub enum OpenError {
    /// The folder, the file or its settings.
    Open(String),
    /// A migration step.
    Migrate(rusqlite::Error),
}

impl OpenError {
    /// What went wrong, for an error message.
    pub fn reason(&self) -> String {
        match self {
            Self::Open(reason) => reason.clone(),
            Self::Migrate(error) => error.to_string(),
        }
    }
}

/// Opens (creating it and its folder if needed) the SQLite file at `path` in WAL mode, with
/// every step of `migrations` it has not had yet applied.
pub fn open_migrated(path: &Path, migrations: &[&str]) -> Result<Connection, OpenError> {
    let open = |error: &dyn std::fmt::Display| OpenError::Open(error.to_string());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| open(&error))?;
    }
    let mut connection = Connection::open(path).map_err(|error| open(&error))?;
    configure(&connection).map_err(|error| open(&error))?;
    migrate(&mut connection, migrations).map_err(OpenError::Migrate)?;
    Ok(connection)
}

/// Opens (creating it if needed) the history at `path` for writing, in WAL mode, migrated.
pub fn open_for_writing(path: &Path) -> Result<Connection, HistoryError> {
    let location = Location::of(path);
    open_migrated(path, MIGRATIONS).map_err(|error| match error {
        OpenError::Open(reason) => location.open(&reason),
        OpenError::Migrate(error) => location.error(&error),
    })
}

/// Opens the history at `path` read-only, or `None` when there is none yet. A file an older `vc`
/// wrote gets its missing migrations first, so its runs read with today's columns; one that
/// cannot be written (a read-only disk, or a lock held too long) is read as it is, a count it
/// has no column for reading as none.
pub fn open_for_reading(path: &Path) -> Result<Option<Connection>, HistoryError> {
    if !path.exists() {
        return Ok(None);
    }
    let location = Location::of(path);
    let connection = read_only(path, &location)?;
    if applied(&connection).map_err(|error| location.error(&error))? < MIGRATIONS.len() {
        drop(connection);
        drop(open_for_writing(path));
        let connection = read_only(path, &location)?;
        older_columns(&connection).map_err(|error| location.error(&error))?;
        return Ok(Some(connection));
    }
    Ok(Some(connection))
}

/// Shadows each table that lacks a column a later step added (`runs.allowed_failures`, D248;
/// `test_results.label`, D316; `exchanges.load_finding_id`, D326; `runs.schedule`, D704;
/// `agent_actions.took_ms` and `ran`, D710; `approvals.effects` and `approval_rules.effect`, D849;
/// `checks.score`, `verdict` and `gates`, D1208; `test_results.cell` and `summary` and
/// `runs.summaries_failed`, D1324) with a temporary view that adds each such column as
/// `NULL`, and a missing `load_findings` table with an empty view, so the reader's queries hold
/// for a file not brought up to date.
fn older_columns(connection: &Connection) -> rusqlite::Result<()> {
    let has_findings: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'load_findings')",
        [],
        |row| row.get(0),
    )?;
    if !has_findings {
        connection.execute_batch(NO_FINDINGS)?;
    }
    let added: [(&str, &[&str]); 7] = [
        ("runs", &["allowed_failures", "schedule", "summaries_failed"]),
        ("test_results", &["label", "cell", "summary"]),
        ("exchanges", &["load_finding_id"]),
        ("agent_actions", &["took_ms", "ran"]),
        ("approvals", &["effects"]),
        ("approval_rules", &["effect"]),
        ("checks", &["score", "verdict", "gates"]),
    ];
    for (table, columns) in added {
        let mut missing = Vec::new();
        for column in columns {
            let has: bool = connection.query_row(
                "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
                (table, column),
                |row| row.get(0),
            )?;
            if !has {
                missing.push(format!(", NULL AS {column}"));
            }
        }
        if !missing.is_empty() {
            let nulls = missing.concat();
            connection.execute_batch(&format!("CREATE TEMP VIEW {table} AS SELECT *{nulls} FROM main.{table}"))?;
        }
    }
    Ok(())
}

fn read_only(path: &Path, location: &Location) -> Result<Connection, HistoryError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(path, flags).map_err(|error| location.open(&error))?;
    connection.busy_timeout(BUSY_TIMEOUT).map_err(|error| location.open(&error))?;
    Ok(connection)
}

/// How many migration steps the file has had; none when it has no migration table yet.
fn applied(connection: &Connection) -> rusqlite::Result<usize> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'schema_migrations')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(0);
    }
    connection.query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| row.get(0))
}

fn configure(connection: &Connection) -> rusqlite::Result<()> {
    connection.busy_timeout(BUSY_TIMEOUT)?;
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "foreign_keys", "ON")
}

/// Applies every step of `migrations` the file has not had yet. The version is read and the
/// steps applied under one write lock, so two processes opening an older file at once never
/// both apply a step.
fn migrate(connection: &mut Connection, migrations: &[&str]) -> rusqlite::Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL)",
    )?;
    let applied: u64 =
        transaction.query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |row| row.get(0))?;
    for (version, step) in (1_u64..).zip(migrations).skip(usize::try_from(applied).unwrap_or(usize::MAX)) {
        transaction.execute_batch(step)?;
        transaction.execute("INSERT INTO schema_migrations VALUES (?1, ?2)", (version, now_ms()))?;
    }
    transaction.commit()
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;
