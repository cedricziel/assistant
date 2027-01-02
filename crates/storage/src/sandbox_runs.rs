//! The journal of sandboxed code runs: the nested tool calls each run has
//! completed, so that a failed run can be resumed without repeating them.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use assistant_core::clock::{Clock, SystemClock};

use crate::interactions::{parse_ts, ts};

// -- Types --

/// Largest encoded arguments and results one run may record.
pub const RUN_JOURNAL_MAX_BYTES: usize = 1024 * 1024;

/// How long a run stays resumable after its first recorded call.
const RUN_JOURNAL_TTL: TimeDelta = TimeDelta::hours(24);

/// Who a run belongs to. Only the same owner can read it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOwner {
    pub conversation_id: Uuid,
    /// The Persona's id.
    pub agent_id: String,
    pub user_id: String,
}

/// One completed nested tool call.
#[derive(Debug, Clone, PartialEq)]
pub struct RunCall {
    pub tool: String,
    pub arguments: Value,
    pub result: Value,
}

/// Result of [`SandboxRunStore::append`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appended {
    Recorded,
    /// The run passed [`RUN_JOURNAL_MAX_BYTES`]. Its calls are gone and it
    /// cannot be resumed.
    OverLimit,
}

// -- Trait --

/// Persistence for the calls of sandboxed code runs.
#[async_trait]
pub trait SandboxRunStore: Send + Sync {
    /// Add a completed call after the run's earlier ones. Fails when the run
    /// belongs to another owner.
    async fn append(&self, run_id: &str, owner: &RunOwner, call: &RunCall) -> Result<Appended>;

    /// The run's calls in the order they were appended. `None` when the run is
    /// unknown, expired, over the size limit or another owner's.
    async fn calls(&self, run_id: &str, owner: &RunOwner) -> Result<Option<Vec<RunCall>>>;

    async fn delete_run(&self, run_id: &str) -> Result<()>;

    /// Delete runs whose first call is 24 hours old. Returns how many.
    async fn sweep_expired(&self) -> Result<u64>;
}

/// Arguments and result of `call` as JSON text. Object keys come out sorted,
/// so equal arguments have equal text.
fn encode(call: &RunCall) -> Result<(String, String)> {
    Ok((
        serde_json::to_string(&call.arguments)?,
        serde_json::to_string(&call.result)?,
    ))
}

// -- SQLite --

/// SQLite-backed [`SandboxRunStore`]. Rows also go when their conversation is
/// deleted.
pub struct SqliteSandboxRunStore {
    pool: SqlitePool,
    clock: Arc<dyn Clock>,
}

impl SqliteSandboxRunStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            clock: Arc::new(SystemClock),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }
}

fn owner_from_row(row: &SqliteRow) -> Result<RunOwner> {
    let conversation_id: String = row.try_get("conversation_id")?;
    Ok(RunOwner {
        conversation_id: Uuid::parse_str(&conversation_id).context("invalid conversation id")?,
        agent_id: row.try_get("agent_id")?,
        user_id: row.try_get("user_id")?,
    })
}

fn call_from_row(row: &SqliteRow) -> Result<RunCall> {
    let arguments: String = row.try_get("arguments")?;
    let result: String = row.try_get("result")?;
    Ok(RunCall {
        tool: row.try_get("tool")?,
        arguments: serde_json::from_str(&arguments).context("invalid recorded arguments")?,
        result: serde_json::from_str(&result).context("invalid recorded result")?,
    })
}

