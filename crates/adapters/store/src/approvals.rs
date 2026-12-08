use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use rusqlite::{Connection, OptionalExtension as _, Row as SqlRow, Transaction, TransactionBehavior, params};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use vc_interfaces::{
    AgentAction, AgentActionReader, AgentActionWriter, Approval, ApprovalError, ApprovalId, ApprovalRequest,
    ApprovalStatus, Approvals, Decided, Decision, LoggedAction, StandingRule, Verdict,
};
use vc_model::Effect;

use crate::codec::{from_json, json, now_ms, unreadable};
use crate::schema;

/// How often a wait looks at the queue when no file event came: the OS may merge or drop them.
const RECHECK: Duration = Duration::from_secs(1);

/// How each status is spelled in the file.
const STATUSES: [(ApprovalStatus, &str); 4] = [
    (ApprovalStatus::Pending, "pending"),
    (ApprovalStatus::Approved, "approved"),
    (ApprovalStatus::Denied, "denied"),
    (ApprovalStatus::Expired, "expired"),
];

/// The columns a request is read from, in [`approval`]'s order.
const COLUMNS: &str = "id, created_at, agent, tool, profile, effects, summary, arguments, status, decided_by";

/// The columns [`logged`] reads, in its order.
const ACTION_COLUMNS: &str = "at, agent, tool, profile, arguments, result, approved_by, took_ms, ran";

/// The agent approval queue, its standing rules and the agent call log, in `history.db`
/// (D195).
///
/// Each call opens its own connection, so every process on the project shares one queue: an
/// agent waiting in `vc mcp` sees a decision made by `vc approve` or the web UI. A wait wakes
/// on file events in the database's folder, and looks again every second in case one was
/// missed. It looks on one connection it keeps: a connection opened per look makes and
/// removes the WAL files each time, and their file events would wake it again at once. It
/// makes its watcher on a blocking thread and looks every second meanwhile, since starting a
/// watch can take seconds while the OS's file event service is busy.
#[derive(Clone, Debug)]
pub struct SqliteApprovals {
    path: PathBuf,
}

impl SqliteApprovals {
    /// The queue in the history at `path`; nothing is opened until a call.
    #[must_use]
    pub fn new(path: &Path) -> Self {
        Self { path: path.to_path_buf() }
    }

    fn failed(&self, error: &dyn Display) -> ApprovalError {
        ApprovalError::Store { location: self.path.display().to_string(), reason: error.to_string() }
    }

    /// Runs `work` on a connection that may write, creating and migrating the file as needed.
    fn write<T>(&self, work: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T, ApprovalError> {
        let mut connection = schema::open_for_writing(&self.path).map_err(|error| self.failed(&error))?;
        work(&mut connection).map_err(|error| self.failed(&error))
    }

    /// Runs `work` on a read-only connection, or answers the default when there is no file.
    fn read<T: Default>(&self, work: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApprovalError> {
        let Some(connection) = schema::open_for_reading(&self.path).map_err(|error| self.failed(&error))? else {
            return Ok(T::default());
        };
        work(&connection).map_err(|error| self.failed(&error))
    }

    fn status(&self, id: ApprovalId) -> Result<ApprovalStatus, ApprovalError> {
        let text = self.read(|connection| status_of(connection, id))?;
        self.known(id, text)
    }

    /// The status of request `id` from its status `text`, or why there is none.
    fn known(&self, id: ApprovalId, text: Option<String>) -> Result<ApprovalStatus, ApprovalError> {
        let text = text.ok_or(ApprovalError::Unknown { id })?;
        status(&text).ok_or_else(|| self.failed(&unreadable(0, &text)))
    }

    /// Marks `id` expired when it is still pending, and says where it stands: a decision may
    /// have landed just before.
    fn expire(&self, id: ApprovalId) -> Result<ApprovalStatus, ApprovalError> {
        self.write(|connection| {
            let sql = "UPDATE approvals SET status = 'expired', decided_at = ?1 WHERE id = ?2 AND status = 'pending'";
            connection.execute(sql, params![now_ms(), id.get()]).map(drop)
        })?;
        self.status(id)
    }

    /// Sends on `wake` whenever something in the database's folder changes; `None` when the
    /// OS cannot watch it, and the wait then only looks every [`RECHECK`].
    fn watch(&self, wake: UnboundedSender<()>) -> Option<RecommendedWatcher> {
        let folder = self.path.parent()?;
        let mut watcher = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
            wake.send(()).ok();
        })
        .ok()?;
        watcher.watch(folder, RecursiveMode::NonRecursive).ok()?;
        Some(watcher)
    }

