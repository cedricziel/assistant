//! Bus-based turn-processing worker for the orchestrator.
//!
//! These methods handle claiming messages from the message bus, dispatching
//! them to the appropriate `run_turn*` variant, and publishing results back.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use assistant_core::{
    ClaimFilter, ContentBlock, MAX_TURN_REDELIVERIES, MessageBus, OrgId, PublishRequest, SpaceId,
    ToolHandler, UserId, bus_messages, topic, types::conversation::Interface,
    types::conversation::TurnIdentity,
};
use chrono::Local;
use opentelemetry::{
    Context as OtelContext, KeyValue,
    trace::{Span as _, SpanKind, TraceContextExt},
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use super::relay::{COALESCE_WINDOW, RelayTarget, spawn_relay_sink};
use super::turn_cancellations::CANCEL_POLL_INTERVAL;
use super::{
    CancelOutcome, ExtensionRegistration, Orchestrator, SubmitTurn, TurnLease, TurnMode,
    TurnResult, parse_interface,
};
use crate::webhook_dispatch;

/// Periodically refreshes the claim of a bus message while a turn runs.
///
/// The background task is aborted when the guard is dropped.
struct ClaimHeartbeat(tokio::task::JoinHandle<()>);

impl ClaimHeartbeat {
    fn spawn(bus: Arc<dyn MessageBus>, message_id: Uuid, interval: Duration) -> Self {
        Self(tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // The first tick completes immediately; the claim is fresh then.
            ticker.tick().await;
            loop {
                ticker.tick().await;
                if let Err(e) = bus.touch(message_id).await {
                    warn!(%message_id, error = %e, "failed to refresh bus claim");
                }
            }
        }))
    }
}

impl Drop for ClaimHeartbeat {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Orchestrator {
    // ── Bus-based turn processing ────────────────────────────────────────────

    /// [`submit`](Self::submit) a turn whose [`OrchestratorEvent`](super::OrchestratorEvent)s
    /// stream through `sink`.
    ///
    /// Only a worker of this orchestrator can take the sink; a turn claimed by
    /// an orchestrator in another process streams no events. Either way the
    /// sink is released when the turn result arrives, so its receiver closes
    /// once the turn has ended.
    pub async fn submit_streaming(
        &self,
        turn: SubmitTurn,
        sink: mpsc::Sender<super::OrchestratorEvent>,
    ) -> Result<TurnResult> {
        let conversation_id = turn.conversation_id;
        self.register_token_sink(conversation_id, sink.clone())
            .await;
        let result = self.submit(turn).await;
        self.release_token_sink(conversation_id, &sink).await;
        result
    }

    /// Register an event sink for `conversation_id`'s next turn. A worker of
    /// this orchestrator that claims the turn takes it and streams through it.
    pub(crate) async fn register_token_sink(
        &self,
        conversation_id: Uuid,
        sink: mpsc::Sender<super::OrchestratorEvent>,
    ) {
        self.token_sinks.write().await.insert(conversation_id, sink);
    }

    /// Remove `conversation_id`'s event sink, but only if it is `sink`'s
    /// channel. A runner can release its own sink without touching the one a
    /// newer turn of the same conversation registered.
    pub(crate) async fn release_token_sink(
        &self,
        conversation_id: Uuid,
        sink: &mpsc::Sender<super::OrchestratorEvent>,
    ) {
        let mut sinks = self.token_sinks.write().await;
        if sinks
            .get(&conversation_id)
            .is_some_and(|registered| registered.same_channel(sink))
        {
            sinks.remove(&conversation_id);
        }
    }

    /// Let subagents of `conversation_id`'s running turn report on `sink`.
    pub(crate) async fn track_running_sink(
        &self,
        conversation_id: Uuid,
        sink: &mpsc::Sender<super::OrchestratorEvent>,
    ) {
        let mut sinks = self.running_sinks.write().await;
        sinks.retain(|_, sink| sink.strong_count() > 0);
        sinks.insert(conversation_id, sink.downgrade());
    }

    /// Register extension tools and attachments for an interface-specific turn.
    ///
    /// Call this *before* publishing the [`TurnRequest`](bus_messages::TurnRequest)
    /// to the bus.  The worker will consume the registration when it processes
    /// the request, routing to
    /// [`run_turn_with_tools`](Self::run_turn_with_tools).
    pub async fn register_extensions(
        &self,
        conversation_id: Uuid,
        tools: Vec<Arc<dyn ToolHandler>>,
        attachments: Vec<ContentBlock>,
    ) {
        self.extension_registrations.write().await.insert(
            conversation_id,
            ExtensionRegistration { tools, attachments },
        );
    }

    /// Record a deduplicated Slack event for observability.
    pub fn record_slack_duplicate_event(&self, event_kind: &str) {
        self.metrics
            .record_slack_duplicate_event(&self.agent_id, event_kind);
    }

    /// Run the turn-processing worker loop.
    ///
    /// Claims messages from the [`topic::TURN_REQUEST`] topic and dispatches
    /// them to the appropriate processing method:
    ///
    /// - **Extension tools registered** → [`run_turn_with_tools`](Self::run_turn_with_tools)
    /// - **Token sink registered** → [`run_turn_streaming`](Self::run_turn_streaming)
    /// - **Neither** → [`run_turn`](Self::run_turn)
    ///
    /// After processing, a [`TurnResult`](bus_messages::TurnResult) is
    /// published to [`topic::TURN_RESULT`].
    ///
    /// This method runs indefinitely and should be spawned as a background
    /// task.  It exits when the tokio task is cancelled / dropped.
    ///
    /// ```rust,ignore
    /// let orch = Arc::new(orchestrator);
    /// tokio::spawn({
    ///     let orch = orch.clone();
    ///     async move { orch.run_worker("worker-1").await }
    /// });
    /// ```
    pub async fn run_worker(&self, worker_id: &str) {
        self.run_worker_filtered(worker_id, None).await;
    }

