//! The journal of sandboxed code runs: the nested tool calls each run has
//! started and completed, so that a failed run can be resumed without
//! repeating them. A call is written before it runs, so that one cut off
//! half way is known to have started.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection, SqlitePool};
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

/// One nested tool call of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct RunCall {
    /// Orders the calls of a run by when they started.
    pub seq: i64,
    pub tool: String,
    pub arguments: Value,
    /// `None` for a call that started and was not seen to finish.
    pub result: Option<Value>,
}

/// Result of [`SandboxRunStore::finish`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recording {
    Kept,
    /// The run passed [`RUN_JOURNAL_MAX_BYTES`]. Its calls are gone and it
    /// cannot be resumed.
    OverLimit,
}

// -- Trait --

/// Persistence for the calls of sandboxed code runs.
#[async_trait]
pub trait SandboxRunStore: Send + Sync {
    /// Add a call that is about to run, after the run's earlier ones, and
    /// return its `seq`. `None` when the run is over the size limit, so that
    /// nothing is kept of it. Fails when the run belongs to another owner.
    async fn start(
        &self,
        run_id: &str,
        owner: &RunOwner,
        tool: &str,
        arguments: &Value,
    ) -> Result<Option<i64>>;

    /// Add the result of a started call.
    async fn finish(&self, run_id: &str, seq: i64, result: &Value) -> Result<Recording>;

    /// Forget a started call, which is known to have failed.
    async fn discard(&self, run_id: &str, seq: i64) -> Result<()>;

    /// The run's calls in the order they started. `None` when the run is
    /// unknown, expired, over the size limit or another owner's.
    async fn calls(&self, run_id: &str, owner: &RunOwner) -> Result<Option<Vec<RunCall>>>;

    async fn delete_run(&self, run_id: &str) -> Result<()>;

    /// Delete runs whose first call is 24 hours old. Returns how many.
    async fn sweep_expired(&self) -> Result<u64>;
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
    let result: Option<String> = row.try_get("result")?;
    Ok(RunCall {
        seq: row.try_get("seq")?,
        tool: row.try_get("tool")?,
        arguments: serde_json::from_str(&arguments).context("invalid recorded arguments")?,
        result: result
            .map(|result| serde_json::from_str(&result))
            .transpose()
            .context("invalid recorded result")?,
    })
}

/// A run as it stands under the write lock.
struct RunRow {
    first_seq: i64,
    last_seq: i64,
    first_at: String,
    bytes: usize,
    owner: RunOwner,
}

async fn run_row(tx: &mut SqliteConnection, run_id: &str) -> Result<Option<RunRow>> {
    let row = sqlx::query(
        "SELECT conversation_id, agent_id, user_id, MIN(seq) AS first_seq, \
         MAX(seq) AS last_seq, MIN(created_at) AS first_at, \
         SUM(COALESCE(LENGTH(CAST(arguments AS BLOB)), 0) \
             + COALESCE(LENGTH(CAST(result AS BLOB)), 0)) AS bytes \
         FROM sandbox_run_calls WHERE run_id = ?1 GROUP BY run_id",
    )
    .bind(run_id)
    .fetch_optional(tx)
    .await?;
    row.map(|row| {
        Ok(RunRow {
            first_seq: row.try_get("first_seq")?,
            last_seq: row.try_get("last_seq")?,
            first_at: row.try_get("first_at")?,
            bytes: usize::try_from(row.try_get::<i64, _>("bytes")?)?,
            owner: owner_from_row(&row)?,
        })
    })
    .transpose()
}

/// Drop the run's calls and leave the marker that says it passed the limit.
/// The marker keeps the run's age, so it expires when the run would have.
async fn leave_marker(
    tx: &mut SqliteConnection,
    run_id: &str,
    owner: &RunOwner,
    first_at: &str,
) -> Result<()> {
    sqlx::query("DELETE FROM sandbox_run_calls WHERE run_id = ?1")
        .bind(run_id)
        .execute(&mut *tx)
        .await?;
    insert_row(tx, run_id, 0, owner, None, first_at).await
}