    /// [`Approvals::wait`] for request `id` and `timeout`, woken by what `watch` makes. That is
    /// made on a blocking thread while the wait looks every [`RECHECK`], because the OS's file
    /// event service can take seconds to start a watch when it is busy.
    async fn wait_watched<W: Send + 'static>(
        &self,
        (id, timeout): (ApprovalId, Duration),
        watch: impl FnOnce(UnboundedSender<()>) -> Option<W> + Send + 'static,
    ) -> Result<ApprovalStatus, ApprovalError> {
        let reader = schema::open_for_reading(&self.path).map_err(|error| self.failed(&error))?;
        let reader = reader.ok_or(ApprovalError::Unknown { id })?;
        let (wake, mut woken) = unbounded_channel();
        let given = wake.clone();
        let _watching = tokio::task::spawn_blocking(move || watch(given));
        let deadline = Instant::now() + timeout;
        loop {
            let looked = status_of(&reader, id).map_err(|error| self.failed(&error))?;
            let status = self.known(id, looked)?;
            let now = Instant::now();
            if status != ApprovalStatus::Pending {
                return Ok(status);
            }
            if now >= deadline {
                return self.expire(id);
            }
            tokio::time::timeout(RECHECK.min(deadline - now), woken.recv()).await.ok();
        }
    }
}

#[async_trait]
impl Approvals for SqliteApprovals {
    fn list(&self, pending_only: bool) -> Result<Vec<Approval>, ApprovalError> {
        self.read(|connection| {
            let only = if pending_only { "WHERE status = 'pending'" } else { "" };
            let sql = format!("SELECT {COLUMNS} FROM approvals {only} ORDER BY id DESC");
            let mut statement = connection.prepare(&sql)?;
            statement.query_map([], approval)?.collect()
        })
    }

    fn get(&self, id: ApprovalId) -> Result<Option<Approval>, ApprovalError> {
        self.read(|connection| {
            let sql = format!("SELECT {COLUMNS} FROM approvals WHERE id = ?1");
            connection.query_row(&sql, [id.get()], approval).optional()
        })
    }

    fn create(&self, request: &ApprovalRequest) -> Result<ApprovalId, ApprovalError> {
        self.write(|connection| {
            connection.execute(
                "INSERT INTO approvals (created_at, agent, tool, profile, methods, effects, summary, arguments, status)
                 VALUES (?1, ?2, ?3, ?4, '[]', ?5, ?6, ?7, 'pending')",
                params![
                    now_ms(),
                    &request.agent,
                    &request.tool,
                    &request.profile,
                    json(&effect_keys(&request.effects))?,
                    &request.summary,
                    &request.arguments,
                ],
            )?;
            Ok(ApprovalId::new(u64::try_from(connection.last_insert_rowid()).unwrap_or_default()))
        })
    }

    fn decide(&self, decision: &Decision) -> Result<Decided, ApprovalError> {
        let mut connection = schema::open_for_writing(&self.path).map_err(|error| self.failed(&error))?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| self.failed(&error))?;
        let found = standing(&transaction, decision.id).map_err(|error| self.failed(&error))?;
        let Some((status, rule)) = found else { return Err(ApprovalError::Unknown { id: decision.id }) };
        if status != "pending" {
            return Err(ApprovalError::Decided { id: decision.id });
        }
        let decided = settle(&transaction, decision, rule).and_then(|decided| transaction.commit().map(|()| decided));
        decided.map_err(|error| self.failed(&error))
    }

    async fn wait(&self, id: ApprovalId, timeout: Duration) -> Result<ApprovalStatus, ApprovalError> {
        let queue = self.clone();
        self.wait_watched((id, timeout), move |wake| queue.watch(wake)).await
    }

    fn always_allowed(&self, rule: &StandingRule) -> Result<bool, ApprovalError> {
        self.read(|connection| {
            let sql = "SELECT 1 FROM approval_rules WHERE profile = ?1 AND tool = ?2 AND effect = ?3";
            let found: Option<u8> = connection
                .query_row(sql, params![&rule.profile, &rule.tool, rule.effect.key()], |row| row.get(0))
                .optional()?;
            Ok(found.is_some())
        })
    }
}

impl AgentActionWriter for SqliteApprovals {
    fn record(&self, action: &AgentAction) -> Result<(), ApprovalError> {
        self.write(|connection| {
            connection
                .execute(
                    "INSERT INTO agent_actions (at, agent, tool, profile, arguments, result, approved_by, took_ms, ran)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        now_ms(),
                        &action.agent,
                        &action.tool,
                        &action.profile,
                        &action.arguments,
                        &action.result,
                        &action.approved_by,
                        action.took_ms,
                        action.ran,
                    ],
                )
                .map(drop)
        })
    }
}

impl AgentActionReader for SqliteApprovals {
    fn recent(&self, limit: usize) -> Result<Vec<LoggedAction>, ApprovalError> {
        self.read(|connection| {
            let sql = format!("SELECT {ACTION_COLUMNS} FROM agent_actions ORDER BY id DESC LIMIT ?1");
            let limit = if limit == 0 { -1 } else { i64::try_from(limit).unwrap_or(i64::MAX) };
            let mut statement = connection.prepare(&sql)?;
            statement.query_map([limit], logged)?.collect()
        })
    }