    /// Run a turn-processing worker that only claims messages for the given
    /// interface.  Pass `None` to claim messages for any interface (the
    /// original `run_worker` behaviour).
    ///
    /// When multiple services share the same SQLite database, each service
    /// should scope its worker to its own interface so one service doesn't
    /// steal turns from another.
    pub async fn run_worker_filtered(&self, worker_id: &str, interface: Option<&str>) {
        info!(worker_id, ?interface, "Turn worker started");
        let mut filter = ClaimFilter::new().with_agent_id(self.agent_id.clone());
        if let Some(iface) = interface {
            filter = filter.with_interface(iface);
        }
        // The delivery the previous iteration handled, released however it ended.
        let mut held = None;
        loop {
            if let Some((run_id, claimed)) = held.take() {
                self.release_turn(run_id, claimed).await;
            }
            match self
                .bus
                .claim_filtered(topic::TURN_REQUEST, worker_id, &filter)
                .await
            {
                Ok(Some(msg)) => {
                    let turn_req: bus_messages::TurnRequest =
                        match serde_json::from_value(msg.payload.clone()) {
                            Ok(req) => req,
                            Err(e) => {
                                warn!(
                                    error = %e,
                                    msg_id = %msg.id,
                                    "Failed to deserialize TurnRequest"
                                );
                                let _ = self.bus.fail(msg.id).await;
                                continue;
                            }
                        };

                    let interface = msg
                        .interface
                        .as_deref()
                        .map(parse_interface)
                        .unwrap_or(Interface::Cli);

                    let conv_id = turn_req.conversation_id;

                    // Register turns nobody registered (the scheduler publishes
                    // straight to the bus). A conversation held by an exclusive
                    // turn defers them instead.
                    let run_id = msg.batch_id.unwrap_or(msg.id);
                    let _lease = if self.turn_registry.is_registered(run_id) {
                        None
                    } else if let Some(lease) =
                        self.turn_registry
                            .try_begin(conv_id, run_id, TurnMode::Shared)
                    {
                        Some(lease)
                    } else {
                        debug!(
                            conversation_id = %conv_id,
                            worker_id,
                            "Conversation is held by a branching turn; deferring"
                        );
                        let _ = self.bus.nack_delayed(msg.id, self.turn_defer_delay).await;
                        continue;
                    };
                    let trace_cx = turn_req
                        .traceparent
                        .as_deref()
                        .map(crate::otel_spans::context_from_traceparent);
                    let consume_parent_cx = trace_cx.clone().unwrap_or_else(OtelContext::current);
                    let mut bus_consume_span = crate::otel_spans::start_bus_span(
                        SpanKind::Consumer,
                        topic::TURN_REQUEST,
                        Some(conv_id),
                        &consume_parent_cx,
                    );
                    bus_consume_span
                        .set_attribute(KeyValue::new("bus.message_id", msg.id.to_string()));
                    if let Some(batch_id) = msg.batch_id {
                        bus_consume_span
                            .set_attribute(KeyValue::new("bus.batch_id", batch_id.to_string()));
                        bus_consume_span.set_attribute(KeyValue::new(
                            "submit.request_id",
                            batch_id.to_string(),
                        ));
                    }
                    if let Some(correlation_id) = msg.correlation_id {
                        bus_consume_span.set_attribute(KeyValue::new(
                            "bus.correlation_id",
                            correlation_id.to_string(),
                        ));
                    }
                    let bus_consume_cx = consume_parent_cx.with_span(bus_consume_span);
                    let interface_name = format!("{:?}", interface);

                    debug!(
                        conversation_id = %conv_id,
                        worker_id,
                        "Processing turn request"
                    );

                    // Prepend a timestamp prefix so the agent knows when the
                    // message arrived: `[YYYY-MM-DD HH:MM:SS TZ] <prompt>`.
                    let prompt = if let Some(ts) = turn_req.timestamp {
                        let local = ts.with_timezone(&Local);
                        format!(
                            "[{}] {}",
                            local.format("%Y-%m-%d %H:%M:%S %Z"),
                            turn_req.prompt
                        )
                    } else {
                        turn_req.prompt.clone()
                    };

                    // Take the request before touching the per-conversation
                    // maps: a request cancelled before any worker claimed it
                    // is stale, and those maps may already belong to a newer
                    // turn of the same conversation.
                    let turn_cancel = self.turn_cancellations.write().await.start(run_id);
                    let unrecorded = self.turn_cancellations.read().await.is_unrecorded(run_id);
                    let claim = if unrecorded {
                        Ok(true)
                    } else {
                        self.storage.turn_cancellation_store().claim(run_id).await
                    };
                    held = Some((run_id, matches!(claim, Ok(false))));
                    // A Stop can fire the token while the claim waits for the
                    // database, or fails: the turn must neither run nor wait
                    // for a redelivery.
                    let cancelled = if unrecorded || turn_cancel.is_cancelled() {
                        self.persist_cancel(run_id).await;
                        Ok(true)
                    } else {
                        claim
                    };
                    // Set when the turn must fail instead of running.
                    let mut unclaimable = None;
                    match cancelled {
                        Ok(false) => {}
                        Ok(true) => {
                            info!(
                                conversation_id = %conv_id,
                                worker_id,
                                submit_state = "cancelled_before_claim",
                                "Skipping a cancelled turn"
                            );
                            let _ = self.bus.ack(msg.id).await;
                            continue;
                        }
                        // Whether someone stopped it is unknown: do not run it.
                        Err(e) if msg.delivery_count < MAX_TURN_REDELIVERIES => {
                            warn!(%run_id, error = %e, "could not claim the turn; deferring");
                            let _ = self.bus.nack_delayed(msg.id, self.turn_defer_delay).await;
                            continue;
                        }
                        // The broker drops it after this delivery.
                        Err(e) => {
                            unclaimable =
                                Some(e.context("could not check whether the turn was stopped"));
                        }
                    }

                    // Check for registered side-channel resources.
                    let ext = self.extension_registrations.write().await.remove(&conv_id);
                    let mut token_sink = self.token_sinks.write().await.remove(&conv_id);

                    // A turn whose submitter streams from another process has
                    // no local sink: relay its events over the bus instead.
                    let relay = (token_sink.is_none() && turn_req.relay_events).then(|| {
                        spawn_relay_sink(
                            RelayTarget {
                                bus: self.bus.clone(),
                                agent_id: self.agent_id.clone(),
                                conversation_id: conv_id,
                                run_id,
                            },
                            COALESCE_WINDOW,
                        )
                    });
                    if let Some(relay) = &relay {
                        token_sink = relay.sender();
                    }
                    if let Some(sink) = &token_sink {
                        self.track_running_sink(conv_id, sink).await;
                    }

                    // Keep a clone of extension registrations so we can
                    // re-register them if this turn fails transiently and
                    // needs to be nacked for NATS redelivery.
                    let ext_for_retry = ext.clone();

                    // Extract identity from the bus message so tools see who
                    // initiated this turn.
                    // The run's identity is fixed here, before the first run, so
                    // a redelivery (same `batch_id` / bus id) rebuilds the same
                    // rows: the run id stamps every row, and the user row keeps
                    // one id unless the producer pre-assigned another.
                    let identity = TurnIdentity {
                        user_id: turn_req.user_id.map(UserId::from),
                        org_id: turn_req.org_id.map(OrgId::from),
                        space_id: turn_req.space_id.map(SpaceId::from),
                        interactive: turn_req.interactive,
                        run_id: Some(run_id),
                        anchor: turn_req.anchor.clone(),
                        user_message_id: turn_req.user_message_id.or(Some(run_id)),
                        model_override: turn_req.model_override.clone(),
                    };

                    // Keep the bus claim alive for as long as the turn runs so
                    // it is not reaped (or redelivered by the broker) and run
                    // twice. Dropped, and thereby aborted, on every exit path.
                    let _heartbeat = ClaimHeartbeat::spawn(
                        self.bus.clone(),
                        msg.id,
                        self.bus_heartbeat_interval,
                    );

                    // Dispatch to the appropriate processing method, racing
                    // against the turn's cancellation so a Stop or an expired
                    // submit_turn deadline aborts work rather than letting it
                    // run to completion unobserved.
                    let result: Result<TurnResult> = tokio::select! {
                        r = async {
                            if let Some(error) = unclaimable {
                                return Err(error);
                            }
                            if let Some(reg) = ext {
                                if let Some(sink) = token_sink {
                                    // Extension-tool turn with streaming (e.g. Slack).
                                    self.run_turn_with_tools_streaming(
                                        &prompt,
                                        conv_id,
                                        interface,
                                        reg.tools,
                                        Some(&bus_consume_cx),
                                        reg.attachments,
                                        sink,
                                        turn_req.attachment_ids.clone(),
                                        identity.clone(),
                                    )
                                    .await
                                } else {
                                    // Extension-tool turn without streaming (e.g. Mattermost).
                                    self.run_turn_with_tools(
                                        &prompt,
                                        conv_id,
                                        interface,
                                        reg.tools,
                                        Some(&bus_consume_cx),
                                        reg.attachments,
                                        turn_req.attachment_ids.clone(),
                                        identity.clone(),
                                    )
                                    .await
                                }
                            } else if let Some(sink) = token_sink {
                                // Streaming turn (CLI, Signal).
                                self.run_turn_streaming(
                                    &prompt,
                                    conv_id,
                                    interface,
                                    sink,
                                    Some(&bus_consume_cx),
                                    turn_req.attachment_ids.clone(),
                                    identity.clone(),
                                )
                                .await
                            } else {
                                // Standard non-streaming turn.
                                self.run_turn(
                                    &prompt,
                                    conv_id,
                                    interface,
                                    Some(&bus_consume_cx),
                                    turn_req.attachment_ids.clone(),
                                    identity.clone(),
                                )
                                .await
                            }
                        } => r,
                        () = self.turn_cancelled(run_id, &turn_cancel) => {
                            info!(
                                conversation_id = %conv_id,
                                worker_id,
                                "Turn cancelled; discarding result"
                            );
                            // The dropped turn can no longer use an approval
                            // or answer it was waiting for.
                            if let Err(e) = self
                                .interactions
                                .cancel_pending_for_run(&run_id.to_string())
                                .await
                            {
                                warn!(%run_id, error = %e, "could not cancel pending interactions");
                            }
                            // Ack the bus message so it isn't redelivered —
                            // the caller already gave up and notified the user.
                            // Recorded first: if the ack fails, the redelivery
                            // must not run the turn.
                            self.persist_cancel(run_id).await;
                            let _ = self.bus.ack(msg.id).await;
                            continue;
                        }
                    };

                    // The relayed events go out before the result does.
                    if let Some(relay) = relay {
                        relay.finish().await;
                    }

                    match result {
                        Ok(turn_result) => {
                            let bus_result = bus_turn_result(conv_id, turn_result);

                            let result_payload =
                                serde_json::to_value(&bus_result).unwrap_or_default();
                            // Propagate batch_id from the request so submit_turn
                            // can match the result to its specific request.
                            let mut pub_req =
                                PublishRequest::new(topic::TURN_RESULT, result_payload.clone())
                                    .with_agent_id(self.agent_id.clone())
                                    .with_conversation_id(conv_id)
                                    .with_causation_id(msg.id);
                            if let Some(bid) = msg.batch_id {
                                pub_req = pub_req.with_batch_id(bid);
                            } else if msg.correlation_id.is_some() {
                                self.metrics.record_submit_result_unmatched(
                                    &self.agent_id,
                                    &interface_name,
                                    "missing_request_id",
                                );
                                warn!(
                                    conversation_id = %conv_id,
                                    msg_id = %msg.id,
                                    "turn.request missing batch_id; submit_turn correlation may fail"
                                );
                            }
                            if let Some(correlation_id) = msg.correlation_id.or(msg.batch_id) {
                                pub_req = pub_req.with_correlation_id(correlation_id);
                            }

                            let mut produce_result_span = crate::otel_spans::start_bus_span(
                                SpanKind::Producer,
                                topic::TURN_RESULT,
                                Some(conv_id),
                                &bus_consume_cx,
                            );
                            match self.bus.publish(pub_req).await {
                                Ok(published_id) => {
                                    produce_result_span.set_attribute(KeyValue::new(
                                        "bus.message_id",
                                        published_id.to_string(),
                                    ));
                                    produce_result_span
                                        .set_attribute(KeyValue::new("bus.status", "ok"));
                                    produce_result_span.end();
                                    if let Err(e) = self.bus.ack(msg.id).await {
                                        warn!(
                                            error = %e,
                                            msg_id = %msg.id,
                                            conversation_id = %conv_id,
                                            interface = %interface_name,
                                            batch_id = ?msg.batch_id,
                                            correlation_id = ?msg.correlation_id,
                                            "Failed to ack bus message"
                                        );
                                    }
                                    self.announce_completed_turn(
                                        result_payload,
                                        conv_id,
                                        &interface_name,
                                    )
                                    .await;
                                    let event_payload = serde_json::json!({
                                        "conversation_id": conv_id,
                                        "content": bus_result.content,
                                        "turn": bus_result.turn,
                                        "attachment_ids": bus_result.attachment_ids,
                                        "interface": interface_name,
                                    });
                                    if let Err(e) = webhook_dispatch::dispatch_event(
                                        self.storage.as_ref(),
                                        &self.agent_id,
                                        topic::TURN_RESULT,
                                        event_payload,
                                    )
                                    .await
                                    {
                                        warn!(
                                            conversation_id = %conv_id,
                                            error = %e,
                                            "Failed to dispatch turn.result webhooks"
                                        );
                                    }
                                    info!(
                                        conversation_id = %conv_id,
                                        worker_id,
                                        "Turn completed via worker"
                                    );
                                    bus_consume_cx
                                        .span()
                                        .set_attribute(KeyValue::new("bus.status", "ok"));
                                    bus_consume_cx.span().end();
                                }
                                Err(e) => {
                                    produce_result_span
                                        .set_attribute(KeyValue::new("bus.status", "error"));
                                    produce_result_span.set_attribute(KeyValue::new("error", true));
                                    produce_result_span.set_attribute(KeyValue::new(
                                        "error.message",
                                        e.to_string(),
                                    ));
                                    produce_result_span.end();
                                    warn!(error = %e, "Failed to publish TurnResult, nacking request");
                                    let _ = self.bus.nack(msg.id).await;
                                    bus_consume_cx
                                        .span()
                                        .set_attribute(KeyValue::new("bus.status", "error"));
                                    bus_consume_cx
                                        .span()
                                        .set_attribute(KeyValue::new("error", true));
                                    bus_consume_cx.span().set_attribute(KeyValue::new(
                                        "error.message",
                                        e.to_string(),
                                    ));
                                    bus_consume_cx.span().end();
                                }
                            }
                        }
                        Err(e) => {
                            warn!(
                                error = %e,
                                conversation_id = %conv_id,
                                worker_id,
                                "Turn failed in worker"
                            );

                            // Transient LLM errors (429 rate-limit, overload,
                            // etc.) are retried silently via NATS redelivery
                            // with exponential backoff — no error published to
                            // the caller. Past `MAX_TURN_REDELIVERIES` we give
                            // up and surface the error to the conversation so
                            // the user sees something instead of silent
                            // infinite retry.
                            let action = classify_turn_failure(
                                is_transient_turn_error(&e),
                                msg.delivery_count,
                            );
                            let terminate_reason = match action {
                                TurnFailureAction::NackForRetry(delay) => {
                                    warn!(
                                        error = %e,
                                        conversation_id = %conv_id,
                                        worker_id,
                                        delivery = msg.delivery_count,
                                        delay_secs = delay.as_secs(),
                                        "Transient turn error — nacking for redelivery"
                                    );
                                    // Re-register extension tools so the
                                    // redelivered message dispatches correctly.
                                    if let Some(reg) = ext_for_retry {
                                        self.extension_registrations
                                            .write()
                                            .await
                                            .insert(conv_id, reg);
                                    }
                                    let _ = self.bus.nack_delayed(msg.id, delay).await;
                                    bus_consume_cx.span().set_attribute(KeyValue::new(
                                        "bus.status",
                                        "transient_retry",
                                    ));
                                    bus_consume_cx.span().end();
                                    continue;
                                }
                                TurnFailureAction::Terminate(reason) => reason,
                            };

                            if terminate_reason == TerminateReason::ExceededRetryCap {
                                error!(
                                    error = %e,
                                    conversation_id = %conv_id,
                                    worker_id,
                                    delivery = msg.delivery_count,
                                    "Transient turn error exceeded retry cap — terminating"
                                );
                            }

                            // Terminal error — publish a failure TurnResult so
                            // submit_turn callers get an immediate error
                            // instead of waiting until timeout. Either the
                            // error is permanent or we've exhausted the
                            // redelivery cap; in both cases we terminate the
                            // bus message so JetStream stops redelivering.
                            let (error, err_content) = match terminate_reason {
                                TerminateReason::ExceededRetryCap => {
                                    let error = format!("exceeded retry cap: {e}");
                                    (error.clone(), error)
                                }
                                TerminateReason::Permanent => {
                                    (e.to_string(), format!("Turn failed: {e}"))
                                }
                            };
                            let err_result = bus_messages::TurnResult {
                                conversation_id: conv_id,
                                content: err_content,
                                turn: 0,
                                attachment_ids: vec![],
                                message_id: None,
                                had_errors: true,
                                timing: None,
                                error: Some(error),
                            };
                            let mut pub_req = PublishRequest::new(
                                topic::TURN_RESULT,
                                serde_json::to_value(&err_result).unwrap_or_default(),
                            )
                            .with_agent_id(self.agent_id.clone())
                            .with_conversation_id(conv_id)
                            .with_causation_id(msg.id);
                            if let Some(bid) = msg.batch_id {
                                pub_req = pub_req.with_batch_id(bid);
                            } else if msg.correlation_id.is_some() {
                                self.metrics.record_submit_result_unmatched(
                                    &self.agent_id,
                                    &interface_name,
                                    "missing_request_id",
                                );
                                warn!(
                                    conversation_id = %conv_id,
                                    msg_id = %msg.id,
                                    "turn.request missing batch_id; submit_turn correlation may fail"
                                );
                            }
                            if let Some(correlation_id) = msg.correlation_id.or(msg.batch_id) {
                                pub_req = pub_req.with_correlation_id(correlation_id);
                            }
                            let mut produce_result_span = crate::otel_spans::start_bus_span(
                                SpanKind::Producer,
                                topic::TURN_RESULT,
                                Some(conv_id),
                                &bus_consume_cx,
                            );
                            match self.bus.publish(pub_req).await {
                                Ok(published_id) => {
                                    produce_result_span.set_attribute(KeyValue::new(
                                        "bus.message_id",
                                        published_id.to_string(),
                                    ));
                                    produce_result_span
                                        .set_attribute(KeyValue::new("bus.status", "ok"));
                                }
                                Err(pub_err) => {
                                    produce_result_span
                                        .set_attribute(KeyValue::new("bus.status", "error"));
                                    produce_result_span.set_attribute(KeyValue::new("error", true));
                                    produce_result_span.set_attribute(KeyValue::new(
                                        "error.message",
                                        pub_err.to_string(),
                                    ));
                                }
                            }
                            produce_result_span.end();

                            let err_payload = serde_json::json!({
                                "conversation_id": conv_id,
                                "content": err_result.content,
                                "turn": err_result.turn,
                                "attachment_ids": err_result.attachment_ids,
                                "interface": interface_name,
                            });
                            if let Err(dispatch_err) = webhook_dispatch::dispatch_event(
                                self.storage.as_ref(),
                                &self.agent_id,
                                topic::TURN_RESULT,
                                err_payload,
                            )
                            .await
                            {
                                warn!(
                                    conversation_id = %conv_id,
                                    error = %dispatch_err,
                                    "Failed to dispatch failed turn.result webhooks"
                                );
                            }

                            let _ = self.bus.fail(msg.id).await;
                            bus_consume_cx
                                .span()
                                .set_attribute(KeyValue::new("bus.status", "error"));
                            bus_consume_cx
                                .span()
                                .set_attribute(KeyValue::new("error", true));
                            bus_consume_cx
                                .span()
                                .set_attribute(KeyValue::new("error.message", e.to_string()));
                            bus_consume_cx.span().end();
                        }
                    }
                }
                Ok(None) => {
                    // No pending messages — back off.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Err(e) => {
                    error!(error = %e, worker_id, "Turn worker claim error");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
    }

    /// Publish a turn's result on [`topic::TURN_COMPLETED`] for background
    /// consumers, leaving the `turn.result` reply to the submitter alone.
    pub(super) async fn announce_completed_turn(
        &self,
        payload: serde_json::Value,
        conversation_id: Uuid,
        interface: &str,
    ) {
        let announcement = PublishRequest::new(topic::TURN_COMPLETED, payload)
            .with_agent_id(self.agent_id.clone())
            .with_conversation_id(conversation_id)
            .with_interface(interface);
        if let Err(e) = self.bus.publish(announcement).await {
            warn!(%conversation_id, error = %e, "Failed to publish turn.completed");
        }
    }

    /// Stop a turn `submit` no longer waits for, or keep it from ever
    /// starting.
    async fn abandon_turn(&self, request_id: Uuid) {
        if self.cancel_turn(request_id).await == CancelOutcome::Failed {
            self.persist_cancel(request_id).await;
        }
        self.turn_cancellations.write().await.remove(request_id);
    }

    /// Submit a turn through the message bus and wait for the result.
    ///
    /// Publishes a [`TurnRequest`](bus_messages::TurnRequest) built from `turn`
    /// to the bus and polls for the corresponding
    /// [`TurnResult`](bus_messages::TurnResult). Requires
    /// [`run_worker`](Self::run_worker) to be running in a background task.
    ///
    /// Streaming HTTP handlers set [`SubmitTurn::request_id`] so the SSE
    /// `run_id` doubles as the request id, letting clients call
    /// [`Self::cancel_turn`] with the id they already observe in `run_started`.
    pub async fn submit(&self, mut turn: SubmitTurn) -> Result<TurnResult> {
        let request_id = turn
            .request_id
            .or_else(|| turn.lease.as_ref().map(TurnLease::request_id))
            .unwrap_or_else(Uuid::new_v4);
        let conversation_id = turn.conversation_id;
        // Hold a lease for as long as `submit` waits. A conversation held by an
        // exclusive turn refuses the shared lease; the turn is then published
        // unregistered and the worker defers it until the branch turn ends.
        let _lease = turn.lease.take().or_else(|| {
            self.turn_registry
                .try_begin(conversation_id, request_id, TurnMode::Shared)
        });
        let interface = turn.interface.clone();
        // Register a cancellation token so the worker can be interrupted if
        // submit_turn times out before the turn finishes.
        let cancel_token = CancellationToken::new();
        self.turn_cancellations
            .write()
            .await
            .register(request_id, cancel_token.clone());
        let interface_label = format!("{interface:?}");
        let interface_cx = crate::otel_spans::start_interface_root_context(
            &interface,
            "submit_turn",
            Some(conversation_id),
        );
        interface_cx
            .span()
            .set_attribute(KeyValue::new("submit.request_id", request_id.to_string()));
        interface_cx
            .span()
            .set_attribute(KeyValue::new("bus.correlation_id", request_id.to_string()));
        info!(
            conversation_id = %conversation_id,
            request_id = %request_id,
            interface = %interface_label,
            submit_state = "pending",
            "submit_turn waiter state"
        );
        let turn_req = turn.to_request(crate::otel_spans::traceparent_from_context(&interface_cx));

        let mut produce_request_span = crate::otel_spans::start_bus_span(
            SpanKind::Producer,
            topic::TURN_REQUEST,
            Some(conversation_id),
            &interface_cx,
        );
        let publish_result = self
            .bus
            .publish(
                PublishRequest::new(topic::TURN_REQUEST, serde_json::to_value(&turn_req)?)
                    .with_agent_id(self.agent_id.clone())
                    .with_conversation_id(conversation_id)
                    .with_interface(format!("{:?}", interface))
                    .with_reply_to(topic::TURN_RESULT)
                    .with_correlation_id(request_id)
                    .with_batch_id(request_id),
            )
            .await;
        match publish_result {
            Ok(message_id) => {
                produce_request_span
                    .set_attribute(KeyValue::new("bus.message_id", message_id.to_string()));
                produce_request_span
                    .set_attribute(KeyValue::new("bus.batch_id", request_id.to_string()));
                produce_request_span
                    .set_attribute(KeyValue::new("bus.correlation_id", request_id.to_string()));
                produce_request_span
                    .set_attribute(KeyValue::new("submit.request_id", request_id.to_string()));
                produce_request_span.set_attribute(KeyValue::new("bus.status", "ok"));
                produce_request_span.end();
            }
            Err(e) => {
                produce_request_span.set_attribute(KeyValue::new("bus.status", "error"));
                produce_request_span.set_attribute(KeyValue::new("error", true));
                produce_request_span.set_attribute(KeyValue::new("error.message", e.to_string()));
                produce_request_span.end();
                return Err(e);
            }
        }

        // Poll for the result with a configurable timeout (default 3 h).
        // Match by both conversation_id and batch_id (request_id) so
        // overlapping turns for the same conversation don't collide.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(self.submit_timeout_secs);
        let late_result_deadline = deadline + Duration::from_secs(2);
        let filter = ClaimFilter::new()
            .with_agent_id(self.agent_id.clone())
            .with_conversation_id(conversation_id)
            .with_batch_id(request_id);
        let mut next_cancel_poll = tokio::time::Instant::now() + CANCEL_POLL_INTERVAL;
        let mut read_failing_since = None;
        loop {
            // A cancel accepted by another process is only in the store.
            if tokio::time::Instant::now() >= next_cancel_poll {
                next_cancel_poll += CANCEL_POLL_INTERVAL;
                if self.cancel_recorded(request_id).await {
                    cancel_token.cancel();
                }
            }
            // Honor external cancellation (e.g. POST .../cancel) by short-
            // circuiting the wait: no result will arrive.
            if cancel_token.is_cancelled() {
                let claimed = self.await_turn_stop(request_id).await;
                self.turn_cancellations.write().await.remove(request_id);
                info!(
                    conversation_id = %conversation_id,
                    request_id = %request_id,
                    interface = %interface_label,
                    submit_state = if claimed { "cancelled" } else { "cancelled_before_claim" },
                    "submit_turn waiter state"
                );
                let before_start = if claimed {
                    String::new()
                } else {
                    format!(
                        " before it started ({})",
                        crate::orchestrator::TURN_CANCELLED_BEFORE_START_MARKER
                    )
                };
                anyhow::bail!(
                    "{}{before_start}: submit_turn aborted by cancel_turn \
                     (conversation_id={conversation_id}, request_id={request_id})",
                    crate::orchestrator::TURN_CANCELLED_MARKER
                );
            }

            let now = tokio::time::Instant::now();
            if now > late_result_deadline {
                self.metrics
                    .record_submit_timeout(&self.agent_id, &interface_label);
                info!(
                    conversation_id = %conversation_id,
                    request_id = %request_id,
                    interface = %interface_label,
                    submit_state = "timeout",
                    "submit_turn waiter state"
                );
                self.abandon_turn(request_id).await;
                anyhow::bail!(
                    "submit_turn timed out waiting for result \
                     (conversation_id={conversation_id}, request_id={request_id})"
                );
            }

            let read = self
                .bus
                .claim_filtered(topic::TURN_RESULT, "submit_turn", &filter)
                .await;
            let read = match read {
                Ok(read) => {
                    read_failing_since = None;
                    read
                }
                // A locked database passes: the turn is still running.
                Err(error) => {
                    let since = *read_failing_since.get_or_insert(now);
                    if since.elapsed() < self.result_read_retry {
                        warn!(%request_id, %error, "could not read the turn result; retrying");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                    // Nobody could stop it once this call has returned.
                    self.abandon_turn(request_id).await;
                    return Err(error.context("could not read the turn result"));
                }
            };

            if let Some(msg) = read {
                if msg.batch_id != Some(request_id) {
                    self.metrics.record_submit_result_unmatched(
                        &self.agent_id,
                        &interface_label,
                        "batch_id_mismatch",
                    );
                    warn!(
                        conversation_id = %conversation_id,
                        request_id = %request_id,
                        msg_id = %msg.id,
                        msg_batch_id = ?msg.batch_id,
                        submit_state = "mismatch",
                        "submit_turn received mismatched turn.result batch_id"
                    );
                    self.bus.nack(msg.id).await?;
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    continue;
                }
                let mut consume_result_span = crate::otel_spans::start_bus_span(
                    SpanKind::Consumer,
                    topic::TURN_RESULT,
                    Some(conversation_id),
                    &interface_cx,
                );
                consume_result_span
                    .set_attribute(KeyValue::new("bus.message_id", msg.id.to_string()));
                consume_result_span
                    .set_attribute(KeyValue::new("bus.batch_id", request_id.to_string()));
                consume_result_span
                    .set_attribute(KeyValue::new("bus.correlation_id", request_id.to_string()));
                consume_result_span
                    .set_attribute(KeyValue::new("submit.request_id", request_id.to_string()));
                let bus_result: bus_messages::TurnResult = serde_json::from_value(msg.payload)?;
                if bus_result.conversation_id != conversation_id {
                    self.metrics.record_submit_result_unmatched(
                        &self.agent_id,
                        &interface_label,
                        "conversation_id_mismatch",
                    );
                    warn!(
                        conversation_id = %conversation_id,
                        request_id = %request_id,
                        msg_id = %msg.id,
                        result_conversation_id = %bus_result.conversation_id,
                        submit_state = "mismatch",
                        "submit_turn received mismatched turn.result conversation_id"
                    );
                    self.bus.nack(msg.id).await?;
                    consume_result_span.set_attribute(KeyValue::new("bus.status", "mismatch"));
                    consume_result_span.end();
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    continue;
                }
                self.bus.ack(msg.id).await?;
                self.turn_cancellations.write().await.remove(request_id);
                consume_result_span.set_attribute(KeyValue::new("bus.status", "ok"));
                consume_result_span.end();
                if now > deadline {
                    self.metrics
                        .record_submit_late_result(&self.agent_id, &interface_label);
                    info!(
                        conversation_id = %conversation_id,
                        request_id = %request_id,
                        interface = %interface_label,
                        submit_state = "late_result",
                        "submit_turn waiter state"
                    );
                } else {
                    info!(
                        conversation_id = %conversation_id,
                        request_id = %request_id,
                        interface = %interface_label,
                        submit_state = "matched",
                        "submit_turn waiter state"
                    );
                }
                return turn_result_from_bus(bus_result);
            }

            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

// -- Bus conversions ----------------------------------------------------------

/// Converts an orchestrator [`TurnResult`] into the bus message published to
/// the submitter. Attachment bytes stay behind; only their IDs travel.
fn bus_turn_result(conversation_id: Uuid, turn_result: TurnResult) -> bus_messages::TurnResult {
    bus_messages::TurnResult {
        conversation_id,
        content: turn_result.answer,
        turn: 0,
        attachment_ids: turn_result.attachment_ids,
        message_id: turn_result.message_id,
        had_errors: turn_result.had_errors,
        timing: turn_result.timing,
        error: None,
    }
}

/// Converts a bus result back into the orchestrator [`TurnResult`] returned
/// to the `submit_turn` caller, or into the error that ended the turn.
fn turn_result_from_bus(bus_result: bus_messages::TurnResult) -> Result<TurnResult> {
    if let Some(error) = bus_result.error {
        anyhow::bail!(error);
    }
    Ok(TurnResult {
        answer: bus_result.content,
        attachments: vec![],
        attachment_ids: bus_result.attachment_ids,
        message_id: bus_result.message_id,
        had_errors: bus_result.had_errors,
        timing: bus_result.timing,
    })
}

// -- Transient error helpers --------------------------------------------------

/// Returns `true` if the turn error is transient (rate-limit / overload) and
/// the message should be nacked for redelivery rather than permanently failed.
fn is_transient_turn_error(e: &anyhow::Error) -> bool {
    use assistant_llm_provider::retry::is_transient_error_message;
    is_transient_error_message(&e.to_string())
}

/// Exponential backoff delay for NATS redelivery based on how many times the
/// message has already been delivered.
///
/// | delivery | delay  |
/// |----------|--------|
/// | 1        | 30 s   |
/// | 2        | 60 s   |
/// | 3        | 120 s  |
/// | 4+       | 240 s  |
///
/// The cap of 240 s is chosen to stay well below the consumer `ack_wait`
/// (300 s), preventing NATS from redelivering before we explicitly nack.
fn transient_nack_delay(delivery_count: u32) -> Duration {
    let secs = match delivery_count {
        1 => 30,
        2 => 60,
        3 => 120,
        _ => 240,
    };
    Duration::from_secs(secs)
}

/// What the worker should do with a failed turn message.
#[derive(Debug, PartialEq, Eq)]
enum TurnFailureAction {
    /// Transient error; nack with the given delay so JetStream redelivers.
    NackForRetry(Duration),
    /// Terminate the message: publish a terminal `TurnResult` and ack with
    /// `AckKind::Term` so JetStream stops redelivering. Reason distinguishes
    /// permanent errors from cap exhaustion for the user-facing message.
    Terminate(TerminateReason),
}

#[derive(Debug, PartialEq, Eq)]
enum TerminateReason {
    /// Classifier reports the error is permanent (billing, auth, etc.).
    Permanent,
    /// Error is transient but the message has been redelivered too many times.
    ExceededRetryCap,
}

/// Decide what to do with a failed turn message. Pure function — exists so
/// the cap/permanent decision can be unit-tested without wiring a full bus.
fn classify_turn_failure(transient: bool, delivery_count: u32) -> TurnFailureAction {
    if !transient {
        return TurnFailureAction::Terminate(TerminateReason::Permanent);
    }
    if delivery_count >= MAX_TURN_REDELIVERIES {
        return TurnFailureAction::Terminate(TerminateReason::ExceededRetryCap);
    }
    TurnFailureAction::NackForRetry(transient_nack_delay(delivery_count))
}

#[cfg(test)]
mod transient_failure_tests {
    use super::*;

    #[test]
    fn transient_below_cap_nacks_with_backoff() {
        assert_eq!(
            classify_turn_failure(true, 1),
            TurnFailureAction::NackForRetry(Duration::from_secs(30))
        );
        assert_eq!(
            classify_turn_failure(true, 2),
            TurnFailureAction::NackForRetry(Duration::from_secs(60))
        );
        assert_eq!(
            classify_turn_failure(true, 3),
            TurnFailureAction::NackForRetry(Duration::from_secs(120))
        );
        assert_eq!(
            classify_turn_failure(true, 4),
            TurnFailureAction::NackForRetry(Duration::from_secs(240))
        );
        assert_eq!(
            classify_turn_failure(true, MAX_TURN_REDELIVERIES - 1),
            TurnFailureAction::NackForRetry(Duration::from_secs(240))
        );
    }

    #[test]
    fn transient_at_cap_terminates_with_cap_reason() {
        assert_eq!(
            classify_turn_failure(true, MAX_TURN_REDELIVERIES),
            TurnFailureAction::Terminate(TerminateReason::ExceededRetryCap)
        );
        assert_eq!(
            classify_turn_failure(true, MAX_TURN_REDELIVERIES + 1),
            TurnFailureAction::Terminate(TerminateReason::ExceededRetryCap)
        );
    }

    #[test]
    fn permanent_terminates_immediately_regardless_of_count() {
        assert_eq!(
            classify_turn_failure(false, 1),
            TurnFailureAction::Terminate(TerminateReason::Permanent)
        );
        assert_eq!(
            classify_turn_failure(false, 0),
            TurnFailureAction::Terminate(TerminateReason::Permanent)
        );
    }

    #[test]
    fn permanent_billing_error_is_classified_permanent() {
        let e = anyhow::anyhow!(
            "API error (429 Too Many Requests): Your account is suspended due to insufficient balance, please recharge"
        );
        assert!(
            !is_transient_turn_error(&e),
            "billing-suspension 429 must classify as permanent so the worker terminates"
        );
    }

    #[test]
    fn ordinary_429_remains_transient() {
        let e = anyhow::anyhow!("API error 429: Too Many Requests");
        assert!(is_transient_turn_error(&e));
    }
}

#[cfg(test)]
mod turn_result_conversion_tests {
    use super::*;

    fn timed_result() -> TurnResult {
        TurnResult {
            answer: "hello".into(),
            attachments: vec![],
            attachment_ids: vec![Uuid::new_v4()],
            message_id: Some(Uuid::new_v4()),
            had_errors: false,
            timing: Some(assistant_core::TurnTiming {
                time_to_first_token_ms: Some(800),
                total_ms: 3000,
                output_tokens: Some(120),
                decode_ms: Some(2200),
            }),
        }
    }

    fn clone_result(r: &TurnResult) -> TurnResult {
        TurnResult {
            answer: r.answer.clone(),
            attachments: vec![],
            attachment_ids: r.attachment_ids.clone(),
            message_id: r.message_id,
            had_errors: r.had_errors,
            timing: r.timing.clone(),
        }
    }

    #[test]
    fn timing_survives_the_bus_round_trip() {
        let original = timed_result();
        let bus = bus_turn_result(Uuid::new_v4(), clone_result(&original));
        assert_eq!(bus.timing, original.timing, "orchestrator -> bus");

        let json = serde_json::to_value(&bus).unwrap();
        let wire: bus_messages::TurnResult = serde_json::from_value(json).unwrap();
        let back = turn_result_from_bus(wire).unwrap();
        assert_eq!(back.timing, original.timing, "bus -> orchestrator");
        assert_eq!(back.answer, original.answer);
        assert_eq!(back.attachment_ids, original.attachment_ids);
        assert_eq!(back.message_id, original.message_id);
    }

    #[test]
    fn missing_timing_stays_none() {
        let mut original = timed_result();
        original.timing = None;
        let bus = bus_turn_result(Uuid::new_v4(), clone_result(&original));
        assert_eq!(turn_result_from_bus(bus).unwrap().timing, None);
    }
}