/// Insert a row, with the tool and encoded arguments of its call or, for a
/// marker, without.
async fn insert_row(
    tx: &mut SqliteConnection,
    run_id: &str,
    seq: i64,
    owner: &RunOwner,
    call: Option<(&str, &str)>,
    created_at: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO sandbox_run_calls \
         (run_id, seq, conversation_id, agent_id, user_id, tool, arguments, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(run_id)
    .bind(seq)
    .bind(owner.conversation_id.to_string())
    .bind(&owner.agent_id)
    .bind(&owner.user_id)
    .bind(call.map(|(tool, _)| tool))
    .bind(call.map(|(_, arguments)| arguments))
    .bind(created_at)
    .execute(tx)
    .await?;
    Ok(())
}

#[async_trait]
impl SandboxRunStore for SqliteSandboxRunStore {
    async fn start(
        &self,
        run_id: &str,
        owner: &RunOwner,
        tool: &str,
        arguments: &Value,
    ) -> Result<Option<i64>> {
        let arguments = serde_json::to_string(arguments)?;
        // Nested calls can start at the same time, so the next `seq` and the
        // run's size are read under the write lock.
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let now = ts(self.clock.now());
        let (seq, bytes, first_at) = match run_row(&mut tx, run_id).await? {
            Some(run) if run.owner != *owner => {
                bail!("run '{run_id}' belongs to another owner");
            }
            Some(run) if run.first_seq == 0 => return Ok(None),
            Some(run) => (run.last_seq + 1, run.bytes, run.first_at),
            None => (1, 0, now.clone()),
        };
        let seq = if bytes + arguments.len() > RUN_JOURNAL_MAX_BYTES {
            leave_marker(&mut tx, run_id, owner, &first_at).await?;
            None
        } else {
            let call = Some((tool, arguments.as_str()));
            insert_row(&mut tx, run_id, seq, owner, call, &now).await?;
            Some(seq)
        };
        tx.commit().await?;
        Ok(seq)
    }

    async fn finish(&self, run_id: &str, seq: i64, result: &Value) -> Result<Recording> {
        let result = serde_json::to_string(result)?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        // Gone with the run: over the limit, deleted or swept.
        let Some(run) = run_row(&mut tx, run_id).await? else {
            return Ok(Recording::OverLimit);
        };
        if run.first_seq == 0 {
            return Ok(Recording::OverLimit);
        }
        let recording = if run.bytes + result.len() > RUN_JOURNAL_MAX_BYTES {
            leave_marker(&mut tx, run_id, &run.owner, &run.first_at).await?;
            Recording::OverLimit
        } else {
            sqlx::query("UPDATE sandbox_run_calls SET result = ?3 WHERE run_id = ?1 AND seq = ?2")
                .bind(run_id)
                .bind(seq)
                .bind(result)
                .execute(&mut *tx)
                .await?;
            Recording::Kept
        };
        tx.commit().await?;
        Ok(recording)
    }

    async fn discard(&self, run_id: &str, seq: i64) -> Result<()> {
        sqlx::query("DELETE FROM sandbox_run_calls WHERE run_id = ?1 AND seq = ?2 AND seq > 0")
            .bind(run_id)
            .bind(seq)
            .execute(&self.pool)
            .await?;
        Ok(())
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
    last_seq: i64,
    /// `None` once the run passed the size limit.
    calls: Option<Vec<RunCall>>,
}

/// The encoded size of the arguments and results of `calls`.
fn size_of(calls: &[RunCall]) -> usize {
    calls
        .iter()
        .map(|call| {
            call.arguments.to_string().len()
                + call.result.as_ref().map_or(0, |r| r.to_string().len())
        })
        .sum()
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
    async fn start(
        &self,
        run_id: &str,
        owner: &RunOwner,
        tool: &str,
        arguments: &Value,
    ) -> Result<Option<i64>> {
        let now = self.clock.now();
        let mut runs = self.lock();
        let run = runs.entry(run_id.to_string()).or_insert_with(|| Run {
            owner: owner.clone(),
            first_at: now,
            last_seq: 0,
            calls: Some(Vec::new()),
        });
        if run.owner != *owner {
            bail!("run '{run_id}' belongs to another owner");
        }
        let Some(calls) = &mut run.calls else {
            return Ok(None);
        };
        if size_of(calls) + arguments.to_string().len() > RUN_JOURNAL_MAX_BYTES {
            run.calls = None;
            return Ok(None);
        }
        run.last_seq += 1;
        calls.push(RunCall {
            seq: run.last_seq,
            tool: tool.to_string(),
            arguments: arguments.clone(),
            result: None,
        });
        Ok(Some(run.last_seq))
    }

    async fn finish(&self, run_id: &str, seq: i64, result: &Value) -> Result<Recording> {
        let mut runs = self.lock();
        let Some(run) = runs.get_mut(run_id) else {
            return Ok(Recording::OverLimit);
        };
        let Some(calls) = &mut run.calls else {
            return Ok(Recording::OverLimit);
        };
        if size_of(calls) + result.to_string().len() > RUN_JOURNAL_MAX_BYTES {
            run.calls = None;
            return Ok(Recording::OverLimit);
        }
        if let Some(call) = calls.iter_mut().find(|call| call.seq == seq) {
            call.result = Some(result.clone());
        }
        Ok(Recording::Kept)
    }

    async fn discard(&self, run_id: &str, seq: i64) -> Result<()> {
        if let Some(calls) = self.lock().get_mut(run_id).and_then(|r| r.calls.as_mut()) {
            calls.retain(|call| call.seq != seq);
        }
        Ok(())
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
