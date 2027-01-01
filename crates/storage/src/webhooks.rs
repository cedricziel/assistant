//! Outgoing webhook persistence — CRUD and verification tracking.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use assistant_core::clock::{Clock, SystemClock};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{Row, SqlitePool};

/// A persisted webhook record.
#[derive(Debug, Clone)]
pub struct WebhookRecord {
    pub id: String,
    pub agent_id: String,
    pub name: String,
    pub url: String,
    pub secret: String,
    pub event_types: Vec<String>,
    pub active: bool,
    pub verified_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Trait-based interface for outgoing webhook persistence.
#[async_trait]
pub trait WebhookStore: Send + Sync {
    /// Create a new webhook row.
    async fn create(
        &self,
        id: &str,
        name: &str,
        url: &str,
        secret: &str,
        event_types: &[String],
    ) -> Result<()>;

    /// Fetch a webhook by ID.
    async fn get(&self, id: &str) -> Result<Option<WebhookRecord>>;

    /// List all webhooks for the configured agent.
    async fn list(&self) -> Result<Vec<WebhookRecord>>;

    /// Update mutable fields of a webhook.
    async fn update(
        &self,
        id: &str,
        name: &str,
        url: &str,
        event_types: &[String],
        active: bool,
    ) -> Result<bool>;

    /// Delete a webhook. Returns `true` if a row was deleted.
    async fn delete(&self, id: &str) -> Result<bool>;

    /// Mark a webhook as verified.
    async fn mark_verified(&self, id: &str) -> Result<bool>;

    /// Toggle the `active` flag.
    async fn toggle_active(&self, id: &str) -> Result<bool>;

    /// Replace the webhook secret.
    async fn rotate_secret(&self, id: &str, new_secret: &str) -> Result<bool>;

    /// List all active webhooks whose `event_types` contains `event_topic`.
    async fn list_active_for_event(&self, event_topic: &str) -> Result<Vec<WebhookRecord>>;
}

/// SQLite-backed store for outgoing webhooks.
pub struct SqliteWebhookStore {
    pool: SqlitePool,
    agent_id: String,
    /// Clock for row timestamps. Default `Arc::new(SystemClock)`.
    clock: Arc<dyn Clock>,
}

impl SqliteWebhookStore {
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
impl WebhookStore for SqliteWebhookStore {
    /// Insert a new webhook.
    async fn create(
        &self,
        id: &str,
        name: &str,
        url: &str,
        secret: &str,
        event_types: &[String],
    ) -> Result<()> {
        let now = self.clock.now();
        let events_json = serde_json::to_string(event_types)?;
        sqlx::query(
            "INSERT INTO webhooks (id, agent_id, name, url, secret, event_types, active, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
        )
        .bind(id)
        .bind(&self.agent_id)
        .bind(name)
        .bind(url)
        .bind(secret)
        .bind(&events_json)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Fetch a single webhook by ID.
    async fn get(&self, id: &str) -> Result<Option<WebhookRecord>> {
        let row = sqlx::query(
            "SELECT id, agent_id, name, url, secret, event_types, active, verified_at, created_at, updated_at \
             FROM webhooks WHERE id = ?1 AND agent_id = ?2",
        )
        .bind(id)
        .bind(&self.agent_id)
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some(r) => Ok(Some(parse_row(r)?)),
            None => Ok(None),
        }
    }

    /// List all webhooks ordered by creation time (newest first).
    async fn list(&self) -> Result<Vec<WebhookRecord>> {
        let rows = sqlx::query(
            "SELECT id, agent_id, name, url, secret, event_types, active, verified_at, created_at, updated_at \
             FROM webhooks WHERE agent_id = ?1 ORDER BY created_at DESC",
        )
        .bind(&self.agent_id)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(parse_row).collect()
    }

