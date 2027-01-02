//! SQLite-backed [`MessageBus`] implementation.
//!
//! Uses a single `bus_messages` table as a durable, topic-based work queue.
//! A claim is one `UPDATE ... RETURNING` statement, and SQLite serialises
//! writes, so exactly one worker wins the race for a given message.
//!
//! Routing is handled via metadata columns (`agent_id`, `user_id`,
//! `conversation_id`, `batch_id`) and dynamic WHERE-clause construction
//! in [`claim_filtered`](MessageBus::claim_filtered).
//!
//! Every claim increments `delivery_count`. [`nack_delayed`](MessageBus::nack_delayed)
//! stamps `visible_at` so the message stays unclaimable until the delay has
//! passed.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use assistant_core::clock::{Clock, SystemClock};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};
use tracing::debug;
use uuid::Uuid;

use assistant_core::{BusMessage, ClaimFilter, MessageBus, MessageStatus, PublishRequest};

/// All columns selected in queries — keeps SELECT lists consistent.
const SELECT_COLS: &str = "\
    id, topic, payload, status, \
    user_id, agent_id, \
    conversation_id, interface, reply_to, \
    correlation_id, causation_id, batch_id, \
    created_at, claimed_at, claimed_by, delivery_count";

/// SQLite-backed message bus.
pub struct SqliteMessageBus {
    pool: SqlitePool,
    /// Clock for row timestamps. Default `Arc::new(SystemClock)`.
    clock: Arc<dyn Clock>,
}

impl SqliteMessageBus {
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

/// The condition selecting the messages a claim may take at `now`. Every value
/// is bound.
fn push_claimable<'a>(
    builder: &mut QueryBuilder<Sqlite>,
    topic: &'a str,
    now: DateTime<Utc>,
    filter: &'a ClaimFilter,
) {
    builder.push("topic = ").push_bind(topic.to_owned());
    builder.push(" AND status = 'pending' AND (visible_at IS NULL OR visible_at <= ");
    builder.push_bind(now);
    builder.push(")");

    if let Some(ref agent) = filter.agent_id {
        builder.push(" AND agent_id = ").push_bind(agent.clone());
    }
    if let Some(ref user) = filter.user_id {
        builder.push(" AND user_id = ").push_bind(user.clone());
    }
    if let Some(ref conv) = filter.conversation_id {
        builder
            .push(" AND conversation_id = ")
            .push_bind(conv.to_string());
    }
    if let Some(ref batch) = filter.batch_id {
        builder
            .push(" AND batch_id = ")
            .push_bind(batch.to_string());
    }
    if let Some(ref iface) = filter.interface {
        builder.push(" AND interface = ").push_bind(iface.clone());
    }
}

