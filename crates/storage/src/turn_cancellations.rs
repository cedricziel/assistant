//! Turn cancellations shared by the processes of a space.
//!
//! The process that accepts a Stop and the worker that runs the turn may be
//! different processes over the same `space.db`, so both record what they know
//! about a turn request here. A request id means nothing in another space's
//! database.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use assistant_core::clock::{Clock, SystemClock};

/// How long an unchanged row is kept: far beyond the longest turn, and longer
/// than a broker keeps a request.
const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Where a turn stood when it was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CancelledTurnState {
    /// A worker started the turn before the cancel.
    pub started: bool,
    /// A worker that claimed it has not let go of it yet.
    pub running: bool,
}

/// The `turn_cancellations` table of a space database.
pub struct SqliteTurnCancellationStore {
    pool: SqlitePool,
    clock: Arc<dyn Clock>,
}

impl SqliteTurnCancellationStore {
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

    /// A worker takes `request_id`. Returns `true` when it was cancelled, in
    /// which case the worker must not run it. Otherwise the worker holds a
    /// share of the turn until it calls [`Self::finish`], once.
    pub async fn claim(&self, request_id: Uuid) -> Result<bool> {
        let now = self.prune().await?;
        let row = sqlx::query(
            "INSERT INTO turn_cancellations (request_id, claimed, runners, updated_at) \
             VALUES (?1, 1, 1, ?2) \
             ON CONFLICT (request_id) DO UPDATE SET \
                 claimed = claimed OR NOT cancelled, \
                 runners = runners + (NOT cancelled), updated_at = ?2 \
             RETURNING cancelled",
        )
        .bind(request_id.to_string())
        .bind(now)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.try_get("cancelled")?)
    }

    /// Record that `request_id` is cancelled. Idempotent.
    pub async fn cancel(&self, request_id: Uuid) -> Result<CancelledTurnState> {
        let now = self.prune().await?;
        let row = sqlx::query(
            "INSERT INTO turn_cancellations (request_id, cancelled, updated_at) \
             VALUES (?1, 1, ?2) \
             ON CONFLICT (request_id) DO UPDATE SET cancelled = 1, updated_at = ?2 \
             RETURNING claimed, runners",
        )
        .bind(request_id.to_string())
        .bind(now)
        .fetch_one(&self.pool)
        .await?;
        let runners: i64 = row.try_get("runners")?;
        Ok(CancelledTurnState {
            started: row.try_get("claimed")?,
            running: runners > 0,
        })
    }

    /// Whether a worker still holds a share of `request_id`.
    pub async fn is_running(&self, request_id: Uuid) -> Result<bool> {
        let runners: Option<i64> =
            sqlx::query_scalar("SELECT runners FROM turn_cancellations WHERE request_id = ?1")
                .bind(request_id.to_string())
                .fetch_optional(&self.pool)
                .await?;
        Ok(runners.unwrap_or(0) > 0)
    }

    pub async fn is_cancelled(&self, request_id: Uuid) -> Result<bool> {
        let cancelled: Option<bool> =
            sqlx::query_scalar("SELECT cancelled FROM turn_cancellations WHERE request_id = ?1")
                .bind(request_id.to_string())
                .fetch_optional(&self.pool)
                .await?;
        Ok(cancelled.unwrap_or(false))
    }

    /// A worker gives back the share its [`Self::claim`] took. A duplicate
    /// delivery that finishes leaves the shares of other workers alone.
    pub async fn finish(&self, request_id: Uuid) -> Result<()> {
        sqlx::query(
            "UPDATE turn_cancellations SET runners = MAX(runners - 1, 0) WHERE request_id = ?1",
        )
        .bind(request_id.to_string())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Delete rows past [`RETENTION`] and return the current time.
    async fn prune(&self) -> Result<i64> {
        let now = self.clock.now().timestamp();
        let cutoff = now - RETENTION.as_secs() as i64;
        sqlx::query("DELETE FROM turn_cancellations WHERE updated_at < ?1")
            .bind(cutoff)
            .execute(&self.pool)
            .await?;
        Ok(now)
    }
}

#[cfg(test)]
mod tests {
    use assistant_core::clock::FakeClock;

    use crate::StorageLayer;

    use super::*;

    const STARTED_AND_RUNNING: CancelledTurnState = CancelledTurnState {
        started: true,
        running: true,
    };
    const NEVER_STARTED: CancelledTurnState = CancelledTurnState {
        started: false,
        running: false,
    };

    async fn store() -> SqliteTurnCancellationStore {
        let storage = StorageLayer::new_in_memory().await.unwrap();
        storage.turn_cancellation_store()
    }

    #[tokio::test]
    async fn a_cancel_before_the_claim_stays_never_started() {
        let store = store().await;
        let id = Uuid::new_v4();

        assert_eq!(store.cancel(id).await.unwrap(), NEVER_STARTED);
        assert!(store.claim(id).await.unwrap(), "the worker must skip it");
        assert_eq!(store.cancel(id).await.unwrap(), NEVER_STARTED);
    }

    #[tokio::test]
    async fn a_cancel_after_the_claim_reports_whether_the_turn_still_runs() {
        let store = store().await;
        let id = Uuid::new_v4();

        assert!(!store.claim(id).await.unwrap());
        assert_eq!(store.cancel(id).await.unwrap(), STARTED_AND_RUNNING);
        store.finish(id).await.unwrap();
        assert_eq!(
            store.cancel(id).await.unwrap(),
            CancelledTurnState {
                started: true,
                running: false
            }
        );
        assert!(store.claim(id).await.unwrap(), "a redelivery is skipped");
    }

    #[tokio::test]
    async fn a_duplicate_delivery_cannot_release_a_turn_another_worker_runs() {
        let store = store().await;
        let id = Uuid::new_v4();
        store.claim(id).await.unwrap();
        store.claim(id).await.unwrap();

        store.finish(id).await.unwrap();

        assert_eq!(store.cancel(id).await.unwrap(), STARTED_AND_RUNNING);
    }

    #[tokio::test]
    async fn rows_past_the_retention_are_deleted() {
        let clock = FakeClock::new(chrono::Utc::now());
        let store = store().await.with_clock(Arc::new(clock.clone()));
        let old = Uuid::new_v4();
        store.cancel(old).await.unwrap();

        clock.advance(RETENTION + Duration::from_secs(1));
        store.cancel(Uuid::new_v4()).await.unwrap();

        assert!(!store.is_cancelled(old).await.unwrap());
    }
}
