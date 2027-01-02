//! Cancellation of bus turns, keyed by request id.
//!
//! A Stop may be accepted by another process than the one that runs the turn.
//! [`TurnCancellations`] holds the tokens this process can fire at once; the
//! space's turn cancellation store carries the cancel to every other process,
//! which polls it while it waits for or runs the turn.

use std::collections::HashMap;
use std::time::Duration;

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::warn;
use uuid::Uuid;

use super::Orchestrator;

/// How often a waiter or a worker looks for a cancel from another process.
pub(super) const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(200);

/// How long a cancelled `submit` waits for the worker to let go of the turn.
/// A worker that takes longer is gone or stuck.
const STOP_WAIT: Duration = Duration::from_secs(2);

struct Entry {
    token: CancellationToken,
    /// A `submit` in this process waits on the turn.
    awaited: bool,
    /// A worker in this process runs the turn.
    running: bool,
}

/// The turns this process waits on or runs.
#[derive(Default)]
pub(crate) struct TurnCancellations {
    entries: HashMap<Uuid, Entry>,
}

impl TurnCancellations {
    /// A `submit` starts waiting on `request_id`.
    pub(crate) fn register(&mut self, request_id: Uuid, token: CancellationToken) {
        self.entries.insert(
            request_id,
            Entry {
                token,
                awaited: true,
                running: false,
            },
        );
    }

    /// A worker takes `request_id`; returns the token to run it under.
    pub(crate) fn start(&mut self, request_id: Uuid) -> CancellationToken {
        let entry = self.entries.entry(request_id).or_insert_with(|| Entry {
            token: CancellationToken::new(),
            awaited: false,
            running: false,
        });
        entry.running = true;
        entry.token.clone()
    }

    /// The worker has let go of `request_id`.
    pub(crate) fn release(&mut self, request_id: Uuid) {
        if let Some(entry) = self.entries.get_mut(&request_id) {
            entry.running = false;
            if !entry.awaited {
                self.entries.remove(&request_id);
            }
        }
    }

    /// The `submit` waiting on `request_id` stops waiting.
    pub(crate) fn remove(&mut self, request_id: Uuid) {
        self.entries.remove(&request_id);
    }

    pub(crate) fn contains(&self, request_id: Uuid) -> bool {
        self.entries.contains_key(&request_id)
    }

    /// The token of `request_id`, and whether a worker here runs it.
    pub(crate) fn get(&self, request_id: Uuid) -> Option<(CancellationToken, bool)> {
        self.entries
            .get(&request_id)
            .map(|e| (e.token.clone(), e.running))
    }
}

impl Orchestrator {
    /// Whether any process has cancelled `request_id`. A store that cannot be
    /// read is reported and asked again at the next poll.
    pub(super) async fn cancel_recorded(&self, request_id: Uuid) -> bool {
        let store = self.storage.turn_cancellation_store();
        store
            .is_cancelled(request_id)
            .await
            .unwrap_or_else(|error| {
                warn!(%request_id, %error, "could not read turn cancellations");
                false
            })
    }

    /// Resolves once the turn a worker runs under `token` is cancelled, here
    /// or in another process.
    pub(super) async fn turn_cancelled(&self, request_id: Uuid, token: &CancellationToken) {
        loop {
            tokio::select! {
                () = token.cancelled() => return,
                () = tokio::time::sleep(CANCEL_POLL_INTERVAL) => {}
            }
            if self.cancel_recorded(request_id).await {
                token.cancel();
                return;
            }
        }
    }

    /// Worker side: nothing of `request_id` runs here any more.
    pub(super) async fn release_turn(&self, request_id: Uuid) {
        let store = self.storage.turn_cancellation_store();
        if let Err(error) = store.finish(request_id).await {
            warn!(%request_id, %error, "could not record the end of a turn");
        }
        self.turn_cancellations.write().await.release(request_id);
    }

    /// Submitter side of a cancelled turn: wait for its worker to let go, so
    /// that nothing of the turn happens after `submit` returns. Returns
    /// whether a worker had started it; an unreadable store counts as started.
    pub(super) async fn await_turn_stop(&self, request_id: Uuid) -> bool {
        let store = self.storage.turn_cancellation_store();
        let deadline = Instant::now() + STOP_WAIT;
        loop {
            match store.cancel(request_id).await {
                Ok(state) if state.running && Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Ok(state) => {
                    if state.running {
                        warn!(%request_id, "the worker has not confirmed that the turn stopped");
                    }
                    return state.started;
                }
                Err(error) => {
                    warn!(%request_id, %error, "could not read turn cancellations");
                    return true;
                }
            }
        }
    }
}