impl SqliteMessageBus {
    /// Return a claimed message to `pending`, hidden until `visible_at` when set.
    async fn release(&self, message_id: Uuid, visible_at: Option<DateTime<Utc>>) -> Result<()> {
        sqlx::query(
            "UPDATE bus_messages \
             SET status = 'pending', claimed_at = NULL, claimed_by = NULL, visible_at = ?2 \
             WHERE id = ?1",
        )
        .bind(message_id.to_string())
        .bind(visible_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[async_trait]
impl MessageBus for SqliteMessageBus {
    async fn publish(&self, req: PublishRequest) -> Result<Uuid> {
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let payload_str = serde_json::to_string(&req.payload)?;
        let now = self.clock.now();
        let conv_str = req.conversation_id.map(|c| c.to_string());
        let corr_str = req.correlation_id.map(|c| c.to_string());
        let cause_str = req.causation_id.map(|c| c.to_string());
        let batch_str = req.batch_id.map(|b| b.to_string());

        sqlx::query(
            "INSERT INTO bus_messages \
                (id, topic, payload, status, \
                 user_id, agent_id, \
                 conversation_id, interface, reply_to, \
                 correlation_id, causation_id, batch_id, \
                 created_at) \
             VALUES (?1, ?2, ?3, 'pending', \
                     ?4, ?5, \
                     ?6, ?7, ?8, \
                     ?9, ?10, ?11, \
                     ?12)",
        )
        .bind(&id_str)
        .bind(&req.topic)
        .bind(&payload_str)
        .bind(&req.user_id)
        .bind(&req.agent_id)
        .bind(&conv_str)
        .bind(&req.interface)
        .bind(&req.reply_to)
        .bind(&corr_str)
        .bind(&cause_str)
        .bind(&batch_str)
        .bind(now)
        .execute(&self.pool)
        .await?;

        debug!(id = %id, topic = %req.topic, "published bus message");
        Ok(id)
    }

    async fn claim_filtered(
        &self,
        topic: &str,
        worker_id: &str,
        filter: &ClaimFilter,
    ) -> Result<Option<BusMessage>> {
        let now = self.clock.now();

        // Look before writing: an `UPDATE` takes the write lock even when it
        // matches nothing, and every idle worker and waiting submitter polls here.
        let mut probe: QueryBuilder<Sqlite> =
            QueryBuilder::new("SELECT 1 FROM bus_messages WHERE ");
        push_claimable(&mut probe, topic, now, filter);
        probe.push(" LIMIT 1");
        if probe.build().fetch_optional(&self.pool).await?.is_none() {
            return Ok(None);
        }

        let mut conn = self.pool.acquire().await?;
        sqlx::query("PRAGMA busy_timeout = 5000;")
            .execute(&mut *conn)
            .await?;

        // Claim the oldest pending message matching the optional routing
        // filters. Only the constant `SELECT_COLS` column list is pushed as
        // raw SQL.
        let mut builder: QueryBuilder<Sqlite> = QueryBuilder::new(
            "UPDATE bus_messages SET status = 'claimed', delivery_count = delivery_count + 1, \
             claimed_at = ",
        );
        builder.push_bind(now);
        builder.push(", claimed_by = ");
        builder.push_bind(worker_id);
        builder.push(" WHERE id = ( SELECT id FROM bus_messages WHERE ");
        push_claimable(&mut builder, topic, now, filter);
        builder.push(" ORDER BY created_at ASC LIMIT 1 ) RETURNING ");
        builder.push(SELECT_COLS);

        // `fetch_all` runs the statement to its end, so a failed commit is an
        // error here rather than a claim that did not happen.
        let row = builder.build().fetch_all(&mut *conn).await?.pop();

        match row {
            Some(r) => {
                let msg = parse_row(r)?;
                debug!(id = %msg.id, topic = %topic, worker = %worker_id, "claimed bus message");
                Ok(Some(msg))
            }
            None => Ok(None),
        }
    }

    async fn ack(&self, message_id: Uuid) -> Result<()> {
        sqlx::query("UPDATE bus_messages SET status = 'done' WHERE id = ?1")
            .bind(message_id.to_string())
            .execute(&self.pool)
            .await?;
        debug!(id = %message_id, "acked bus message");
        Ok(())
    }

    async fn nack(&self, message_id: Uuid) -> Result<()> {
        self.release(message_id, None).await?;
        debug!(id = %message_id, "nacked bus message");
        Ok(())
    }

    async fn nack_delayed(&self, message_id: Uuid, delay: Duration) -> Result<()> {
        let visible_at = self.clock.now() + chrono::Duration::from_std(delay)?;
        self.release(message_id, Some(visible_at)).await?;
        debug!(id = %message_id, delay_secs = delay.as_secs(), "nacked bus message with delay");
        Ok(())
    }

    async fn touch(&self, message_id: Uuid) -> Result<()> {
        sqlx::query("UPDATE bus_messages SET claimed_at = ?2 WHERE id = ?1 AND status = 'claimed'")
            .bind(message_id.to_string())
            .bind(self.clock.now())
            .execute(&self.pool)
            .await?;
        debug!(id = %message_id, "touched bus message claim");
        Ok(())
    }

    async fn fail(&self, message_id: Uuid) -> Result<()> {
        sqlx::query("UPDATE bus_messages SET status = 'failed' WHERE id = ?1")
            .bind(message_id.to_string())
            .execute(&self.pool)
            .await?;
        debug!(id = %message_id, "failed bus message");
        Ok(())
    }

    async fn list(
        &self,
        topic: &str,
        status: Option<MessageStatus>,
        limit: u32,
    ) -> Result<Vec<BusMessage>> {
        // The constant column list is pushed raw; topic, status, and limit are
        // all bound parameters.
        let mut builder: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT ");
        builder.push(SELECT_COLS);
        builder.push(" FROM bus_messages WHERE topic = ");
        builder.push_bind(topic);
        if let Some(s) = status {
            builder.push(" AND status = ").push_bind(s.to_string());
        }
        builder.push(" ORDER BY created_at ASC LIMIT ");
        builder.push_bind(limit);

        let rows = builder.build().fetch_all(&self.pool).await?;
        rows.into_iter().map(parse_row).collect()
    }

    async fn reap_stale(&self, timeout: Duration) -> Result<u64> {
        let cutoff = self.clock.now() - chrono::Duration::from_std(timeout)?;

        let result = sqlx::query(
            "UPDATE bus_messages \
             SET status = 'pending', claimed_at = NULL, claimed_by = NULL \
             WHERE status = 'claimed' AND claimed_at < ?1",
        )
        .bind(cutoff)
        .execute(&self.pool)
        .await?;

        let count = result.rows_affected();
        if count > 0 {
            debug!(count = count, "reaped stale bus messages");
        }
        Ok(count)
    }

    async fn purge(&self, older_than: DateTime<Utc>) -> Result<u64> {
        let result =
            sqlx::query("DELETE FROM bus_messages WHERE status = 'done' AND created_at < ?1")
                .bind(older_than)
                .execute(&self.pool)
                .await?;

        let count = result.rows_affected();
        if count > 0 {
            debug!(count = count, "purged completed bus messages");
        }
        Ok(count)
    }

    async fn has_active_message(&self, conversation_id: &str, topic: &str) -> Result<bool> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM bus_messages \
             WHERE conversation_id = ?1 \
               AND topic = ?2 \
               AND status IN ('pending', 'claimed')",
        )
        .bind(conversation_id)
        .bind(topic)
        .fetch_one(&self.pool)
        .await?;
        Ok(count > 0)
    }
}

// -- Row parsing ------------------------------------------------------------

fn parse_row(r: sqlx::sqlite::SqliteRow) -> Result<BusMessage> {
    let raw_id: String = r.get("id");
    let raw_payload: String = r.get("payload");
    let raw_status: String = r.get("status");
    let raw_conv: Option<String> = r.get("conversation_id");
    let raw_corr: Option<String> = r.get("correlation_id");
    let raw_cause: Option<String> = r.get("causation_id");
    let raw_batch: Option<String> = r.get("batch_id");

    Ok(BusMessage {
        id: Uuid::parse_str(&raw_id)?,
        topic: r.get("topic"),
        payload: serde_json::from_str(&raw_payload)?,
        status: MessageStatus::parse(&raw_status)?,
        user_id: r.get("user_id"),
        agent_id: r.get("agent_id"),
        conversation_id: raw_conv.map(|s| Uuid::parse_str(&s)).transpose()?,
        interface: r.get("interface"),
        reply_to: r.get("reply_to"),
        correlation_id: raw_corr.map(|s| Uuid::parse_str(&s)).transpose()?,
        causation_id: raw_cause.map(|s| Uuid::parse_str(&s)).transpose()?,
        batch_id: raw_batch.map(|s| Uuid::parse_str(&s)).transpose()?,
        created_at: r.get("created_at"),
        claimed_at: r.get("claimed_at"),
        claimed_by: r.get("claimed_by"),
        delivery_count: r.get::<i64, _>("delivery_count").max(0) as u32,
    })
}

// ---------------------------------------------------------------------------
// In-memory implementation
// ---------------------------------------------------------------------------

use std::collections::HashMap;
use std::sync::Mutex;

/// Internal envelope wrapping a BusMessage with delayed-redelivery support.
#[derive(Clone)]
struct BusEnvelope {
    msg: BusMessage,
    /// When set, the message is invisible to claim until `now >= visible_at`.
    visible_at: DateTime<Utc>,
}

#[derive(Default)]
struct BusMemoryState {
    by_id: HashMap<Uuid, BusEnvelope>,
}

/// In-memory [`MessageBus`] implementation.
///
/// Stores messages in a HashMap keyed by message id. Honors claim/ack/nack
/// transitions and topic + ClaimFilter routing. Pure FIFO within a topic
/// (no SQL `ORDER BY` — we sort by created_at).
pub struct InMemoryMessageBus {
    state: Arc<Mutex<BusMemoryState>>,
    clock: Arc<dyn Clock>,
}

impl InMemoryMessageBus {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(BusMemoryState::default())),
            clock: Arc::new(SystemClock),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BusMemoryState> {
        match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    /// Pure helper: find the earliest pending message in a topic matching
    /// the optional filter. Returns the message id.
    fn pick_claim_target(
        state: &BusMemoryState,
        topic: &str,
        now: DateTime<Utc>,
        filter: Option<&ClaimFilter>,
    ) -> Option<Uuid> {
        let mut candidates: Vec<(&Uuid, &BusEnvelope)> = state
            .by_id
            .iter()
            .filter(|(_, e)| {
                e.msg.topic == topic
                    && e.msg.status == MessageStatus::Pending
                    && e.visible_at <= now
            })
            .filter(|(_, e)| {
                if let Some(f) = filter {
                    if let Some(user_id) = &f.user_id
                        && e.msg.user_id.as_ref() != Some(user_id)
                    {
                        return false;
                    }
                    if let Some(agent_id) = &f.agent_id
                        && e.msg.agent_id.as_ref() != Some(agent_id)
                    {
                        return false;
                    }
                    if let Some(conv_id) = &f.conversation_id
                        && e.msg.conversation_id.as_ref() != Some(conv_id)
                    {
                        return false;
                    }
                    if let Some(batch_id) = &f.batch_id
                        && e.msg.batch_id.as_ref() != Some(batch_id)
                    {
                        return false;
                    }
                }
                true
            })
            .collect();
        candidates.sort_by_key(|(_, e)| e.msg.created_at);
        candidates.first().map(|(id, _)| **id)
    }
}

impl Default for InMemoryMessageBus {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl MessageBus for InMemoryMessageBus {
    async fn publish(&self, req: PublishRequest) -> Result<Uuid> {
        let id = Uuid::new_v4();
        let now = self.clock.now();
        let mut state = self.lock();
        state.by_id.insert(
            id,
            BusEnvelope {
                msg: BusMessage {
                    id,
                    topic: req.topic,
                    payload: req.payload,
                    status: MessageStatus::Pending,
                    user_id: req.user_id,
                    agent_id: req.agent_id,
                    conversation_id: req.conversation_id,
                    interface: req.interface,
                    reply_to: req.reply_to,
                    correlation_id: req.correlation_id,
                    causation_id: req.causation_id,
                    batch_id: req.batch_id,
                    delivery_count: 0,
                    created_at: now,
                    claimed_at: None,
                    claimed_by: None,
                },
                visible_at: now,
            },
        );
        Ok(id)
    }

