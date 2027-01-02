//! Cancellation of bus turns, keyed by request id.
//!
//! A Stop may be accepted by another process than the one that runs the turn.
//! [`TurnCancellations`] holds the tokens this process can fire at once; the
//! space's turn cancellation store carries the cancel to every other process,
//! which polls it while it waits for or runs the turn.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::{error, warn};
use uuid::Uuid;

use assistant_storage::turn_cancellations::CancelledTurnState;

use super::Orchestrator;

/// How often a waiter or a worker looks for a cancel from another process.
pub(super) const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(200);

/// How long a cancelled `submit` waits for the worker to let go of the turn.
/// A worker that takes longer is gone or stuck.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// How long `cancel_turn` keeps its caller waiting for the cancel to be
/// recorded.
pub(super) const RECORD_WAIT: Duration = Duration::from_secs(2);

/// How long `persist_cancel` tries to record a cancel, over all attempts. Each
/// attempt can wait for the database as long as its `busy_timeout`.
const PERSIST_WAIT: Duration = Duration::from_secs(5);

/// Pauses between the attempts to record a cancel.
const RECORD_BACKOFF: [Duration; 5] = [
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(800),
    Duration::from_millis(1600),
];

/// How many cancels that could not be recorded a process remembers.
const UNRECORDED_CAP: usize = 256;

struct Entry {
    token: CancellationToken,
    /// A `submit` in this process waits on the turn.
    awaited: bool,
    /// Deliveries of the turn that workers in this process handle.
    runners: usize,
}

/// The turns this process waits on or runs.
#[derive(Default)]
pub(crate) struct TurnCancellations {
    entries: HashMap<Uuid, Entry>,
    /// Cancels not yet in the store, oldest first.
    unrecorded: VecDeque<Uuid>,
}

impl TurnCancellations {
    /// A `submit` starts waiting on `request_id`.
    pub(crate) fn register(&mut self, request_id: Uuid, token: CancellationToken) {
        self.entries.insert(
            request_id,
            Entry {
                token,
                awaited: true,
                runners: 0,
            },
        );
    }

    /// A worker takes `request_id`; returns the token to run it under.
    pub(crate) fn start(&mut self, request_id: Uuid) -> CancellationToken {
        let entry = self.entries.entry(request_id).or_insert_with(|| Entry {
            token: CancellationToken::new(),
            awaited: false,
            runners: 0,
        });
        entry.runners += 1;
        entry.token.clone()
    }

    /// A worker has let go of `request_id`.
    pub(crate) fn release(&mut self, request_id: Uuid) {
        if let Some(entry) = self.entries.get_mut(&request_id) {
            entry.runners = entry.runners.saturating_sub(1);
            if !entry.awaited && entry.runners == 0 {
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
            .map(|e| (e.token.clone(), e.runners > 0))
    }

    pub(super) fn remember_unrecorded(&mut self, request_id: Uuid) {
        if !self.unrecorded.contains(&request_id) {
            self.unrecorded.push_back(request_id);
            if self.unrecorded.len() > UNRECORDED_CAP {
                self.unrecorded.pop_front();
            }
        }
    }

    pub(super) fn forget_unrecorded(&mut self, request_id: Uuid) {
        self.unrecorded.retain(|id| *id != request_id);
    }

    /// Whether this process cancelled `request_id` and could not record it.
    pub(crate) fn is_unrecorded(&self, request_id: Uuid) -> bool {
        self.unrecorded.contains(&request_id)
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
        let recorded = async {
            loop {
                tokio::time::sleep(CANCEL_POLL_INTERVAL).await;
                if self.cancel_recorded(request_id).await {
                    break;
                }
            }
        };
        // A read that waits for the database must not hide a fired token.
        tokio::select! {
            () = token.cancelled() => {}
            () = recorded => token.cancel(),
        }
    }

    /// Record a cancel, retrying a failed write. `None` when every attempt
    /// failed.
    pub(super) async fn record_cancel(&self, request_id: Uuid) -> Option<CancelledTurnState> {
        let store = self.storage.turn_cancellation_store();
        let mut pauses = RECORD_BACKOFF.iter();
        loop {
            match store.cancel(request_id).await {
                Ok(state) => return Some(state),
                Err(error) => {
                    warn!(%request_id, %error, "could not record a cancel");
                    tokio::time::sleep(*pauses.next()?).await;
                }
            }
        }
    }

    /// Record a cancel before its request is given up, so that no redelivery
    /// runs it. Until the store has it, this process remembers it.
    pub(super) async fn persist_cancel(&self, request_id: Uuid) {
        self.turn_cancellations
            .write()
            .await
            .remember_unrecorded(request_id);
        let recorded = tokio::time::timeout(PERSIST_WAIT, self.record_cancel(request_id)).await;
        if recorded.ok().flatten().is_some() {
            self.turn_cancellations
                .write()
                .await
                .forget_unrecorded(request_id);
        } else {
            error!(
                %request_id,
                "giving up on recording a cancel; only this process knows the turn was stopped"
            );
        }
    }

    /// Worker side: nothing of this delivery of `request_id` runs here any
    /// more. `claimed` says whether it holds a share in the store.
    pub(super) async fn release_turn(&self, request_id: Uuid, claimed: bool) {
        if claimed {
            let store = self.storage.turn_cancellation_store();
            if let Err(error) = store.finish(request_id).await {
                warn!(%request_id, %error, "could not record the end of a turn");
            }
        }
        self.turn_cancellations.write().await.release(request_id);
    }

    /// Submitter side of a cancelled turn: wait for its worker to let go, so
    /// that nothing of the turn happens after `submit` returns. Returns
    /// whether a worker had started it; an unreadable store counts as started.
    pub(super) async fn await_turn_stop(&self, request_id: Uuid) -> bool {
        let store = self.storage.turn_cancellation_store();
        let deadline = Instant::now() + STOP_WAIT;
        let unreadable = |error: anyhow::Error| {
            warn!(%request_id, %error, "could not read turn cancellations");
            true
        };
        // The one write; waiting for the worker only reads.
        let state = match store.cancel(request_id).await {
            Ok(state) => state,
            Err(error) => return unreadable(error),
        };
        let mut running = state.running;
        while running && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
            running = match store.is_running(request_id).await {
                Ok(running) => running,
                Err(error) => return unreadable(error),
            };
        }
        if running {
            warn!(%request_id, "the worker has not confirmed that the turn stopped");
        }
        state.started
    }
}
