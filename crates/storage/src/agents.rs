//! Subagent lifecycle persistence.

use std::sync::Arc;

use anyhow::Result;
use assistant_core::clock::{Clock, SystemClock};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{Row, SqlitePool};

/// Status of a subagent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl AgentStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Running,
        }
    }
}

/// A single agent record.
#[derive(Debug, Clone)]
pub struct AgentRecord {
    pub id: String,
    pub parent_agent_id: Option<String>,
    pub parent_conversation_id: String,
    pub conversation_id: String,
    pub task: String,
    pub status: AgentStatus,
    pub depth: i64,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub result_summary: Option<String>,
}

/// SQLite-backed store for subagent lifecycle records.
/// Trait-based interface for subagent process persistence.
#[async_trait]
pub trait AgentStore: Send + Sync {
    /// Insert a new agent record in `running` status.
    async fn create(
        &self,
        id: &str,
        parent_agent_id: Option<&str>,
        parent_conversation_id: &str,
        conversation_id: &str,
        task: &str,
        depth: u32,
    ) -> Result<()>;

    /// Mark an agent as completed/failed/cancelled.
    async fn complete(
        &self,
        id: &str,
        status: AgentStatus,
        result_summary: Option<&str>,
    ) -> Result<()>;

    /// Mark the agent as cancelled if it is still `running`, and if its run is
    /// the one in `conversation_id` when that is given.
    async fn cancel_running(
        &self,
        id: &str,
        conversation_id: Option<&str>,
        result_summary: &str,
    ) -> Result<()>;

    /// Fetch a single agent record by ID.
    async fn get(&self, id: &str) -> Result<Option<AgentRecord>>;

    /// List all subagents spawned within a parent conversation.
    async fn list_by_parent_conversation(
        &self,
        parent_conversation_id: &str,
    ) -> Result<Vec<AgentRecord>>;
}

pub struct SqliteAgentStore {
    pool: SqlitePool,
    /// Clock for row timestamps. Default `Arc::new(SystemClock)`.
    clock: Arc<dyn Clock>,
}

impl SqliteAgentStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            clock: Arc::new(SystemClock),
        }
    }

    /// Inject a [`Clock`] implementation.
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }
}

#[async_trait]
impl AgentStore for SqliteAgentStore {
    /// Insert a new agent record in `running` status.
    async fn create(
        &self,
        id: &str,
        parent_agent_id: Option<&str>,
        parent_conversation_id: &str,
        conversation_id: &str,
        task: &str,
        depth: u32,
    ) -> Result<()> {
        let now = self.clock.now();
        sqlx::query(
            "INSERT INTO agents \
                (id, parent_agent_id, parent_conversation_id, conversation_id, task, status, depth, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, 'running', ?6, ?7)",
        )
        .bind(id)
        .bind(parent_agent_id)
        .bind(parent_conversation_id)
        .bind(conversation_id)
        .bind(task)
        .bind(depth)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Mark an agent as completed or failed and record a result summary.
    async fn complete(
        &self,
        id: &str,
        status: AgentStatus,
        result_summary: Option<&str>,
    ) -> Result<()> {
        let now = self.clock.now();
        sqlx::query(
            "UPDATE agents SET status = ?1, completed_at = ?2, result_summary = ?3 WHERE id = ?4",
        )
        .bind(status.as_str())
        .bind(now)
        .bind(result_summary)
        .bind(id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn cancel_running(
        &self,
        id: &str,
        conversation_id: Option<&str>,
        result_summary: &str,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE agents SET status = 'cancelled', completed_at = ?1, result_summary = ?2 \
             WHERE id = ?3 AND (?4 IS NULL OR conversation_id = ?4) \
               AND status = 'running'",
        )
        .bind(self.clock.now())
        .bind(result_summary)
        .bind(id)
        .bind(conversation_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Fetch a single agent by ID.
    async fn get(&self, id: &str) -> Result<Option<AgentRecord>> {
        let row = sqlx::query(
            "SELECT id, parent_agent_id, parent_conversation_id, conversation_id, \
                    task, status, depth, created_at, completed_at, result_summary \
             FROM agents WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some(r) => Ok(Some(parse_row(r)?)),
            None => Ok(None),
        }
    }

    /// List agents spawned within a given parent conversation.
    async fn list_by_parent_conversation(
        &self,
        parent_conversation_id: &str,
    ) -> Result<Vec<AgentRecord>> {
        let rows = sqlx::query(
            "SELECT id, parent_agent_id, parent_conversation_id, conversation_id, \
                    task, status, depth, created_at, completed_at, result_summary \
             FROM agents WHERE parent_conversation_id = ?1 \
             ORDER BY created_at ASC",
        )
        .bind(parent_conversation_id)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(parse_row).collect()
    }
}

fn parse_row(row: sqlx::sqlite::SqliteRow) -> Result<AgentRecord> {
    Ok(AgentRecord {
        id: row.try_get("id")?,
        parent_agent_id: row.try_get("parent_agent_id")?,
        parent_conversation_id: row.try_get("parent_conversation_id")?,
        conversation_id: row.try_get("conversation_id")?,
        task: row.try_get("task")?,
        status: AgentStatus::parse(row.try_get::<String, _>("status")?.as_str()),
        depth: row.try_get("depth")?,
        created_at: row.try_get("created_at")?,
        completed_at: row.try_get("completed_at")?,
        result_summary: row.try_get("result_summary")?,
    })
}