    async fn claim_filtered(
        &self,
        topic: &str,
        worker_id: &str,
        filter: &ClaimFilter,
    ) -> Result<Option<BusMessage>> {
        let now = self.clock.now();
        let mut state = self.lock();
        let id = Self::pick_claim_target(&state, topic, now, Some(filter));
        if let Some(id) = id
            && let Some(e) = state.by_id.get_mut(&id)
        {
            e.msg.status = MessageStatus::Claimed;
            e.msg.claimed_at = Some(now);
            e.msg.claimed_by = Some(worker_id.to_string());
            e.msg.delivery_count += 1;
            return Ok(Some(e.msg.clone()));
        }
        Ok(None)
    }

    async fn ack(&self, message_id: Uuid) -> Result<()> {
        let mut state = self.lock();
        if let Some(e) = state.by_id.get_mut(&message_id) {
            e.msg.status = MessageStatus::Done;
        }
        Ok(())
    }

    async fn nack(&self, message_id: Uuid) -> Result<()> {
        self.nack_delayed(message_id, Duration::ZERO).await
    }

    async fn nack_delayed(&self, message_id: Uuid, delay: Duration) -> Result<()> {
        let visible_at = self.clock.now() + chrono::Duration::from_std(delay)?;
        let mut state = self.lock();
        if let Some(e) = state.by_id.get_mut(&message_id) {
            e.msg.status = MessageStatus::Pending;
            e.msg.claimed_at = None;
            e.msg.claimed_by = None;
            e.visible_at = visible_at;
        }
        Ok(())
    }