    /// Update an existing webhook's mutable fields.
    async fn update(
        &self,
        id: &str,
        name: &str,
        url: &str,
        event_types: &[String],
        active: bool,
    ) -> Result<bool> {
        let now = self.clock.now();
        let events_json = serde_json::to_string(event_types)?;
        let result = sqlx::query(
            "UPDATE webhooks SET name = ?1, url = ?2, event_types = ?3, active = ?4, updated_at = ?5 \
             WHERE id = ?6 AND agent_id = ?7",
        )
        .bind(name)
        .bind(url)
        .bind(&events_json)
        .bind(active)
        .bind(now)
        .bind(id)
        .bind(&self.agent_id)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// Delete a webhook by ID.
    async fn delete(&self, id: &str) -> Result<bool> {
        let result = sqlx::query("DELETE FROM webhooks WHERE id = ?1 AND agent_id = ?2")
            .bind(id)
            .bind(&self.agent_id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    /// Record a successful verification timestamp.
    async fn mark_verified(&self, id: &str) -> Result<bool> {
        let now = self.clock.now();
        let result = sqlx::query(
            "UPDATE webhooks
                 SET verified_at = ?1, updated_at = ?1
                 WHERE id = ?2 AND agent_id = ?3",
        )
        .bind(now)
        .bind(id)
        .bind(&self.agent_id)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// Toggle the active flag on a webhook.
    async fn toggle_active(&self, id: &str) -> Result<bool> {
        let now = self.clock.now();
        let result = sqlx::query(
            "UPDATE webhooks
                 SET active = 1 - active, updated_at = ?1
                 WHERE id = ?2 AND agent_id = ?3",
        )
        .bind(now)
        .bind(id)
        .bind(&self.agent_id)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// Regenerate the HMAC secret for a webhook. Clears `verified_at` since the
    /// old secret is no longer valid.
    async fn rotate_secret(&self, id: &str, new_secret: &str) -> Result<bool> {
        let now = self.clock.now();
        let result = sqlx::query(
            "UPDATE webhooks
             SET secret = ?1, verified_at = NULL, updated_at = ?2
             WHERE id = ?3 AND agent_id = ?4",
        )
        .bind(new_secret)
        .bind(now)
        .bind(id)
        .bind(&self.agent_id)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// List active webhooks subscribed to a specific event topic.
    async fn list_active_for_event(&self, event_topic: &str) -> Result<Vec<WebhookRecord>> {
        let rows = sqlx::query(
            "SELECT id, agent_id, name, url, secret, event_types, active, verified_at, created_at, updated_at \
             FROM webhooks \
             WHERE agent_id = ?1 AND active = 1",
        )
        .bind(&self.agent_id)
        .fetch_all(&self.pool)
        .await?;

        let mut items = Vec::new();
        for row in rows {
            let record = parse_row(row)?;
            if record
                .event_types
                .iter()
                .any(|ev| ev.eq_ignore_ascii_case(event_topic))
            {
                items.push(record);
            }
        }
        Ok(items)
    }
}

fn parse_row(row: sqlx::sqlite::SqliteRow) -> Result<WebhookRecord> {
    let events_json: String = row.try_get("event_types")?;
    let event_types: Vec<String> = serde_json::from_str(&events_json)
        .with_context(|| format!("malformed event_types JSON: {events_json}"))?;
    let active_int: i32 = row.try_get("active")?;

    Ok(WebhookRecord {
        id: row.try_get("id")?,
        agent_id: row.try_get("agent_id")?,
        name: row.try_get("name")?,
        url: row.try_get("url")?,
        secret: row.try_get("secret")?,
        event_types,
        active: active_int != 0,
        verified_at: row.try_get("verified_at")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

// ---------------------------------------------------------------------------
// In-memory implementation
// ---------------------------------------------------------------------------

/// In-memory [`WebhookStore`]. Webhooks live in a HashMap keyed by ID.
pub struct InMemoryWebhookStore {
    state: Arc<Mutex<HashMap<String, WebhookRecord>>>,
    agent_id: String,
    clock: Arc<dyn Clock>,
}

impl InMemoryWebhookStore {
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

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, WebhookRecord>> {
        match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }
}

impl Default for InMemoryWebhookStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl WebhookStore for InMemoryWebhookStore {
    async fn create(
        &self,
        id: &str,
        name: &str,
        url: &str,
        secret: &str,
        event_types: &[String],
    ) -> Result<()> {
        let now = self.clock.now();
        let mut state = self.lock();
        state.insert(
            id.to_string(),
            WebhookRecord {
                id: id.to_string(),
                agent_id: self.agent_id.clone(),
                name: name.to_string(),
                url: url.to_string(),
                secret: secret.to_string(),
                event_types: event_types.to_vec(),
                active: true,
                verified_at: None,
                created_at: now,
                updated_at: now,
            },
        );
        Ok(())
    }

    async fn get(&self, id: &str) -> Result<Option<WebhookRecord>> {
        let state = self.lock();
        Ok(state
            .get(id)
            .filter(|w| w.agent_id == self.agent_id)
            .cloned())
    }

    async fn list(&self) -> Result<Vec<WebhookRecord>> {
        let state = self.lock();
        let mut out: Vec<WebhookRecord> = state
            .values()
            .filter(|w| w.agent_id == self.agent_id)
            .cloned()
            .collect();
        out.sort_by_key(|w| std::cmp::Reverse(w.created_at));
        Ok(out)
    }

    async fn update(
        &self,
        id: &str,
        name: &str,
        url: &str,
        event_types: &[String],
        active: bool,
    ) -> Result<bool> {
        let now = self.clock.now();
        let mut state = self.lock();
        if let Some(w) = state.get_mut(id)
            && w.agent_id == self.agent_id
        {
            w.name = name.to_string();
            w.url = url.to_string();
            w.event_types = event_types.to_vec();
            w.active = active;
            w.updated_at = now;
            return Ok(true);
        }
        Ok(false)
    }

    async fn delete(&self, id: &str) -> Result<bool> {
        let mut state = self.lock();
        if state
            .get(id)
            .map(|w| w.agent_id == self.agent_id)
            .unwrap_or(false)
        {
            state.remove(id);
            return Ok(true);
        }
        Ok(false)
    }

    async fn mark_verified(&self, id: &str) -> Result<bool> {
        let now = self.clock.now();
        let mut state = self.lock();
        if let Some(w) = state.get_mut(id)
            && w.agent_id == self.agent_id
        {
            w.verified_at = Some(now);
            w.updated_at = now;
            return Ok(true);
        }
        Ok(false)
    }

    async fn toggle_active(&self, id: &str) -> Result<bool> {
        let now = self.clock.now();
        let mut state = self.lock();
        if let Some(w) = state.get_mut(id)
            && w.agent_id == self.agent_id
        {
            w.active = !w.active;
            w.updated_at = now;
            return Ok(true);
        }
        Ok(false)
    }

    async fn rotate_secret(&self, id: &str, new_secret: &str) -> Result<bool> {
        let now = self.clock.now();
        let mut state = self.lock();
        if let Some(w) = state.get_mut(id)
            && w.agent_id == self.agent_id
        {
            w.secret = new_secret.to_string();
            w.verified_at = None;
            w.updated_at = now;
            return Ok(true);
        }
        Ok(false)
    }

    async fn list_active_for_event(&self, event_topic: &str) -> Result<Vec<WebhookRecord>> {
        let state = self.lock();
        let out: Vec<WebhookRecord> = state
            .values()
            .filter(|w| w.active && w.event_types.iter().any(|t| t == event_topic))
            .cloned()
            .collect();
        Ok(out)
    }
}