#[async_trait]
impl SandboxRunStore for SqliteSandboxRunStore {
    async fn append(&self, run_id: &str, owner: &RunOwner, call: &RunCall) -> Result<Appended> {
        let (arguments, result) = encode(call)?;
        // Nested calls can finish at the same time, so the next `seq` and the
        // run's size are read under the write lock.
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;

        let run = sqlx::query(
            "SELECT conversation_id, agent_id, user_id, MIN(seq) AS first_seq, \
             MAX(seq) AS last_seq, MIN(created_at) AS first_at, \
             SUM(LENGTH(CAST(arguments AS BLOB)) + LENGTH(CAST(result AS BLOB))) AS bytes \
             FROM sandbox_run_calls WHERE run_id = ?1 GROUP BY run_id",
        )
        .bind(run_id)
        .fetch_optional(&mut *tx)
        .await?;

        let now = ts(self.clock.now());
        let (last_seq, first_at, bytes) = match &run {
            Some(row) => {
                if owner_from_row(row)? != *owner {
                    bail!("run '{run_id}' belongs to another owner");
                }
                if row.try_get::<i64, _>("first_seq")? == 0 {
                    return Ok(Appended::OverLimit);
                }
                (
                    row.try_get::<i64, _>("last_seq")?,
                    row.try_get::<String, _>("first_at")?,
                    usize::try_from(row.try_get::<i64, _>("bytes")?)?,
                )
            }
            None => (0, now.clone(), 0),
        };

        let over_limit = bytes + arguments.len() + result.len() > RUN_JOURNAL_MAX_BYTES;
        if over_limit {
            sqlx::query("DELETE FROM sandbox_run_calls WHERE run_id = ?1")
                .bind(run_id)
                .execute(&mut *tx)
                .await?;
        }
        // The marker keeps the run's age, so it expires when the run would have.
        let (seq, created_at) = if over_limit {
            (0, first_at)
        } else {
            (last_seq + 1, now)
        };
        sqlx::query(
            "INSERT INTO sandbox_run_calls \
             (run_id, seq, conversation_id, agent_id, user_id, tool, arguments, result, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .bind(run_id)
        .bind(seq)
        .bind(owner.conversation_id.to_string())
        .bind(&owner.agent_id)
        .bind(&owner.user_id)
        .bind((!over_limit).then_some(&call.tool))
        .bind((!over_limit).then_some(arguments))
        .bind((!over_limit).then_some(result))
        .bind(created_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        Ok(if over_limit {
            Appended::OverLimit
        } else {
            Appended::Recorded
        })
    }

    async fn calls(&self, run_id: &str, owner: &RunOwner) -> Result<Option<Vec<RunCall>>> {
        let rows = sqlx::query(
            "SELECT seq, tool, arguments, result, created_at FROM sandbox_run_calls \
             WHERE run_id = ?1 AND conversation_id = ?2 AND agent_id = ?3 AND user_id = ?4 \
             ORDER BY seq",
        )
        .bind(run_id)
        .bind(owner.conversation_id.to_string())
        .bind(&owner.agent_id)
        .bind(&owner.user_id)
        .fetch_all(&self.pool)
        .await?;

        let Some(first) = rows.first() else {
            return Ok(None);
        };
        let first_at = parse_ts(&first.try_get::<String, _>("created_at")?)?;
        if first.try_get::<i64, _>("seq")? == 0 || is_expired(first_at, self.clock.now()) {
            return Ok(None);
        }
        rows.iter()
            .map(call_from_row)
            .collect::<Result<_>>()
            .map(Some)
    }

    async fn delete_run(&self, run_id: &str) -> Result<()> {
        sqlx::query("DELETE FROM sandbox_run_calls WHERE run_id = ?1")
            .bind(run_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn sweep_expired(&self) -> Result<u64> {
        let deleted: Vec<String> = sqlx::query_scalar(
            "DELETE FROM sandbox_run_calls WHERE run_id IN \
             (SELECT run_id FROM sandbox_run_calls GROUP BY run_id HAVING MIN(created_at) <= ?1) \
             RETURNING run_id",
        )
        .bind(ts(self.clock.now() - RUN_JOURNAL_TTL))
        .fetch_all(&self.pool)
        .await?;
        Ok(deleted.into_iter().collect::<HashSet<_>>().len() as u64)
    }
}

fn is_expired(first_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    now - first_at >= RUN_JOURNAL_TTL
}

// -- In memory --

struct Run {
    owner: RunOwner,
    first_at: DateTime<Utc>,
    bytes: usize,
    /// `None` once the run passed the size limit.
    calls: Option<Vec<RunCall>>,
}

/// In-memory [`SandboxRunStore`].
pub struct InMemorySandboxRunStore {
    runs: Mutex<HashMap<String, Run>>,
    clock: Arc<dyn Clock>,
}

impl Default for InMemorySandboxRunStore {
    fn default() -> Self {
        Self {
            runs: Mutex::default(),
            clock: Arc::new(SystemClock),
        }
    }
}

impl InMemorySandboxRunStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Drop the runs of a deleted conversation, as the SQLite foreign key does.
    pub fn delete_conversation(&self, conversation_id: Uuid) {
        self.lock()
            .retain(|_, run| run.owner.conversation_id != conversation_id);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Run>> {
        self.runs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl SandboxRunStore for InMemorySandboxRunStore {
    async fn append(&self, run_id: &str, owner: &RunOwner, call: &RunCall) -> Result<Appended> {
        let (arguments, result) = encode(call)?;
        let now = self.clock.now();
        let mut runs = self.lock();
        let run = runs.entry(run_id.to_string()).or_insert_with(|| Run {
            owner: owner.clone(),
            first_at: now,
            bytes: 0,
            calls: Some(Vec::new()),
        });
        if run.owner != *owner {
            bail!("run '{run_id}' belongs to another owner");
        }
        run.bytes += arguments.len() + result.len();
        match &mut run.calls {
            Some(calls) if run.bytes <= RUN_JOURNAL_MAX_BYTES => {
                calls.push(call.clone());
                Ok(Appended::Recorded)
            }
            _ => {
                run.calls = None;
                Ok(Appended::OverLimit)
            }
        }
    }

    async fn calls(&self, run_id: &str, owner: &RunOwner) -> Result<Option<Vec<RunCall>>> {
        let now = self.clock.now();
        Ok(self
            .lock()
            .get(run_id)
            .filter(|run| run.owner == *owner && !is_expired(run.first_at, now))
            .and_then(|run| run.calls.clone()))
    }

    async fn delete_run(&self, run_id: &str) -> Result<()> {
        self.lock().remove(run_id);
        Ok(())
    }

    async fn sweep_expired(&self) -> Result<u64> {
        let now = self.clock.now();
        let mut runs = self.lock();
        let before = runs.len();
        runs.retain(|_, run| !is_expired(run.first_at, now));
        Ok((before - runs.len()) as u64)
    }
}