    async fn touch(&self, message_id: Uuid) -> Result<()> {
        let now = self.clock.now();
        let mut state = self.lock();
        if let Some(e) = state.by_id.get_mut(&message_id)
            && e.msg.status == MessageStatus::Claimed
        {
            e.msg.claimed_at = Some(now);
        }
        Ok(())
    }

    async fn fail(&self, message_id: Uuid) -> Result<()> {
        let mut state = self.lock();
        if let Some(e) = state.by_id.get_mut(&message_id) {
            e.msg.status = MessageStatus::Failed;
        }
        Ok(())
    }

    async fn list(
        &self,
        topic: &str,
        status: Option<MessageStatus>,
        limit: u32,
    ) -> Result<Vec<BusMessage>> {
        let state = self.lock();
        let mut out: Vec<BusMessage> = state
            .by_id
            .values()
            .filter(|e| e.msg.topic == topic)
            .filter(|e| status.as_ref().is_none_or(|s| &e.msg.status == s))
            .map(|e| e.msg.clone())
            .collect();
        out.sort_by_key(|m| std::cmp::Reverse(m.created_at));
        out.truncate(limit as usize);
        Ok(out)
    }

    async fn reap_stale(&self, timeout: Duration) -> Result<u64> {
        let now = self.clock.now();
        let cutoff =
            now - chrono::Duration::from_std(timeout).unwrap_or(chrono::Duration::seconds(0));
        let mut count: u64 = 0;
        let mut state = self.lock();
        for e in state.by_id.values_mut() {
            if e.msg.status == MessageStatus::Claimed
                && let Some(claimed) = e.msg.claimed_at
                && claimed < cutoff
            {
                e.msg.status = MessageStatus::Pending;
                e.msg.claimed_at = None;
                e.msg.claimed_by = None;
                count += 1;
            }
        }
        Ok(count)
    }

    async fn purge(&self, older_than: DateTime<Utc>) -> Result<u64> {
        let mut state = self.lock();
        let before = state.by_id.len();
        state
            .by_id
            .retain(|_, e| !(e.msg.status == MessageStatus::Done && e.msg.created_at < older_than));
        Ok((before - state.by_id.len()) as u64)
    }

    async fn has_active_message(&self, conversation_id: &str, topic: &str) -> Result<bool> {
        let conv_uuid = match Uuid::parse_str(conversation_id) {
            Ok(u) => u,
            Err(_) => return Ok(false),
        };
        let state = self.lock();
        Ok(state.by_id.values().any(|e| {
            e.msg.conversation_id == Some(conv_uuid)
                && e.msg.topic == topic
                && (e.msg.status == MessageStatus::Pending
                    || e.msg.status == MessageStatus::Claimed)
        }))
    }
}

// -- Tests ------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StorageLayer;
    use assistant_core::clock::FakeClock;