    fn since(&self, from_ms: u64) -> Result<Vec<LoggedAction>, ApprovalError> {
        self.read(|connection| {
            let sql = format!("SELECT {ACTION_COLUMNS} FROM agent_actions WHERE at >= ?1 ORDER BY id DESC");
            let mut statement = connection.prepare(&sql)?;
            statement.query_map([from_ms], logged)?.collect()
        })
    }
}

/// The status text of request `id`, when there is one.
fn status_of(connection: &Connection, id: ApprovalId) -> rusqlite::Result<Option<String>> {
    connection.query_row("SELECT status FROM approvals WHERE id = ?1", [id.get()], |row| row.get(0)).optional()
}

/// The profile, tool and effects an always-allow of a request covers.
struct Covered {
    profile: String,
    tool: String,
    effects: Vec<Effect>,
}

/// The status of request `id` and what an always-allow would cover, when there is one.
fn standing(transaction: &Transaction<'_>, id: ApprovalId) -> rusqlite::Result<Option<(String, Covered)>> {
    let sql = "SELECT status, profile, tool, effects FROM approvals WHERE id = ?1";
    transaction
        .query_row(sql, [id.get()], |row| {
            let covered = Covered { profile: row.get(1)?, tool: row.get(2)?, effects: effects(row, 3)? };
            Ok((row.get(0)?, covered))
        })
        .optional()
}

/// Records `decision`, and for an always-allow a standing rule per effect, which it names.
fn settle(transaction: &Transaction<'_>, decision: &Decision, covered: Covered) -> rusqlite::Result<Decided> {
    let status = match decision.verdict {
        Verdict::Approve | Verdict::AlwaysAllow => ApprovalStatus::Approved,
        Verdict::Deny => ApprovalStatus::Denied,
    };
    let sql = "UPDATE approvals SET status = ?1, decided_at = ?2, decided_by = ?3 WHERE id = ?4";
    transaction.execute(sql, params![status_text(status), now_ms(), &decision.by, decision.id.get()])?;
    if decision.verdict == Verdict::AlwaysAllow {
        let mut add = transaction.prepare(
            "INSERT OR IGNORE INTO approval_rules (profile, tool, effect, created_at, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for effect in &covered.effects {
            add.execute(params![&covered.profile, &covered.tool, effect.key(), now_ms(), &decision.by])?;
        }
        return Ok(Decided { status, kept: covered.effects });
    }
    Ok(Decided { status, kept: Vec::new() })
}

/// One request, read from [`COLUMNS`].
fn approval(row: &SqlRow<'_>) -> rusqlite::Result<Approval> {
    let effects = effects(row, 5)?;
    let text: String = row.get(8)?;
    let request = ApprovalRequest {
        agent: row.get(2)?,
        tool: row.get(3)?,
        profile: row.get(4)?,
        effects,
        summary: row.get(6)?,
        arguments: row.get(7)?,
    };
    let status = status(&text).ok_or_else(|| unreadable(8, &text))?;
    Ok(Approval { id: ApprovalId::new(row.get(0)?), request, created_ms: row.get(1)?, status, decided_by: row.get(9)? })
}

fn logged(row: &SqlRow<'_>) -> rusqlite::Result<LoggedAction> {
    let action = AgentAction {
        agent: row.get(1)?,
        tool: row.get(2)?,
        profile: row.get(3)?,
        arguments: row.get(4)?,
        result: row.get(5)?,
        approved_by: row.get(6)?,
        took_ms: row.get(7)?,
        ran: row.get::<_, Option<bool>>(8)?.unwrap_or(false),
    };
    Ok(LoggedAction { at_ms: row.get(0)?, action })
}

fn status(text: &str) -> Option<ApprovalStatus> {
    STATUSES.iter().find(|(_, known)| *known == text).map(|(status, _)| *status)
}

fn status_text(status: ApprovalStatus) -> &'static str {
    STATUSES.iter().find(|(known, _)| *known == status).map_or("pending", |(_, text)| text)
}

/// The effects in column `index`, a JSON list of their keys; none for a row an older `vc` wrote.
fn effects(row: &SqlRow<'_>, index: usize) -> rusqlite::Result<Vec<Effect>> {
    let text: Option<String> = row.get(index)?;
    let keys: Vec<String> = from_json(index, text.as_deref().unwrap_or("[]"))?;
    keys.iter().map(|key| Effect::from_key(key).ok_or_else(|| unreadable(index, key))).collect()
}

fn effect_keys(effects: &[Effect]) -> Vec<&'static str> {
    effects.iter().map(|&effect| effect.key()).collect()
}

#[cfg(test)]
#[path = "approvals_tests.rs"]
mod tests;
