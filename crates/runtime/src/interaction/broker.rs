//! The interaction broker (ADR-0017, D2): the turn-side half of the shared
//! client-to-server interaction channel.
//!
//! A turn calls [`InteractionBroker::request`], which persists a `pending`
//! row, announces it on the turn's event sink and waits. The HTTP side calls
//! [`InteractionBroker::respond`]. The `interactions` table in `space.db` is
//! the source of truth, so the two halves work in separate processes: the
//! waiter polls the store, and a same-process `respond` also fires a oneshot
//! so the turn resumes at once.

use std::collections::HashMap;
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use opentelemetry::trace::FutureExt as _;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::task::unconstrained;
use tokio_util::sync::CancellationToken;
use tracing::{Instrument as _, debug, warn};
use uuid::Uuid;

use assistant_core::clock::{Clock, SystemClock};
use assistant_storage::{
    InteractionRow, InteractionStatus, InteractionStore, NewInteraction, ResolveOutcome,
    ToolPermissionRule, ToolPermissionRuleStore,
};

use crate::interaction::kinds::{InteractionKinds, InteractionOutcome};
use crate::orchestrator::OrchestratorEvent;

/// Default time an interaction stays open (`[permissions] interaction_timeout_secs`).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
/// How often a waiter checks the store for a resolution another process wrote.
const STORE_POLL_EVERY: Duration = Duration::from_secs(1);
/// How often a waiter proves it is alive.
const WAITER_TOUCH_EVERY: Duration = Duration::from_secs(15);
/// A `pending` row unseen for this long has no live waiter.
pub const WAITER_STALE_AFTER: Duration = Duration::from_secs(45);

/// What a turn asks its owner.
#[derive(Debug, Clone)]
pub struct InteractionRequest {
    pub conversation_id: String,
    pub run_id: String,
    pub user_id: String,
    pub kind: String,
    pub tool_call_id: Option<String>,
    /// The kind-specific request.
    pub request: Value,
    /// When the turn itself times out; `expires_at` never exceeds it.
    pub turn_deadline: Option<DateTime<Utc>>,
}

/// Who is answering, and which run they say they are answering for.
#[derive(Debug, Clone, Copy)]
pub struct Responder<'a> {
    pub user_id: &'a str,
    pub conversation_id: &'a str,
    pub run_id: &'a str,
}

impl Responder<'_> {
    /// Whether `row` belongs to this caller, conversation and run.
    pub fn owns(&self, row: &InteractionRow) -> bool {
        row.user_id == self.user_id
            && row.conversation_id == self.conversation_id
            && row.run_id == self.run_id
    }
}

/// Why [`InteractionBroker::respond`] refused.
#[derive(Debug)]
pub enum RespondError {
    /// Unknown interaction, or not the caller's.
    NotFound,
    /// Already resolved with a different answer; carries the stored row.
    Conflict(Box<InteractionRow>),
    /// Expired, cancelled, or no live waiter.
    Gone,
    /// The answer does not fit the interaction.
    Invalid(String),
    Internal(anyhow::Error),
}

impl From<anyhow::Error> for RespondError {
    fn from(e: anyhow::Error) -> Self {
        Self::Internal(e)
    }
}

/// Persists interactions and waits for their answers.
pub struct InteractionBroker {
    store: Arc<dyn InteractionStore>,
    kinds: Arc<InteractionKinds>,
    clock: Arc<dyn Clock>,
    timeout: Duration,
    /// Where "always" answers save their rule. Without it they behave as the
    /// matching once answer.
    rules: Option<Arc<dyn ToolPermissionRuleStore>>,
    /// Same-process fast path: interaction id to the waiter's wake-up.
    waiters: Mutex<HashMap<String, oneshot::Sender<()>>>,
}

/// Removes the same-process waiter when the wait ends, however it ends.
struct WaiterGuard<'a> {
    broker: &'a InteractionBroker,
    id: String,
}

impl Drop for WaiterGuard<'_> {
    fn drop(&mut self) {
        self.broker.lock_waiters().remove(&self.id);
    }
}