    async fn bus() -> (StorageLayer, SqliteMessageBus) {
        let s = StorageLayer::new_in_memory().await.unwrap();
        let b = s.message_bus();
        (s, b)
    }

    // -- publish & list -----------------------------------------------------

    #[tokio::test]
    async fn test_publish_and_list() {
        let (_s, bus) = bus().await;
        let payload = serde_json::json!({"action": "greet"});

        let id = bus
            .publish(PublishRequest::new("test.topic", payload.clone()))
            .await
            .unwrap();

        let msgs = bus.list("test.topic", None, 10).await.unwrap();
        assert_eq!(msgs.len(), 1, "should have one message");
        assert_eq!(msgs[0].id, id);
        assert_eq!(msgs[0].topic, "test.topic");
        assert_eq!(msgs[0].status, MessageStatus::Pending);
        assert_eq!(msgs[0].payload, payload);
        assert!(msgs[0].conversation_id.is_none());
        assert!(msgs[0].agent_id.is_none());
    }

    #[tokio::test]
    async fn test_publish_with_full_metadata() {
        let (_s, bus) = bus().await;
        let conv_id = Uuid::new_v4();
        let corr_id = Uuid::new_v4();
        let cause_id = Uuid::new_v4();
        let batch_id = Uuid::new_v4();

        let id = bus
            .publish(
                PublishRequest::new("turn.request", serde_json::json!({"prompt": "hi"}))
                    .with_user_id("U123")
                    .with_agent_id("main")
                    .with_conversation_id(conv_id)
                    .with_interface("slack")
                    .with_reply_to("turn.result")
                    .with_correlation_id(corr_id)
                    .with_causation_id(cause_id)
                    .with_batch_id(batch_id),
            )
            .await
            .unwrap();

        let msgs = bus.list("turn.request", None, 10).await.unwrap();
        assert_eq!(msgs.len(), 1);
        let m = &msgs[0];
        assert_eq!(m.id, id);
        assert_eq!(m.user_id.as_deref(), Some("U123"));
        assert_eq!(m.agent_id.as_deref(), Some("main"));
        assert_eq!(m.conversation_id, Some(conv_id));
        assert_eq!(m.interface.as_deref(), Some("slack"));
        assert_eq!(m.reply_to.as_deref(), Some("turn.result"));
        assert_eq!(m.correlation_id, Some(corr_id));
        assert_eq!(m.causation_id, Some(cause_id));
        assert_eq!(m.batch_id, Some(batch_id));
    }

    // -- claim (unfiltered) -------------------------------------------------

    #[tokio::test]
    async fn test_claim_returns_oldest_first() {
        let (_s, bus) = bus().await;

        bus.publish(PublishRequest::new("q", serde_json::json!({"seq": 1})))
            .await
            .unwrap();
        bus.publish(PublishRequest::new("q", serde_json::json!({"seq": 2})))
            .await
            .unwrap();

        let first = bus.claim("q", "w1").await.unwrap().unwrap();
        assert_eq!(first.payload["seq"], 1, "should claim oldest first");
        assert_eq!(first.status, MessageStatus::Claimed);
        assert_eq!(first.claimed_by.as_deref(), Some("w1"));

        let second = bus.claim("q", "w2").await.unwrap().unwrap();
        assert_eq!(second.payload["seq"], 2);
    }

    #[tokio::test]
    async fn test_claim_returns_none_when_empty() {
        let (_s, bus) = bus().await;
        let result = bus.claim("empty.topic", "w1").await.unwrap();
        assert!(result.is_none(), "should return None on empty topic");
    }

    #[tokio::test]
    async fn test_claim_skips_already_claimed() {
        let (_s, bus) = bus().await;

        bus.publish(PublishRequest::new("q", serde_json::json!({"only": true})))
            .await
            .unwrap();

        bus.claim("q", "w1").await.unwrap().unwrap();

        let second = bus.claim("q", "w2").await.unwrap();
        assert!(
            second.is_none(),
            "already-claimed message should not be re-claimed"
        );
    }

    // -- claim_filtered -----------------------------------------------------

