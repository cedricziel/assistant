//! Scheduled task persistence (cron-style recurring prompts and one-shot tasks).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use assistant_core::clock::{Clock, SystemClock};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

/// A single scheduled task row.
#[derive(Debug, Clone)]
pub struct ScheduledTask {
    pub id: Uuid,
    pub agent_id: String,
    pub name: String,
    pub cron_expr: String,
    pub prompt: String,
    pub enabled: bool,
    pub once: bool,
    pub last_run: Option<DateTime<Utc>>,
    pub next_run: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Fields of a [`ScheduledTask`] to change. `None` keeps the stored value.
#[derive(Debug, Clone, Default)]
pub struct TaskChanges {
    pub name: Option<String>,
    pub cron_expr: Option<String>,
    pub prompt: Option<String>,
    pub enabled: Option<bool>,
    pub once: Option<bool>,
    pub next_run: Option<DateTime<Utc>>,
}

/// Trait-based interface for scheduled task persistence.
#[async_trait]
pub trait ScheduledTaskStore: Send + Sync {
    async fn insert(
        &self,
        name: &str,
        cron_expr: &str,
        prompt: &str,
        once: bool,
        next_run: Option<DateTime<Utc>>,
    ) -> Result<Uuid>;

    async fn due_tasks(&self, now: DateTime<Utc>) -> Result<Vec<ScheduledTask>>;

    async fn list_all(&self) -> Result<Vec<ScheduledTask>>;

    /// Record a run that was due at `last_run` and set the next one. No next
    /// run disables the task. If the task got a later time since it was read
    /// as due, only `last_run` changes.
    async fn record_run(
        &self,
        id: Uuid,
        last_run: DateTime<Utc>,
        next_run: Option<DateTime<Utc>>,
    ) -> Result<()>;

    /// Change a task. Returns `false` when the persona has no such task.
    async fn update(&self, id: Uuid, changes: &TaskChanges) -> Result<bool>;

    async fn delete(&self, id: Uuid) -> Result<bool>;