impl InteractionBroker {
    pub fn new(store: Arc<dyn InteractionStore>, kinds: Arc<InteractionKinds>) -> Self {
        Self {
            store,
            kinds,
            clock: Arc::new(SystemClock),
            timeout: DEFAULT_TIMEOUT,
            rules: None,
            waiters: Mutex::new(HashMap::new()),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// How long an interaction stays open before it expires.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Save the rule of an "always" answer in `rules` when it is answered.
    pub fn with_rules(mut self, rules: Arc<dyn ToolPermissionRuleStore>) -> Self {
        self.rules = Some(rules);
        self
    }

    pub fn kinds(&self) -> &Arc<InteractionKinds> {
        &self.kinds
    }

    pub fn store(&self) -> &Arc<dyn InteractionStore> {
        &self.store
    }

    fn lock_waiters(&self) -> std::sync::MutexGuard<'_, HashMap<String, oneshot::Sender<()>>> {
        self.waiters.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    fn waiter_count(&self) -> usize {
        self.lock_waiters().len()
    }

    /// Put `req` to the owner and wait for how it ends. Returns the new
    /// interaction's id and the outcome.
    ///
    /// Persists a `pending` row, emits `InteractionRequested` on `sink`, then
    /// waits for a same-process [`respond`](Self::respond), a resolution that
    /// another process wrote to the store (polled once a second), or
    /// `expires_at`, whichever comes first, while refreshing `waiter_seen_at`.
    /// Emits `InteractionResolved` before returning. Dropping the future
    /// abandons the wait; the row stays `pending` for the end-of-run cleanup.
    pub async fn request(
        &self,
        req: InteractionRequest,
        sink: Option<&mpsc::Sender<OrchestratorEvent>>,
    ) -> Result<(String, InteractionOutcome)> {
        let never = CancellationToken::new();
        self.request_until(req, sink, &never, &CancellationToken::new())
            .await
    }

    /// [`request`](Self::request), but cancelling `withdrawn` resolves a still
    /// `pending` interaction as cancelled, so that no later answer counts.
    ///
    /// `closed` is cancelled once the interaction has closed and its
    /// `InteractionResolved` has its place on `sink`, which a full stream can
    /// delay for long.
    pub async fn request_until(
        &self,
        req: InteractionRequest,
        sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        withdrawn: &CancellationToken,
        closed: &CancellationToken,
    ) -> Result<(String, InteractionOutcome)> {
        let Some(handler) = self.kinds.get(&req.kind) else {
            bail!("unknown interaction kind '{}'", req.kind);
        };
        let renders_card = handler.renders_card();
        let mut expires_at = self.clock.now()
            + chrono::Duration::from_std(self.timeout).context("interaction timeout too large")?;
        if let Some(deadline) = req.turn_deadline {
            expires_at = expires_at.min(deadline);
        }

        let row = self
            .store
            .create(NewInteraction {
                id: Uuid::new_v4().to_string(),
                conversation_id: req.conversation_id,
                run_id: req.run_id,
                user_id: req.user_id,
                kind: req.kind,
                tool_call_id: req.tool_call_id,
                request: req.request,
                expires_at,
            })
            .await?;
        let (wake, mut woken) = oneshot::channel();
        self.lock_waiters().insert(row.id.clone(), wake);
        let _guard = WaiterGuard {
            broker: self,
            id: row.id.clone(),
        };

        let requested = OrchestratorEvent::InteractionRequested {
            interaction_id: row.id.clone(),
            kind: row.kind.clone(),
            tool_call_id: row.tool_call_id.clone(),
            created_at: row.created_at,
            expires_at: row.expires_at,
            renders_card,
            request: row.request.clone(),
        };
        let announced = tokio::select! {
            // A full stream must not delay taking the question back.
            biased;
            () = withdrawn.cancelled() => false,
            () = emit(sink, requested) => true,
        };

        let settled = if announced {
            self.wait(&row, &mut woken, withdrawn).await?
        } else {
            self.close(&row, InteractionStatus::Cancelled).await?
        };
        let outcome = InteractionOutcome::from_row(&settled)
            .context("interaction left the wait while still pending")?;
        // Nobody saw an unannounced one; the end of the run records it.
        if announced {
            let resolved = OrchestratorEvent::InteractionResolved {
                interaction_id: settled.id.clone(),
                kind: settled.kind.clone(),
                resolved_at: settled.resolved_at.unwrap_or_else(|| self.clock.now()),
                outcome: outcome.clone(),
            };
            // The first poll takes a place in the channel's queue, which is
            // served in order: whatever `closed` lets go on sends after this.
            // Unconstrained, or the poll may not get that far.
            let mut sent = pin!(unconstrained(emit(sink, resolved)));
            let waiting_for_room = futures::poll!(sent.as_mut()).is_pending();
            closed.cancel();
            if waiting_for_room {
                sent.await;
            }
        }
        Ok((settled.id, outcome))
    }

    /// Wait until `row` leaves `pending`; returns its settled row.
    async fn wait(
        &self,
        row: &InteractionRow,
        woken: &mut oneshot::Receiver<()>,
        withdrawn: &CancellationToken,
    ) -> Result<InteractionRow> {
        let until_expiry = (row.expires_at - self.clock.now())
            .to_std()
            .unwrap_or(Duration::ZERO);
        let expiry = tokio::time::sleep(until_expiry);
        tokio::pin!(expiry);
        let mut poll = tokio::time::interval(STORE_POLL_EVERY);
        let mut touch = tokio::time::interval(WAITER_TOUCH_EVERY);
        // Both intervals fire at once the first time; the row is fresh.
        poll.tick().await;
        touch.tick().await;
        loop {
            tokio::select! {
                _ = &mut *woken => {}
                _ = poll.tick() => {}
                _ = touch.tick() => {
                    self.store.touch_waiter(&row.id).await?;
                    continue;
                }
                _ = &mut expiry => {
                    return self.close(row, InteractionStatus::Expired).await;
                }
                () = withdrawn.cancelled() => {
                    return self.close(row, InteractionStatus::Cancelled).await;
                }
            }
            match self.store.get(&row.id).await? {
                Some(r) if r.status != InteractionStatus::Pending => return Ok(r),
                Some(_) => {}
                None => bail!("interaction '{}' vanished", row.id),
            }
        }
    }

    /// Settle `row` without an answer. Returns the stored row, which has one
    /// if it got there first.
    async fn close(
        &self,
        row: &InteractionRow,
        status: InteractionStatus,
    ) -> Result<InteractionRow> {
        match self
            .store
            .resolve_if_pending(&row.id, status, None, None)
            .await?
        {
            ResolveOutcome::Resolved(r) | ResolveOutcome::AlreadyResolved(r) => Ok(r),
            ResolveOutcome::NotFound => bail!("interaction '{}' vanished", row.id),
        }
    }

    /// Record the owner's answer to an interaction.
    ///
    /// Checks the interaction is the caller's and still answerable, validates
    /// `response` through the kind's handler, compare-and-sets the row, and
    /// only then saves the rule an "always" answer asks for.
    /// The same answer twice returns the stored row, and saves the rule if
    /// that failed the first time; a different answer after resolution is
    /// [`RespondError::Conflict`].
    pub async fn respond(
        self: &Arc<Self>,
        who: &Responder<'_>,
        interaction_id: &str,
        response: Value,
    ) -> Result<InteractionRow, RespondError> {
        let row = self
            .store
            .get(interaction_id)
            .await?
            .filter(|r| who.owns(r))
            .ok_or(RespondError::NotFound)?;

        // On a task of its own: a caller that goes away must not leave the
        // answer settled and its rule unsaved.
        let broker = Arc::clone(self);
        let answered = async move { broker.answer(row, response).await };
        tokio::spawn(answered.in_current_span().with_current_context())
            .await
            .map_err(|e| anyhow::anyhow!("answering the interaction failed: {e}"))?
    }

    /// [`respond`](Self::respond) to a row that is the caller's.
    async fn answer(
        &self,
        row: InteractionRow,
        response: Value,
    ) -> Result<InteractionRow, RespondError> {
        if row.status != InteractionStatus::Pending {
            return self.settled_reply(row, &response).await;
        }
        let now = self.clock.now();
        let stale = now - row.waiter_seen_at
            > chrono::Duration::from_std(WAITER_STALE_AFTER).unwrap_or(chrono::Duration::MAX);
        if row.expires_at <= now || stale {
            self.store
                .resolve_if_pending(&row.id, InteractionStatus::Expired, None, None)
                .await?;
            return Err(RespondError::Gone);
        }
        self.kinds
            .validate_response(&row.kind, &row.request, &response)
            .map_err(RespondError::Invalid)?;

        // Settle first, so that a rule is only ever saved for the answer
        // that won the row.
        let outcome = self
            .store
            .resolve_if_pending(&row.id, InteractionStatus::Resolved, Some(&response), None)
            .await?;
        match outcome {
            ResolveOutcome::Resolved(won) => {
                let kept = self.keep_rule(won, &response).await;
                // Woken even without its rule: the answer stands.
                if let Some(wake) = self.lock_waiters().remove(&row.id) {
                    let _ = wake.send(());
                }
                Ok(kept?)
            }
            ResolveOutcome::AlreadyResolved(lost) => self.settled_reply(lost, &response).await,
            ResolveOutcome::NotFound => Err(RespondError::NotFound),
        }
    }

    /// Save the rule the winning `response` asks for and note it on its row.
    /// A waiter can read the row in between: one in another process, or one
    /// here that is withdrawn then. It acts without the rule's id, and at
    /// worst the next call is asked about once more.
    async fn keep_rule(&self, mut row: InteractionRow, response: &Value) -> Result<InteractionRow> {
        if let Some(saved) = self.save_rule(&row, response).await? {
            let rule_id = saved.id.to_string();
            self.store.set_rule_id(&row.id, &rule_id).await?;
            row.rule_id = Some(rule_id);
        }
        Ok(row)
    }

    /// Save the rule `response` asks for, if the kind asks for one.
    async fn save_rule(
        &self,
        row: &InteractionRow,
        response: &Value,
    ) -> Result<Option<ToolPermissionRule>> {
        let Some(rule) = self
            .kinds
            .get(&row.kind)
            .and_then(|handler| handler.saved_rule(&row.request, response))
        else {
            return Ok(None);
        };
        let Some(store) = &self.rules else {
            warn!(
                interaction = %row.id,
                "no rule store; the 'always' answer is treated as a once answer"
            );
            return Ok(None);
        };
        let saved = store
            .upsert(&row.user_id, rule.effect, &rule.rule, Some(&row.id))
            .await?;
        Ok(Some(saved))
    }

    /// End of run: cancel every `pending` interaction of `run_id` and return
    /// each row of the run whose resolution is not yet in the event log, in
    /// creation order. That includes a row whose answer won the
    /// compare-and-set just before the turn was cancelled; its waiter never
    /// emitted the resolution.
    pub async fn abandon_run(&self, run_id: &str) -> Result<Vec<InteractionRow>> {
        self.store.cancel_pending_for_run(run_id).await?;
        self.store.list_unemitted_for_run(run_id).await
    }

    /// The reply to an answer for a row that already left `pending`.
    async fn settled_reply(
        &self,
        row: InteractionRow,
        response: &Value,
    ) -> Result<InteractionRow, RespondError> {
        match row.status {
            InteractionStatus::Resolved if row.response.as_ref() == Some(response) => {
                // A row with a rule id had its rule saved; the owner may have
                // deleted it since.
                match row.rule_id {
                    Some(_) => Ok(row),
                    None => Ok(self.keep_rule(row, response).await?),
                }
            }
            InteractionStatus::Resolved => Err(RespondError::Conflict(Box::new(row))),
            _ => Err(RespondError::Gone),
        }
    }
}

/// The `InteractionResolved` event for a settled `row`, or `None` while it is
/// still `pending`. The end-of-run cleanup and the restart sweep use it to
/// write resolutions the waiter never got to emit.
pub fn resolved_event(row: &InteractionRow) -> Option<OrchestratorEvent> {
    Some(OrchestratorEvent::InteractionResolved {
        interaction_id: row.id.clone(),
        kind: row.kind.clone(),
        resolved_at: row.resolved_at.unwrap_or_else(|| SystemClock.now()),
        outcome: InteractionOutcome::from_row(row)?,
    })
}

/// Send `event` to the turn's sink, if it has one. A closed sink is not an
/// error: the interaction still resolves through the store.
async fn emit(sink: Option<&mpsc::Sender<OrchestratorEvent>>, event: OrchestratorEvent) {
    if let Some(sink) = sink
        && sink.send(event).await.is_err()
    {
        debug!("event sink closed; interaction continues without it");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant as StdInstant;

    use chrono::TimeZone;
    use futures::FutureExt as _;
    use serde_json::json;
    use tokio::sync::Notify;
    use tokio::task::JoinHandle;

    use assistant_storage::{
        InMemoryInteractionStore, InMemoryToolPermissionRuleStore, RuleEffect,
    };

    use super::*;
    use crate::interaction::kinds::{InteractionKindHandler, PushCopy, SavedRule};

    /// Wall-clock time that moves with Tokio's (paused) clock, so the store's
    /// timestamps and the broker's sleeps agree.
    struct TokioClock {
        base: DateTime<Utc>,
        start: tokio::time::Instant,
    }

    impl TokioClock {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                base: Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).single().unwrap(),
                start: tokio::time::Instant::now(),
            })
        }
    }

    impl Clock for TokioClock {
        fn now(&self) -> DateTime<Utc> {
            self.base + chrono::Duration::from_std(self.start.elapsed()).unwrap()
        }
        fn now_instant(&self) -> StdInstant {
            tokio::time::Instant::now().into_std()
        }
    }

    struct Fixture {
        broker: Arc<InteractionBroker>,
        store: Arc<InMemoryInteractionStore>,
        clock: Arc<TokioClock>,
        tx: mpsc::Sender<OrchestratorEvent>,
        rx: mpsc::Receiver<OrchestratorEvent>,
    }

    fn fixture() -> Fixture {
        let clock = TokioClock::new();
        let store = Arc::new(InMemoryInteractionStore::new().with_clock(clock.clone()));
        let broker = Arc::new(
            InteractionBroker::new(store.clone(), Arc::new(InteractionKinds::with_builtin()))
                .with_clock(clock.clone()),
        );
        let (tx, rx) = mpsc::channel(32);
        Fixture {
            broker,
            store,
            clock,
            tx,
            rx,
        }
    }

    fn request() -> InteractionRequest {
        InteractionRequest {
            conversation_id: "conv".into(),
            run_id: "run".into(),
            user_id: "alice".into(),
            kind: "tool_approval".into(),
            tool_call_id: Some("toolu_1".into()),
            request: json!({
                "tool_name": "bash", "arguments": {}, "arguments_truncated": false,
                "reason": "ask", "options": ["allow_once", "reject_once"],
            }),
            turn_deadline: None,
        }
    }

    fn owner() -> Responder<'static> {
        Responder {
            user_id: "alice",
            conversation_id: "conv",
            run_id: "run",
        }
    }

    fn allow() -> Value {
        json!({"decision": "allow_once"})
    }

    type Waiting = JoinHandle<Result<(String, InteractionOutcome)>>;

    /// Start a request and wait until it is announced. Returns the id.
    async fn start(f: &mut Fixture, req: InteractionRequest) -> (String, Waiting) {
        let broker = f.broker.clone();
        let tx = f.tx.clone();
        let task = tokio::spawn(async move { broker.request(req, Some(&tx)).await });
        match f.rx.recv().await {
            Some(OrchestratorEvent::InteractionRequested { interaction_id, .. }) => {
                (interaction_id, task)
            }
            other => panic!("expected InteractionRequested, got {other:?}"),
        }
    }

    async fn status(f: &Fixture, id: &str) -> InteractionStatus {
        f.store.get(id).await.unwrap().unwrap().status
    }

    #[tokio::test(start_paused = true)]
    async fn request_persists_pending_and_announces() {
        let mut f = fixture();
        let (id, _task) = start(&mut f, request()).await;
        let row = f.store.get(&id).await.unwrap().unwrap();
        assert_eq!(row.status, InteractionStatus::Pending);
        assert_eq!(
            (row.user_id.as_str(), row.run_id.as_str()),
            ("alice", "run")
        );
        assert_eq!(
            row.expires_at - row.created_at,
            chrono::Duration::seconds(600),
            "default expiry is ten minutes"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn announcement_carries_the_wire_fields() {
        let mut f = fixture();
        let (broker, tx) = (f.broker.clone(), f.tx.clone());
        let _task = tokio::spawn(async move { broker.request(request(), Some(&tx)).await });
        let rx = &mut f.rx;
        let Some(OrchestratorEvent::InteractionRequested {
            kind,
            tool_call_id,
            renders_card,
            request,
            created_at,
            expires_at,
            ..
        }) = rx.recv().await
        else {
            panic!("expected InteractionRequested");
        };
        assert_eq!(kind, "tool_approval");
        assert_eq!(tool_call_id.as_deref(), Some("toolu_1"));
        assert!(renders_card);
        assert_eq!(request["tool_name"], "bash");
        assert!(expires_at > created_at);
    }

    #[tokio::test(start_paused = true)]
    async fn abandon_run_cancels_pending_and_returns_every_unemitted_row() {
        let mut f = fixture();
        let (pending, _task) = start(&mut f, request()).await;
        // A second row of the run whose answer won just before the turn ended.
        let (answered, task) = start(&mut f, request()).await;
        f.broker
            .respond(&owner(), &answered, allow())
            .await
            .unwrap();
        task.await.unwrap().unwrap();
        while f.rx.try_recv().is_ok() {}
        // A third, already written to the log, and one of another run.
        let (logged, task) = start(&mut f, request()).await;
        f.broker.respond(&owner(), &logged, allow()).await.unwrap();
        task.await.unwrap().unwrap();
        while f.rx.try_recv().is_ok() {}
        f.store.mark_emitted(&logged).await.unwrap();
        let mut other = request();
        other.run_id = "other-run".into();
        let (elsewhere, _t) = start(&mut f, other).await;

        let rows = f.broker.abandon_run("run").await.unwrap();

        let got: Vec<(&str, InteractionStatus)> =
            rows.iter().map(|r| (r.id.as_str(), r.status)).collect();
        assert_eq!(
            got,
            vec![
                (pending.as_str(), InteractionStatus::Cancelled),
                (answered.as_str(), InteractionStatus::Resolved),
            ],
            "the cancelled row and the won-then-cancelled row, not the emitted or foreign ones"
        );
        assert_eq!(status(&f, &elsewhere).await, InteractionStatus::Pending);
    }

    #[tokio::test(start_paused = true)]
    async fn same_process_respond_resumes_the_waiter_at_once() {
        let mut f = fixture();
        let (id, task) = start(&mut f, request()).await;
        let began = tokio::time::Instant::now();

        let row = f.broker.respond(&owner(), &id, allow()).await.unwrap();
        assert_eq!(row.status, InteractionStatus::Resolved);

        let (got_id, outcome) = task.await.unwrap().unwrap();
        assert_eq!(got_id, id);
        assert_eq!(
            outcome,
            InteractionOutcome::Resolved {
                response: allow(),
                rule_id: None
            }
        );
        assert!(
            began.elapsed() < Duration::from_millis(500),
            "the oneshot, not the poll, woke the waiter"
        );
        assert!(matches!(
            f.rx.recv().await,
            Some(OrchestratorEvent::InteractionResolved {
                outcome: InteractionOutcome::Resolved { .. },
                ..
            })
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn resolution_written_to_the_store_resumes_the_waiter_within_two_seconds() {
        let mut f = fixture();
        let (id, task) = start(&mut f, request()).await;
        let began = tokio::time::Instant::now();

        // Another process answers: straight to the store, no local oneshot.
        f.store
            .resolve_if_pending(&id, InteractionStatus::Resolved, Some(&allow()), None)
            .await
            .unwrap();

        let (_, outcome) = task.await.unwrap().unwrap();
        assert!(matches!(outcome, InteractionOutcome::Resolved { .. }));
        assert!(
            began.elapsed() <= Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_waiter_refreshes_waiter_seen_at_every_fifteen_seconds() {
        let mut f = fixture();
        let (id, _task) = start(&mut f, request()).await;
        let created = f.store.get(&id).await.unwrap().unwrap().waiter_seen_at;

        tokio::time::sleep(Duration::from_secs(16)).await;
        let seen = f.store.get(&id).await.unwrap().unwrap().waiter_seen_at;
        assert!(
            seen - created >= chrono::Duration::seconds(15),
            "refreshed at the 15 s tick: {created} -> {seen}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn expiry_emits_expired_and_returns_it() {
        let mut f = fixture();
        let (id, task) = start(&mut f, request()).await;

        let (_, outcome) = task.await.unwrap().unwrap();
        assert_eq!(outcome, InteractionOutcome::Expired);
        assert_eq!(status(&f, &id).await, InteractionStatus::Expired);
        assert!(matches!(
            f.rx.recv().await,
            Some(OrchestratorEvent::InteractionResolved {
                outcome: InteractionOutcome::Expired,
                ..
            })
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn expires_at_is_clamped_to_the_turn_deadline() {
        let mut f = fixture();
        let mut req = request();
        req.turn_deadline = Some(f.clock.now() + chrono::Duration::seconds(90));
        let (id, task) = start(&mut f, req).await;
        let row = f.store.get(&id).await.unwrap().unwrap();
        assert_eq!(
            row.expires_at - row.created_at,
            chrono::Duration::seconds(90)
        );

        let began = tokio::time::Instant::now();
        let (_, outcome) = task.await.unwrap().unwrap();
        assert_eq!(outcome, InteractionOutcome::Expired);
        assert!(began.elapsed() < Duration::from_secs(95));
    }

    #[tokio::test(start_paused = true)]
    async fn only_the_owner_of_the_run_can_respond() {
        let mut f = fixture();
        let (id, _task) = start(&mut f, request()).await;
        let strangers = [
            Responder {
                user_id: "bob",
                ..owner()
            },
            Responder {
                conversation_id: "other",
                ..owner()
            },
            Responder {
                run_id: "other-run",
                ..owner()
            },
        ];
        for who in strangers {
            let err = f.broker.respond(&who, &id, allow()).await.unwrap_err();
            assert!(matches!(err, RespondError::NotFound), "{who:?}: {err:?}");
        }
        let err = f
            .broker
            .respond(&owner(), "no-such-id", allow())
            .await
            .unwrap_err();
        assert!(matches!(err, RespondError::NotFound));
        assert_eq!(status(&f, &id).await, InteractionStatus::Pending);
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_that_does_not_fit_leaves_the_interaction_pending() {
        let mut f = fixture();
        let (id, _task) = start(&mut f, request()).await;
        let err = f
            .broker
            .respond(&owner(), &id, json!({"decision": "allow_always"}))
            .await
            .unwrap_err();
        assert!(matches!(err, RespondError::Invalid(_)), "{err:?}");
        assert_eq!(status(&f, &id).await, InteractionStatus::Pending);
    }

    #[tokio::test(start_paused = true)]
    async fn same_answer_twice_is_ok_and_a_different_one_conflicts() {
        let mut f = fixture();
        let (id, _task) = start(&mut f, request()).await;
        let first = f.broker.respond(&owner(), &id, allow()).await.unwrap();
        let again = f.broker.respond(&owner(), &id, allow()).await.unwrap();
        assert_eq!(first, again, "a double tap returns the stored resolution");

        let err = f
            .broker
            .respond(&owner(), &id, json!({"decision": "reject_once"}))
            .await
            .unwrap_err();
        assert!(matches!(err, RespondError::Conflict(_)), "{err:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_waiter_that_went_silent_makes_respond_gone_and_expires_the_row() {
        let mut f = fixture();
        let (id, task) = start(&mut f, request()).await;
        task.abort(); // the turn process died: nobody refreshes waiter_seen_at
        let _ = task.await;

        tokio::time::sleep(Duration::from_secs(46)).await;
        let err = f.broker.respond(&owner(), &id, allow()).await.unwrap_err();
        assert!(matches!(err, RespondError::Gone), "{err:?}");
        assert_eq!(status(&f, &id).await, InteractionStatus::Expired);
    }

    #[tokio::test(start_paused = true)]
    async fn answers_after_expiry_or_cancellation_are_gone() {
        let mut f = fixture();
        let (cancelled, _task) = start(&mut f, request()).await;
        f.store.cancel_pending_for_run("run").await.unwrap();
        let err = f
            .broker
            .respond(&owner(), &cancelled, allow())
            .await
            .unwrap_err();
        assert!(matches!(err, RespondError::Gone), "cancelled: {err:?}");

        // A pending row past its expires_at is late even with a live waiter.
        let id = "late-row".to_string();
        f.store
            .create(NewInteraction {
                id: id.clone(),
                conversation_id: "conv".into(),
                run_id: "run".into(),
                user_id: "alice".into(),
                kind: "tool_approval".into(),
                tool_call_id: None,
                request: request().request,
                expires_at: f.clock.now() - chrono::Duration::seconds(1),
            })
            .await
            .unwrap();
        let err = f.broker.respond(&owner(), &id, allow()).await.unwrap_err();
        assert!(matches!(err, RespondError::Gone), "late: {err:?}");
        assert_eq!(status(&f, &id).await, InteractionStatus::Expired);
    }

    #[tokio::test(start_paused = true)]
    async fn cancelling_the_run_ends_the_wait_cancelled() {
        let mut f = fixture();
        let (_, task) = start(&mut f, request()).await;
        f.store.cancel_pending_for_run("run").await.unwrap();
        let (_, outcome) = task.await.unwrap().unwrap();
        assert_eq!(outcome, InteractionOutcome::Cancelled);
    }

    #[tokio::test(start_paused = true)]
    async fn dropping_the_waiter_unregisters_it() {
        let mut f = fixture();
        let (_, task) = start(&mut f, request()).await;
        assert_eq!(f.broker.waiter_count(), 1);
        task.abort();
        let _ = task.await;
        assert_eq!(f.broker.waiter_count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn an_unregistered_kind_cannot_be_requested() {
        let f = fixture();
        let mut req = request();
        req.kind = "future_thing".into();
        let err = f.broker.request(req, None).await.unwrap_err();
        assert!(err.to_string().contains("future_thing"), "{err}");
    }

    // -- saved rules (ADR-0017, D3) --

    fn always_request() -> InteractionRequest {
        let mut req = request();
        req.request = json!({
            "tool_name": "bash", "arguments": {"command": "git status --short"},
            "arguments_truncated": false, "reason": "ask",
            "options": ["allow_once", "allow_always", "reject_once", "reject_always"],
            "suggested_rule": "bash(git status*)",
        });
        req
    }

    fn fixture_with_rules() -> (Fixture, Arc<InMemoryToolPermissionRuleStore>) {
        let mut f = fixture();
        let rules = Arc::new(InMemoryToolPermissionRuleStore::new());
        f.broker = Arc::new(
            InteractionBroker::new(f.store.clone(), Arc::new(InteractionKinds::with_builtin()))
                .with_clock(f.clock.clone())
                .with_rules(rules.clone()),
        );
        (f, rules)
    }

    #[tokio::test(start_paused = true)]
    async fn allow_always_saves_the_suggested_rule_and_reports_its_id() {
        let (mut f, rules) = fixture_with_rules();
        let (id, task) = start(&mut f, always_request()).await;

        let row = f
            .broker
            .respond(&owner(), &id, json!({"decision": "allow_always"}))
            .await
            .unwrap();

        let saved = rules.list_for_user("alice").await.unwrap();
        assert_eq!(saved.len(), 1, "one rule saved");
        assert_eq!(saved[0].effect, RuleEffect::Allow);
        assert_eq!(saved[0].rule, "bash(git status*)");
        assert_eq!(saved[0].source_interaction_id.as_deref(), Some(id.as_str()));
        assert_eq!(row.rule_id, Some(saved[0].id.to_string()));
        let (_, outcome) = task.await.unwrap().unwrap();
        assert_eq!(
            outcome,
            InteractionOutcome::Resolved {
                response: json!({"decision": "allow_always"}),
                rule_id: Some(saved[0].id.to_string()),
            }
        );
    }

    #[tokio::test(start_paused = true)]
    async fn reject_always_saves_a_deny_rule() {
        let (mut f, rules) = fixture_with_rules();
        let (id, _task) = start(&mut f, always_request()).await;
        f.broker
            .respond(&owner(), &id, json!({"decision": "reject_always"}))
            .await
            .unwrap();
        let saved = rules.list_for_user("alice").await.unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].effect, RuleEffect::Deny);
        assert_eq!(saved[0].rule, "bash(git status*)");
    }

    #[tokio::test(start_paused = true)]
    async fn once_answers_save_nothing() {
        for decision in ["allow_once", "reject_once"] {
            let (mut f, rules) = fixture_with_rules();
            let (id, _task) = start(&mut f, always_request()).await;
            let row = f
                .broker
                .respond(&owner(), &id, json!({ "decision": decision }))
                .await
                .unwrap();
            assert_eq!(row.rule_id, None, "{decision}");
            assert!(
                rules.list_for_space().await.unwrap().is_empty(),
                "{decision}"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_same_always_answer_twice_keeps_one_rule() {
        let (mut f, rules) = fixture_with_rules();
        let (id, _task) = start(&mut f, always_request()).await;
        let answer = json!({"decision": "allow_always"});
        let first = f
            .broker
            .respond(&owner(), &id, answer.clone())
            .await
            .unwrap();
        let again = f.broker.respond(&owner(), &id, answer).await.unwrap();
        assert_eq!(first, again);
        assert_eq!(rules.list_for_space().await.unwrap().len(), 1);
    }

    /// Rule store that notes how the interaction stood when its rule was saved.
    struct WatchingRules {
        inner: InMemoryToolPermissionRuleStore,
        interactions: Arc<InMemoryInteractionStore>,
        stood: Mutex<Vec<InteractionStatus>>,
        /// Makes the next save fail.
        fail_next: AtomicBool,
        /// Holds a save until let go.
        hold: Mutex<Option<Arc<SaveHold>>>,
    }

    #[derive(Default)]
    struct SaveHold {
        reached: Notify,
        go: Notify,
    }

    #[async_trait::async_trait]
    impl ToolPermissionRuleStore for WatchingRules {
        async fn upsert(
            &self,
            user_id: &str,
            effect: RuleEffect,
            rule: &str,
            source: Option<&str>,
        ) -> Result<assistant_storage::ToolPermissionRule> {
            if let Some(row) = self.interactions.get(source.unwrap()).await? {
                self.stood.lock().unwrap().push(row.status);
            }
            if self.fail_next.swap(false, Ordering::SeqCst) {
                bail!("the rules cannot be written");
            }
            let hold = self.hold.lock().unwrap().clone();
            if let Some(hold) = hold {
                hold.reached.notify_one();
                hold.go.notified().await;
            }
            self.inner.upsert(user_id, effect, rule, source).await
        }
        async fn list_for_user(
            &self,
            u: &str,
        ) -> Result<Vec<assistant_storage::ToolPermissionRule>> {
            self.inner.list_for_user(u).await
        }
        async fn list_for_space(&self) -> Result<Vec<assistant_storage::ToolPermissionRule>> {
            self.inner.list_for_space().await
        }
        async fn get(&self, id: Uuid) -> Result<Option<assistant_storage::ToolPermissionRule>> {
            self.inner.get(id).await
        }
        async fn delete(&self, id: Uuid, owner: Option<&str>) -> Result<bool> {
            self.inner.delete(id, owner).await
        }
    }

    /// A fixture whose broker saves rules in the store returned.
    fn fixture_saving_rules(
        kinds: impl FnOnce(&Fixture) -> InteractionKinds,
    ) -> (Fixture, Arc<WatchingRules>) {
        let mut f = fixture();
        let rules = Arc::new(WatchingRules {
            inner: InMemoryToolPermissionRuleStore::new(),
            interactions: f.store.clone(),
            stood: Mutex::default(),
            fail_next: AtomicBool::new(false),
            hold: Mutex::default(),
        });
        f.broker = Arc::new(
            InteractionBroker::new(f.store.clone(), Arc::new(kinds(&f)))
                .with_clock(f.clock.clone())
                .with_rules(rules.clone()),
        );
        (f, rules)
    }

    #[tokio::test(start_paused = true)]
    async fn a_rule_is_saved_only_once_its_answer_has_settled_the_interaction() {
        let (mut f, rules) = fixture_saving_rules(|_| InteractionKinds::with_builtin());
        let (id, task) = start(&mut f, always_request()).await;

        let row = f
            .broker
            .respond(&owner(), &id, json!({"decision": "allow_always"}))
            .await
            .unwrap();

        assert_eq!(*rules.stood.lock().unwrap(), [InteractionStatus::Resolved]);
        let saved = rules.list_for_space().await.unwrap();
        assert_eq!(row.rule_id, Some(saved[0].id.to_string()));
        let (_, outcome) = task.await.unwrap().unwrap();
        assert!(
            matches!(&outcome, InteractionOutcome::Resolved { rule_id, .. } if *rule_id == row.rule_id),
            "{outcome:?}"
        );
    }

    /// `tool_approval`, with the run cancelled while its answer is validated:
    /// after `respond` saw the row pending, before it settles it.
    struct CancelledMeanwhile(Arc<InMemoryInteractionStore>);

    impl InteractionKindHandler for CancelledMeanwhile {
        fn kind(&self) -> &'static str {
            "tool_approval"
        }
        fn validate_response(&self, _: &Value, _: &Value) -> Result<(), String> {
            self.0.cancel_pending_for_run("run").now_or_never();
            Ok(())
        }
        fn observation(&self, _: &Value, _: &InteractionOutcome) -> String {
            String::new()
        }
        fn push_copy(&self, _: &Value) -> PushCopy {
            PushCopy {
                title: String::new(),
                body: String::new(),
            }
        }
        fn progress_label(&self) -> &'static str {
            ""
        }
        fn renders_card(&self) -> bool {
            true
        }
        fn saved_rule(&self, request: &Value, response: &Value) -> Option<SavedRule> {
            InteractionKinds::with_builtin()
                .get("tool_approval")?
                .saved_rule(request, response)
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_always_answer_that_loses_the_race_saves_no_rule() {
        let (mut f, rules) = fixture_saving_rules(|f| {
            let mut kinds = InteractionKinds::default();
            kinds.register(Arc::new(CancelledMeanwhile(f.store.clone())));
            kinds
        });
        let (id, _task) = start(&mut f, always_request()).await;

        let err = f
            .broker
            .respond(&owner(), &id, json!({"decision": "allow_always"}))
            .await
            .unwrap_err();

        assert!(matches!(err, RespondError::Gone), "{err:?}");
        assert!(rules.stood.lock().unwrap().is_empty(), "never saved");
    }

    #[tokio::test(start_paused = true)]
    async fn a_full_event_stream_does_not_hold_up_a_withdrawal() {
        let (f, rules) = fixture_saving_rules(|_| InteractionKinds::with_builtin());
        // Nobody reads, and there is no room.
        let (tx, _rx) = mpsc::channel(1);
        tx.try_send(OrchestratorEvent::InteractionResolved {
            interaction_id: "earlier".into(),
            kind: "tool_approval".into(),
            resolved_at: f.clock.now(),
            outcome: InteractionOutcome::Cancelled,
        })
        .unwrap();
        let withdrawn = CancellationToken::new();
        let (broker, token) = (f.broker.clone(), withdrawn.clone());
        let asking = tokio::spawn(async move {
            broker
                .request_until(
                    always_request(),
                    Some(&tx),
                    &token,
                    &CancellationToken::new(),
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(1)).await;

        withdrawn.cancel();

        let (id, outcome) = tokio::time::timeout(Duration::from_secs(1), asking)
            .await
            .expect("the wait ends")
            .unwrap()
            .unwrap();
        assert_eq!(outcome, InteractionOutcome::Cancelled);
        let late = f
            .broker
            .respond(&owner(), &id, json!({"decision": "allow_always"}))
            .await;
        assert!(matches!(late, Err(RespondError::Gone)), "{late:?}");
        assert!(rules.list_for_space().await.unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_rule_that_could_not_be_saved_is_saved_by_the_same_answer_again() {
        let (mut f, rules) = fixture_saving_rules(|_| InteractionKinds::with_builtin());
        rules.fail_next.store(true, Ordering::SeqCst);
        let (id, _task) = start(&mut f, always_request()).await;
        let answer = json!({"decision": "reject_always"});

        let failed = f.broker.respond(&owner(), &id, answer.clone()).await;
        assert!(
            matches!(failed, Err(RespondError::Internal(_))),
            "{failed:?}"
        );

        // Another answer saves no rule for it.
        let other = f
            .broker
            .respond(&owner(), &id, json!({"decision": "allow_always"}))
            .await;
        assert!(matches!(other, Err(RespondError::Conflict(_))), "{other:?}");
        assert!(rules.list_for_space().await.unwrap().is_empty());

        let row = f.broker.respond(&owner(), &id, answer).await.unwrap();

        let saved = rules.list_for_space().await.unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].effect, RuleEffect::Deny);
        assert_eq!(row.rule_id, Some(saved[0].id.to_string()));
    }

    #[tokio::test(start_paused = true)]
    async fn a_caller_that_goes_away_does_not_leave_the_answer_without_its_rule() {
        let (mut f, rules) = fixture_saving_rules(|_| InteractionKinds::with_builtin());
        let hold = Arc::new(SaveHold::default());
        *rules.hold.lock().unwrap() = Some(hold.clone());
        let (id, _task) = start(&mut f, always_request()).await;
        let (broker, answered) = (f.broker.clone(), id.clone());
        let request = tokio::spawn(async move {
            let who = owner();
            broker
                .respond(&who, &answered, json!({"decision": "allow_always"}))
                .await
        });
        hold.reached.notified().await;

        // What a client that disconnects does to its request.
        request.abort();
        assert!(request.await.unwrap_err().is_cancelled());
        hold.go.notify_one();

        let noted = async {
            loop {
                let row = f.store.get(&id).await.unwrap().unwrap();
                if row.rule_id.is_some() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), noted)
            .await
            .expect("the rule is saved and noted");
        assert_eq!(rules.list_for_space().await.unwrap().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_same_answer_again_does_not_bring_back_a_deleted_rule() {
        let (mut f, rules) = fixture_saving_rules(|_| InteractionKinds::with_builtin());
        let (id, _task) = start(&mut f, always_request()).await;
        let answer = json!({"decision": "allow_always"});
        f.broker
            .respond(&owner(), &id, answer.clone())
            .await
            .unwrap();
        let saved = rules.list_for_space().await.unwrap();
        assert!(rules.delete(saved[0].id, Some("alice")).await.unwrap());

        f.broker.respond(&owner(), &id, answer).await.unwrap();

        assert!(rules.list_for_space().await.unwrap().is_empty());
    }
}