    #[tokio::test]
    async fn test_claim_filtered_by_agent() {
        let (_s, bus) = bus().await;

        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"for": "alpha"}))
                .with_agent_id("alpha"),
        )
        .await
        .unwrap();
        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"for": "beta"}))
                .with_agent_id("beta"),
        )
        .await
        .unwrap();

        let beta_msg = bus
            .claim_filtered(
                "turn.request",
                "w1",
                &ClaimFilter::new().with_agent_id("beta"),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(beta_msg.payload["for"], "beta");
        assert_eq!(beta_msg.agent_id.as_deref(), Some("beta"));

        // Alpha still available
        let alpha_msg = bus
            .claim_filtered(
                "turn.request",
                "w1",
                &ClaimFilter::new().with_agent_id("alpha"),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(alpha_msg.payload["for"], "alpha");
    }

    #[tokio::test]
    async fn test_claim_filtered_by_batch() {
        let (_s, bus) = bus().await;
        let batch_a = Uuid::new_v4();
        let batch_b = Uuid::new_v4();

        bus.publish(
            PublishRequest::new("tool.result", serde_json::json!({"tool": "bash"}))
                .with_batch_id(batch_a),
        )
        .await
        .unwrap();
        bus.publish(
            PublishRequest::new("tool.result", serde_json::json!({"tool": "web"}))
                .with_batch_id(batch_b),
        )
        .await
        .unwrap();

        let msg = bus
            .claim_filtered(
                "tool.result",
                "w1",
                &ClaimFilter::new().with_batch_id(batch_b),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(msg.payload["tool"], "web");
        assert_eq!(msg.batch_id, Some(batch_b));
    }

    #[tokio::test]
    async fn test_claim_filtered_by_conversation() {
        let (_s, bus) = bus().await;
        let conv_a = Uuid::new_v4();
        let conv_b = Uuid::new_v4();

        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"conv": "a"}))
                .with_conversation_id(conv_a),
        )
        .await
        .unwrap();
        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"conv": "b"}))
                .with_conversation_id(conv_b),
        )
        .await
        .unwrap();

        let msg = bus
            .claim_filtered(
                "turn.request",
                "w1",
                &ClaimFilter::new().with_conversation_id(conv_b),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(msg.payload["conv"], "b");
    }

    #[tokio::test]
    async fn test_claim_filtered_by_user() {
        let (_s, bus) = bus().await;

        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"u": 1})).with_user_id("alice"),
        )
        .await
        .unwrap();
        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"u": 2})).with_user_id("bob"),
        )
        .await
        .unwrap();

        let msg = bus
            .claim_filtered(
                "turn.request",
                "w1",
                &ClaimFilter::new().with_user_id("bob"),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(msg.payload["u"], 2);
        assert_eq!(msg.user_id.as_deref(), Some("bob"));
    }

    #[tokio::test]
    async fn test_claim_filtered_combined() {
        let (_s, bus) = bus().await;
        let conv = Uuid::new_v4();

        // Message for agent alpha, conv X
        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"match": false}))
                .with_agent_id("alpha")
                .with_conversation_id(Uuid::new_v4()),
        )
        .await
        .unwrap();

        // Message for agent beta, conv X — the one we want
        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"match": true}))
                .with_agent_id("beta")
                .with_conversation_id(conv),
        )
        .await
        .unwrap();

        let msg = bus
            .claim_filtered(
                "turn.request",
                "w1",
                &ClaimFilter::new()
                    .with_agent_id("beta")
                    .with_conversation_id(conv),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(msg.payload["match"], true);
    }

    #[tokio::test]
    async fn test_claim_filtered_returns_none_when_no_match() {
        let (_s, bus) = bus().await;

        bus.publish(PublishRequest::new("q", serde_json::json!({})).with_agent_id("alpha"))
            .await
            .unwrap();

        let result = bus
            .claim_filtered("q", "w1", &ClaimFilter::new().with_agent_id("beta"))
            .await
            .unwrap();
        assert!(result.is_none(), "should not match different agent");
    }

    #[tokio::test]
    async fn test_claim_filtered_by_interface() {
        let (_s, bus) = bus().await;

        // Publish two messages: one for Slack, one for Web.
        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"from": "slack"}))
                .with_interface("Slack"),
        )
        .await
        .unwrap();

        bus.publish(
            PublishRequest::new("turn.request", serde_json::json!({"from": "web"}))
                .with_interface("Web"),
        )
        .await
        .unwrap();

        // Web worker should only get the Web message.
        let web_msg = bus
            .claim_filtered(
                "turn.request",
                "web-worker",
                &ClaimFilter::new().with_interface("Web"),
            )
            .await
            .unwrap()
            .expect("web-worker should claim Web message");
        assert_eq!(web_msg.payload["from"], "web");

        // Web worker should NOT get the Slack message.
        let none = bus
            .claim_filtered(
                "turn.request",
                "web-worker",
                &ClaimFilter::new().with_interface("Web"),
            )
            .await
            .unwrap();
        assert!(none.is_none(), "web-worker must not claim Slack message");

        // Unscoped worker should still get the Slack message.
        let slack_msg = bus
            .claim_filtered("turn.request", "main-worker", &ClaimFilter::default())
            .await
            .unwrap()
            .expect("unscoped worker should claim remaining Slack message");
        assert_eq!(slack_msg.payload["from"], "slack");
    }

    // -- ack / nack / fail --------------------------------------------------

    #[tokio::test]
    async fn test_ack_sets_done() {
        let (_s, bus) = bus().await;

        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();
        bus.ack(id).await.unwrap();

        let msgs = bus.list("q", Some(MessageStatus::Done), 10).await.unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].id, id);
    }

    #[tokio::test]
    async fn test_nack_releases_for_retry() {
        let (_s, bus) = bus().await;

        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();
        bus.nack(id).await.unwrap();

        let reclaimed = bus.claim("q", "w2").await.unwrap().unwrap();
        assert_eq!(reclaimed.id, id);
        assert_eq!(reclaimed.claimed_by.as_deref(), Some("w2"));
    }

    #[tokio::test]
    async fn test_delivery_count_increments_across_nack_and_reclaim() {
        let (_s, bus) = bus().await;
        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();

        for expected in 1..=3u32 {
            let msg = bus.claim("q", "w1").await.unwrap().unwrap();
            assert_eq!(
                msg.delivery_count, expected,
                "delivery {expected} should report count {expected}"
            );
            bus.nack(id).await.unwrap();
        }

        let listed = bus.list("q", None, 10).await.unwrap();
        assert_eq!(listed[0].delivery_count, 3, "list reports persisted count");
    }

    #[tokio::test]
    async fn test_delivery_count_survives_reap_stale() {
        let clock = Arc::new(FakeClock::new_at_seed());
        let (_s, bus) = bus().await;
        let bus = bus.with_clock(clock.clone());
        bus.publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();

        bus.claim("q", "w1").await.unwrap().unwrap();
        clock.advance(Duration::from_secs(600));
        assert_eq!(bus.reap_stale(Duration::from_secs(60)).await.unwrap(), 1);

        let again = bus.claim("q", "w2").await.unwrap().unwrap();
        assert_eq!(again.delivery_count, 2);
    }

    #[tokio::test]
    async fn test_nack_delayed_hides_message_until_delay_elapses() {
        let clock = Arc::new(FakeClock::new_at_seed());
        let (_s, bus) = bus().await;
        let bus = bus.with_clock(clock.clone());
        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap().unwrap();

        bus.nack_delayed(id, Duration::from_secs(30)).await.unwrap();
        assert!(
            bus.claim("q", "w1").await.unwrap().is_none(),
            "message must not be claimable immediately after nack_delayed"
        );

        clock.advance(Duration::from_secs(29));
        assert!(
            bus.claim("q", "w1").await.unwrap().is_none(),
            "message must stay hidden before the delay elapses"
        );

        clock.advance(Duration::from_secs(2));
        let msg = bus
            .claim("q", "w1")
            .await
            .unwrap()
            .expect("message claimable once the delay has passed");
        assert_eq!(msg.id, id);
        assert_eq!(msg.delivery_count, 2);
    }

    #[tokio::test]
    async fn test_plain_nack_after_delayed_nack_is_immediately_claimable() {
        let clock = Arc::new(FakeClock::new_at_seed());
        let (_s, bus) = bus().await;
        let bus = bus.with_clock(clock.clone());
        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap().unwrap();
        bus.nack_delayed(id, Duration::from_secs(3600))
            .await
            .unwrap();
        // Operator / reaper style release: delay no longer applies.
        bus.nack(id).await.unwrap();

        assert!(bus.claim("q", "w1").await.unwrap().is_some());
    }

    #[tokio::test]
    async fn test_fail_marks_permanent() {
        let (_s, bus) = bus().await;

        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();
        bus.fail(id).await.unwrap();

        let msgs = bus
            .list("q", Some(MessageStatus::Failed), 10)
            .await
            .unwrap();
        assert_eq!(msgs.len(), 1);

        let next = bus.claim("q", "w2").await.unwrap();
        assert!(next.is_none(), "failed messages must not be claimable");
    }

    // -- list ---------------------------------------------------------------

    #[tokio::test]
    async fn test_list_filters_by_status() {
        let (_s, bus) = bus().await;

        bus.publish(PublishRequest::new("q", serde_json::json!({"a": 1})))
            .await
            .unwrap();
        let id2 = bus
            .publish(PublishRequest::new("q", serde_json::json!({"a": 2})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap(); // claims first
        bus.claim("q", "w1").await.unwrap(); // claims second
        bus.ack(id2).await.unwrap();

        let pending = bus
            .list("q", Some(MessageStatus::Pending), 10)
            .await
            .unwrap();
        assert_eq!(pending.len(), 0);

        let claimed = bus
            .list("q", Some(MessageStatus::Claimed), 10)
            .await
            .unwrap();
        assert_eq!(claimed.len(), 1);

        let done = bus.list("q", Some(MessageStatus::Done), 10).await.unwrap();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].id, id2);
    }

    #[tokio::test]
    async fn test_list_different_topics_are_isolated() {
        let (_s, bus) = bus().await;

        bus.publish(PublishRequest::new("topic.a", serde_json::json!({})))
            .await
            .unwrap();
        bus.publish(PublishRequest::new("topic.b", serde_json::json!({})))
            .await
            .unwrap();

        let a = bus.list("topic.a", None, 10).await.unwrap();
        assert_eq!(a.len(), 1);

        let b = bus.list("topic.b", None, 10).await.unwrap();
        assert_eq!(b.len(), 1);
    }

    // -- reap & purge -------------------------------------------------------

    #[tokio::test]
    async fn test_reap_stale_reclaims_old_messages() {
        let (_s, bus) = bus().await;

        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();

        // Backdate claimed_at
        sqlx::query(
            "UPDATE bus_messages SET claimed_at = datetime('now', '-1 hour') WHERE id = ?1",
        )
        .bind(id.to_string())
        .execute(&bus.pool)
        .await
        .unwrap();

        let reaped = bus.reap_stale(Duration::from_secs(60)).await.unwrap();
        assert_eq!(reaped, 1, "should reap one stale message");

        let reclaimed = bus.claim("q", "w2").await.unwrap();
        assert!(reclaimed.is_some(), "reaped message should be claimable");
    }

    #[tokio::test]
    async fn test_reap_stale_ignores_fresh_claims() {
        let (_s, bus) = bus().await;

        bus.publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();

        let reaped = bus.reap_stale(Duration::from_secs(3600)).await.unwrap();
        assert_eq!(reaped, 0, "fresh claims should not be reaped");
    }

    #[tokio::test]
    async fn test_touch_keeps_a_long_running_claim_from_being_reaped() {
        let clock = FakeClock::new_at_seed();
        let storage = StorageLayer::new_in_memory().await.unwrap();
        let bus = storage.message_bus().with_clock(Arc::new(clock.clone()));

        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();

        clock.advance(Duration::from_secs(3 * 60));
        bus.touch(id).await.unwrap();
        clock.advance(Duration::from_secs(4 * 60));

        let reaped = bus.reap_stale(Duration::from_secs(5 * 60)).await.unwrap();
        assert_eq!(
            reaped, 0,
            "a claim touched 4 minutes ago must survive a 5 minute reap"
        );
        let claimed = bus.claim("q", "w2").await.unwrap();
        assert!(claimed.is_none(), "a touched claim must not be redelivered");
    }

    #[tokio::test]
    async fn test_untouched_claim_is_reaped_after_timeout() {
        let clock = FakeClock::new_at_seed();
        let storage = StorageLayer::new_in_memory().await.unwrap();
        let bus = storage.message_bus().with_clock(Arc::new(clock.clone()));

        bus.publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();

        clock.advance(Duration::from_secs(7 * 60));
        let reaped = bus.reap_stale(Duration::from_secs(5 * 60)).await.unwrap();
        assert_eq!(reaped, 1, "an untouched claim is reaped after the timeout");
    }

    #[tokio::test]
    async fn test_touch_ignores_messages_that_are_not_claimed() {
        let clock = FakeClock::new_at_seed();
        let storage = StorageLayer::new_in_memory().await.unwrap();
        let bus = storage.message_bus().with_clock(Arc::new(clock.clone()));

        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.touch(id).await.unwrap();

        let msgs = bus
            .list("q", Some(MessageStatus::Pending), 10)
            .await
            .unwrap();
        assert_eq!(msgs.len(), 1, "touch must leave a pending message pending");
        assert!(msgs[0].claimed_at.is_none(), "touch must not claim");
    }

    #[tokio::test]
    async fn test_purge_removes_old_done_messages() {
        let (_s, bus) = bus().await;

        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();
        bus.ack(id).await.unwrap();

        sqlx::query(
            "UPDATE bus_messages SET created_at = datetime('now', '-2 days') WHERE id = ?1",
        )
        .bind(id.to_string())
        .execute(&bus.pool)
        .await
        .unwrap();

        let cutoff = Utc::now() - chrono::Duration::days(1);
        let purged = bus.purge(cutoff).await.unwrap();
        assert_eq!(purged, 1, "should purge one old done message");

        let msgs = bus.list("q", None, 10).await.unwrap();
        assert!(msgs.is_empty(), "purged message should be gone");
    }

    #[tokio::test]
    async fn test_purge_keeps_recent_done_messages() {
        let (_s, bus) = bus().await;

        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();
        bus.claim("q", "w1").await.unwrap();
        bus.ack(id).await.unwrap();

        let cutoff = Utc::now() - chrono::Duration::days(1);
        let purged = bus.purge(cutoff).await.unwrap();
        assert_eq!(purged, 0, "recent done messages should not be purged");
    }

    // -- in-memory bus parity -----------------------------------------------

    #[tokio::test]
    async fn test_in_memory_delivery_count_and_nack_delay() {
        let clock = Arc::new(FakeClock::new_at_seed());
        let bus = InMemoryMessageBus::new().with_clock(clock.clone());
        let id = bus
            .publish(PublishRequest::new("q", serde_json::json!({})))
            .await
            .unwrap();

        let first = bus.claim("q", "w1").await.unwrap().unwrap();
        assert_eq!(first.delivery_count, 1);

        bus.nack_delayed(id, Duration::from_secs(30)).await.unwrap();
        assert!(bus.claim("q", "w1").await.unwrap().is_none());

        clock.advance(Duration::from_secs(31));
        let second = bus.claim("q", "w1").await.unwrap().unwrap();
        assert_eq!(second.delivery_count, 2);
    }
}