    async fn find_by_name(&self, name: &str) -> Result<Option<ScheduledTask>>;
}

/// SQLite-backed store for scheduled tasks.
pub struct SqliteScheduledTaskStore {
    pool: SqlitePool,
    agent_id: String,
    /// Clock for row timestamps. Default `Arc::new(SystemClock)`.
    clock: Arc<dyn Clock>,
}

impl SqliteScheduledTaskStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            agent_id: "default".to_string(),
            clock: Arc::new(SystemClock),
        }
    }

    pub fn for_agent(pool: SqlitePool, agent_id: impl Into<String>) -> Self {
        Self {
            pool,
            agent_id: agent_id.into(),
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
impl ScheduledTaskStore for SqliteScheduledTaskStore {
    /// Insert a new scheduled task.
    async fn insert(
        &self,
        name: &str,
        cron_expr: &str,
        prompt: &str,
        once: bool,
        next_run: Option<DateTime<Utc>>,
    ) -> Result<Uuid> {
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let now = self.clock.now();

        sqlx::query(
            "INSERT INTO scheduled_tasks \
                (id, agent_id, name, cron_expr, prompt, enabled, once, next_run, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, TRUE, ?6, ?7, ?8)",
        )
        .bind(&id_str)
        .bind(&self.agent_id)
        .bind(name)
        .bind(cron_expr)
        .bind(prompt)
        .bind(once)
        .bind(next_run)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(id)
    }

    /// List all enabled tasks whose next_run is at or before `now`.
    async fn due_tasks(&self, now: DateTime<Utc>) -> Result<Vec<ScheduledTask>> {
        let rows = sqlx::query(
            "SELECT id, agent_id, name, cron_expr, prompt, enabled, once, last_run, next_run, created_at \
             FROM scheduled_tasks \
             WHERE agent_id = ?1 AND enabled = TRUE AND next_run <= ?2 \
             ORDER BY next_run ASC",
        )
        .bind(&self.agent_id)
        .bind(now)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(parse_row).collect()
    }

    /// List all tasks.
    async fn list_all(&self) -> Result<Vec<ScheduledTask>> {
        let rows = sqlx::query(
            "SELECT id, agent_id, name, cron_expr, prompt, enabled, once, last_run, next_run, created_at \
             FROM scheduled_tasks WHERE agent_id = ?1 ORDER BY created_at ASC",
        )
        .bind(&self.agent_id)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(parse_row).collect()
    }

    async fn record_run(
        &self,
        id: Uuid,
        last_run: DateTime<Utc>,
        next_run: Option<DateTime<Utc>>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE scheduled_tasks
             SET last_run = ?1,
                 next_run = CASE WHEN next_run <= ?1 THEN ?2 ELSE next_run END,
                 enabled = CASE WHEN next_run <= ?1 AND ?2 IS NULL THEN FALSE ELSE enabled END
             WHERE id = ?3 AND agent_id = ?4",
        )
        .bind(last_run)
        .bind(next_run)
        .bind(id.to_string())
        .bind(&self.agent_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn update(&self, id: Uuid, changes: &TaskChanges) -> Result<bool> {
        let result = sqlx::query(
            "UPDATE scheduled_tasks
             SET name = COALESCE(?1, name),
                 cron_expr = COALESCE(?2, cron_expr),
                 prompt = COALESCE(?3, prompt),
                 enabled = COALESCE(?4, enabled),
                 once = COALESCE(?5, once),
                 next_run = COALESCE(?6, next_run)
             WHERE id = ?7 AND agent_id = ?8",
        )
        .bind(&changes.name)
        .bind(&changes.cron_expr)
        .bind(&changes.prompt)
        .bind(changes.enabled)
        .bind(changes.once)
        .bind(changes.next_run)
        .bind(id.to_string())
        .bind(&self.agent_id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Delete a task permanently.
    async fn delete(&self, id: Uuid) -> Result<bool> {
        let result = sqlx::query("DELETE FROM scheduled_tasks WHERE id = ?1 AND agent_id = ?2")
            .bind(id.to_string())
            .bind(&self.agent_id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Find a task by name (case-insensitive).
    async fn find_by_name(&self, name: &str) -> Result<Option<ScheduledTask>> {
        let row = sqlx::query(
            "SELECT id, agent_id, name, cron_expr, prompt, enabled, once, last_run, next_run, created_at \
             FROM scheduled_tasks WHERE agent_id = ?1 AND LOWER(name) = LOWER(?2) LIMIT 1",
        )
        .bind(&self.agent_id)
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;

        row.map(parse_row).transpose()
    }
}

fn parse_row(r: sqlx::sqlite::SqliteRow) -> Result<ScheduledTask> {
    let raw_id: String = r.get("id");
    Ok(ScheduledTask {
        id: Uuid::parse_str(&raw_id)?,
        agent_id: r.get("agent_id"),
        name: r.get("name"),
        cron_expr: r.get("cron_expr"),
        prompt: r.get("prompt"),
        enabled: r.get("enabled"),
        once: r.get("once"),
        last_run: r.get("last_run"),
        next_run: r.get("next_run"),
        created_at: r.get("created_at"),
    })
}

// ---------------------------------------------------------------------------
// In-memory implementation
// ---------------------------------------------------------------------------

/// In-memory [`ScheduledTaskStore`]. HashMap<id, ScheduledTask>.
pub struct InMemoryScheduledTaskStore {
    state: Arc<Mutex<HashMap<Uuid, ScheduledTask>>>,
    agent_id: String,
    clock: Arc<dyn Clock>,
}

impl InMemoryScheduledTaskStore {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(HashMap::new())),
            agent_id: "default".to_string(),
            clock: Arc::new(SystemClock),
        }
    }

    pub fn for_agent(agent_id: impl Into<String>) -> Self {
        Self {
            state: Arc::new(Mutex::new(HashMap::new())),
            agent_id: agent_id.into(),
            clock: Arc::new(SystemClock),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, ScheduledTask>> {
        match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }
}

impl Default for InMemoryScheduledTaskStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ScheduledTaskStore for InMemoryScheduledTaskStore {
    async fn insert(
        &self,
        name: &str,
        cron_expr: &str,
        prompt: &str,
        once: bool,
        next_run: Option<DateTime<Utc>>,
    ) -> Result<Uuid> {
        let id = Uuid::new_v4();
        let now = self.clock.now();
        let mut state = self.lock();
        state.insert(
            id,
            ScheduledTask {
                id,
                agent_id: self.agent_id.clone(),
                name: name.to_string(),
                cron_expr: cron_expr.to_string(),
                prompt: prompt.to_string(),
                enabled: true,
                once,
                last_run: None,
                next_run,
                created_at: now,
            },
        );
        Ok(id)
    }

    async fn due_tasks(&self, now: DateTime<Utc>) -> Result<Vec<ScheduledTask>> {
        let state = self.lock();
        let mut out: Vec<ScheduledTask> = state
            .values()
            .filter(|t| t.agent_id == self.agent_id && t.enabled)
            .filter(|t| t.next_run.is_some_and(|nr| nr <= now))
            .cloned()
            .collect();
        out.sort_by_key(|t| t.next_run);
        Ok(out)
    }

    async fn list_all(&self) -> Result<Vec<ScheduledTask>> {
        let state = self.lock();
        let mut out: Vec<ScheduledTask> = state
            .values()
            .filter(|t| t.agent_id == self.agent_id)
            .cloned()
            .collect();
        out.sort_by_key(|t| t.created_at);
        Ok(out)
    }

    async fn record_run(
        &self,
        id: Uuid,
        last_run: DateTime<Utc>,
        next_run: Option<DateTime<Utc>>,
    ) -> Result<()> {
        let mut state = self.lock();
        if let Some(t) = state.get_mut(&id)
            && t.agent_id == self.agent_id
        {
            t.last_run = Some(last_run);
            if t.next_run.is_some_and(|at| at <= last_run) {
                t.next_run = next_run;
                t.enabled &= next_run.is_some();
            }
        }
        Ok(())
    }

    async fn update(&self, id: Uuid, changes: &TaskChanges) -> Result<bool> {
        let mut state = self.lock();
        let Some(task) = state.get_mut(&id).filter(|t| t.agent_id == self.agent_id) else {
            return Ok(false);
        };
        let TaskChanges {
            name,
            cron_expr,
            prompt,
            enabled,
            once,
            next_run,
        } = changes.clone();
        task.name = name.unwrap_or_else(|| task.name.clone());
        task.cron_expr = cron_expr.unwrap_or_else(|| task.cron_expr.clone());
        task.prompt = prompt.unwrap_or_else(|| task.prompt.clone());
        task.enabled = enabled.unwrap_or(task.enabled);
        task.once = once.unwrap_or(task.once);
        task.next_run = next_run.or(task.next_run);
        Ok(true)
    }

    async fn delete(&self, id: Uuid) -> Result<bool> {
        let mut state = self.lock();
        if state
            .get(&id)
            .map(|t| t.agent_id == self.agent_id)
            .unwrap_or(false)
        {
            state.remove(&id);
            return Ok(true);
        }
        Ok(false)
    }

    async fn find_by_name(&self, name: &str) -> Result<Option<ScheduledTask>> {
        let state = self.lock();
        Ok(state
            .values()
            .find(|t| t.agent_id == self.agent_id && t.name.eq_ignore_ascii_case(name))
            .cloned())
    }
}
