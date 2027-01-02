//! Subagent runner implementation for the orchestrator.
//!
//! Contains the [`SubagentRunner`] trait implementation that allows the
//! orchestrator to spawn isolated sub-agent conversations with restricted
//! tool sets and independent cancellation tokens.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use assistant_core::{
    AgentReport, AgentReportStatus, AgentSpawn, ChatHistoryMessage, ChatRole, LlmResponse,
    StreamChunk, SubagentRunner, ToolOutput, types::conversation::DEFAULT_MAX_AGENT_DEPTH,
    types::conversation::ExecutionContext, types::conversation::Interface,
    types::conversation::Message, types::conversation::TurnIdentity,
};
use assistant_storage::{AgentStore, ConversationStore, StorageLayer};
use assistant_tool_executor::{ToolExecutor, ToolOverlay};
use async_trait::async_trait;
use opentelemetry::{
    Context as OtelContext, KeyValue, global,
    trace::{Span as _, TraceContextExt, Tracer as _},
};
use opentelemetry_semantic_conventions::attribute::EXCEPTION_MESSAGE;
use tokio::sync::{RwLock, mpsc};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, debug, info, info_span, warn};
use uuid::Uuid;

use super::Orchestrator;
use super::dispatch::{Executed, ScopedCall};
use super::nested::TurnScripts;
use super::stream_event::OrchestratorEvent;
use super::tool_loading::TurnTools;
use crate::history::{FinalAnswerMeta, persist_final_answer};
use crate::webhook_dispatch;

/// Cleans up after a subagent run, also when the parent turn is cancelled and
/// drops the run halfway.
struct RunningSubagent {
    agent_id: String,
    conversation_id: Uuid,
    token: CancellationToken,
    tokens: Arc<RwLock<HashMap<String, CancellationToken>>>,
    storage: Arc<StorageLayer>,
    executor: Arc<ToolExecutor>,
}

impl Drop for RunningSubagent {
    fn drop(&mut self) {
        // Marks this run's token, so the clean-up cannot remove the token of a
        // newer run of the same persona.
        self.token.cancel();
        // Nobody can continue this conversation: it has no owner, and every
        // client only reaches conversations of its user.
        self.executor.end_conversation(self.conversation_id);
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let agent_id = std::mem::take(&mut self.agent_id);
        let conversation_id = self.conversation_id.to_string();
        let tokens = self.tokens.clone();
        let storage = self.storage.clone();
        runtime.spawn(async move {
            {
                let mut tokens = tokens.write().await;
                if tokens.get(&agent_id).is_some_and(|t| t.is_cancelled()) {
                    tokens.remove(&agent_id);
                }
            }
            // A run that finished is no longer `running`, so this leaves it be.
            if let Err(e) = storage
                .agent_store()
                .cancel_running(
                    &agent_id,
                    Some(&conversation_id),
                    "The parent turn was stopped",
                )
                .await
            {
                warn!(%agent_id, %e, "Failed to mark the subagent as cancelled");
            }
        });
    }
}

/// A sink whose events reach `parent` as those of subagent `agent_id`. The
/// task ends once every sender is dropped and all events are passed on.
fn forward_to_parent(
    parent: &mpsc::Sender<OrchestratorEvent>,
    agent_id: &str,
) -> (mpsc::Sender<OrchestratorEvent>, JoinHandle<()>) {
    let (tx, mut rx) = mpsc::channel(16);
    let parent = parent.clone();
    let agent_id = agent_id.to_string();
    let task = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            let _ = parent
                .send(OrchestratorEvent::SubagentEvent {
                    agent_id: agent_id.clone(),
                    inner: Box::new(event),
                })
                .await;
        }
    });
    (tx, task)
}

#[async_trait]
impl SubagentRunner for Orchestrator {
    /// Run an isolated sub-agent turn synchronously.
    ///
    /// Creates a fresh conversation, restricts the available tool set, and
    /// runs the normal tool-calling loop until the sub-agent produces a final
    /// answer (or hits the iteration limit).  A [`CancellationToken`] is
    /// registered for the lifetime of the subagent so that external callers
    /// can cancel it via [`cancel_agent`].
    ///
    /// # Observability
    ///
    /// A root `subagent` OTel span is created as a child of the **current**
    /// context (typically the parent turn's `agent` tool span).  This
    /// links the subagent's trace tree to the parent conversation's trace,
    /// giving end-to-end visibility across agent boundaries.  Inside the
    /// subagent span, per-iteration LLM and tool spans mirror the structure
    /// of [`run_turn`].
    async fn run_subagent(&self, spawn: AgentSpawn, parent_depth: u32) -> Result<AgentReport> {
        let new_depth = parent_depth + 1;
        if new_depth > DEFAULT_MAX_AGENT_DEPTH {
            return Ok(AgentReport {
                status: AgentReportStatus::Failed,
                content: format!(
                    "Maximum subagent nesting depth ({}) exceeded. \
                     Cannot spawn agent '{}'.",
                    DEFAULT_MAX_AGENT_DEPTH, spawn.agent_id
                ),
                data: None,
            });
        }

        let conversation_id = Uuid::new_v4();
        let execution_agent_id = if spawn.persona_bound {
            spawn.agent_id.clone()
        } else {
            format!("anonymous::{}", spawn.agent_id)
        };
        let parent_conversation_id = spawn
            .parent_conversation_id
            .unwrap_or(conversation_id)
            .to_string();
        let parent_agent_id = spawn
            .parent_agent_id
            .clone()
            .unwrap_or_else(|| self.agent_id.clone());

        // -- OTel: root subagent span (child of current context) ---------------
        let tracer = global::tracer("assistant.orchestrator");
        let parent_cx = OtelContext::current();
        let mut agent_span =
            tracer.start_with_context(format!("subagent {}", spawn.agent_id), &parent_cx);
        agent_span.set_attribute(KeyValue::new("agent_id", spawn.agent_id.clone()));
        agent_span.set_attribute(KeyValue::new(
            "conversation_id",
            conversation_id.to_string(),
        ));
        agent_span.set_attribute(KeyValue::new("agent.depth", new_depth as i64));
        agent_span.set_attribute(KeyValue::new("agent.task", spawn.task.clone()));
        let agent_cx = parent_cx.with_span(agent_span);

        info!(
            agent_id = %spawn.agent_id,
            parent_agent_id = %parent_agent_id,
            task = %spawn.task,
            depth = new_depth,
            conversation_id = %conversation_id,
            "Spawning subagent"
        );
        self.metrics
            .agent_spawn_count
            .add(1, &[KeyValue::new("agent.id", parent_agent_id.clone())]);

        // Look up the parent conversation's event sink for forwarding inner events.
        // Clone the sender and drop the lock before awaiting send to avoid holding
        // the read guard across an await point (backpressure could block other writers).
        let parent_event_sink: Option<mpsc::Sender<OrchestratorEvent>> =
            if let Some(parent_conv_id) = spawn.parent_conversation_id {
                let sink = {
                    let sinks = self.running_sinks.read().await;
                    sinks.get(&parent_conv_id).and_then(|s| s.upgrade())
                };
                // Emit SubagentStarted.
                if let Some(ref s) = sink {
                    let _ = s
                        .send(OrchestratorEvent::SubagentStarted {
                            agent_id: spawn.agent_id.clone(),
                            task: spawn.task.clone(),
                        })
                        .await;
                    // Its own subagents report there too.
                    self.track_running_sink(conversation_id, s).await;
                }
                sink
            } else {
                None
            };

        // Register a cancellation token for this agent.
        let cancel_token = CancellationToken::new();
        self.agent_cancellations
            .write()
            .await
            .insert(spawn.agent_id.clone(), cancel_token.clone());
        let _running = RunningSubagent {
            agent_id: spawn.agent_id.clone(),
            conversation_id,
            token: cancel_token.clone(),
            tokens: self.agent_cancellations.clone(),
            storage: self.storage.clone(),
            executor: self.executor.clone(),
        };

        // Build the tool allowlist.  An empty list in AgentSpawn means "all
        // tools", which maps to `None` in ExecutionContext.
        let allowed_tools = if spawn.allowed_tools.is_empty() {
            None
        } else {
            Some(spawn.allowed_tools.clone())
        };

        // Determine the tool specs to advertise to the LLM for this subagent.
        self.llm.ready().await;
        let provider_caps = self.llm.capabilities();
        let registry = self.executor.to_specs_filtered(&allowed_tools);
        // A subagent has no user attached, so it never sees rich-client tools.
        let scripts = TurnScripts::new(&registry, false);
        let mut tool_specs = Self::filter_tool_specs(registry, &provider_caps, false);
        let mut overlay = ToolOverlay::default();
        self.describe_run_code(
            &mut tool_specs,
            &overlay,
            &scripts.offered,
            allowed_tools.as_deref(),
            None,
            false,
        )
        .await;
        let mut tools = if allowed_tools.is_none() {
            TurnTools::on_demand(tool_specs, &mut overlay)
        } else {
            // An allowlist is short, and would not let the child load tools.
            TurnTools::all(tool_specs)
        };

        // Build the system prompt.  If the spawn request provides one, use it;
        // otherwise fall back to the default composed prompt.
        let system_prompt = match spawn.system_prompt {
            Some(ref prompt) if !prompt.is_empty() => prompt.clone(),
            _ => {
                self.compose_system_prompt(&Interface::Scheduler, false)
                    .await
            }
        };
        let system_prompt = tools.add_listing(system_prompt);

        // Set up the conversation and history with the task as the user message.
        let (conv_store, mut history, base_turn) = self
            .prepare_history(
                &spawn.task,
                conversation_id,
                Vec::new(),
                &[],
                &execution_agent_id,
                &TurnIdentity::default(),
            )
            .await?;

        // Record the agent in the lifecycle table.
        let agent_store = self.storage.agent_store();
        if let Err(e) = agent_store
            .create(
                &spawn.agent_id,
                Some(&parent_agent_id),
                &parent_conversation_id,
                &conversation_id.to_string(),
                &spawn.task,
                new_depth,
            )
            .await
        {
            warn!(agent_id = %spawn.agent_id, %e, "Failed to persist agent record");
        }

        // Track tool usage for post-turn skill learning.
        let mut subagent_tool_count: usize = 0;
        let mut subagent_had_errors = false;
        let mut subagent_active_skill: Option<String> = None;

        // Tool-calling loop (same structure as run_turn, but with restricted context).
        let report = 'outer: {
            for iteration in 0..self.max_iterations {
                // Check for cancellation before each iteration.
                if cancel_token.is_cancelled() {
                    info!(
                        agent_id = %spawn.agent_id,
                        iteration,
                        "Subagent cancelled before iteration"
                    );
                    crate::history::persist_error_recovery(&conv_store, conversation_id).await;
                    let msg = format!("Subagent '{}' was cancelled", spawn.agent_id);
                    let _ = agent_store
                        .complete(
                            &spawn.agent_id,
                            assistant_storage::AgentStatus::Cancelled,
                            Some(&msg),
                        )
                        .await;
                    // Record cancellation on the agent span.
                    let span = agent_cx.span();
                    span.set_attribute(KeyValue::new("agent.status", "cancelled"));
                    span.end();
                    break 'outer AgentReport {
                        status: AgentReportStatus::Cancelled,
                        content: msg,
                        data: None,
                    };
                }

                let iteration_span = info_span!(
                    "subagent_iteration",
                    agent_id = %spawn.agent_id,
                    iteration
                );
                debug!(parent: &iteration_span, iteration, agent_id = %spawn.agent_id, "Subagent tool-calling loop");
                let tool_specs = tools.offered(&history);

                // -- OTel: LLM span (child of agent span) ---------------------
                let mut llm_span = crate::otel_spans::start_llm_span(
                    conversation_id,
                    self.llm.as_ref(),
                    iteration,
                    &agent_cx,
                    self.trace_content,
                    &system_prompt,
                    &history,
                    &tool_specs,
                );
                let llm_traceparent = crate::otel_spans::traceparent_from_span(&llm_span);
                let llm_start = std::time::Instant::now();
                let response = if let Some(ref parent_sink) = parent_event_sink {
                    // Stream subagent LLM output, forwarding chunks as SubagentEvent.
                    let (chunk_tx, mut chunk_rx) = mpsc::channel::<StreamChunk>(64);
                    let parent_sink_clone = parent_sink.clone();
                    let agent_id_clone = spawn.agent_id.clone();
                    let forward_handle = tokio::spawn(async move {
                        while let Some(chunk) = chunk_rx.recv().await {
                            let inner = match chunk {
                                StreamChunk::Text(t) => OrchestratorEvent::Token(t),
                                StreamChunk::Thinking(t) => OrchestratorEvent::Thinking(t),
                            };
                            let _ = parent_sink_clone
                                .send(OrchestratorEvent::SubagentEvent {
                                    agent_id: agent_id_clone.clone(),
                                    inner: Box::new(inner),
                                })
                                .await;
                        }
                    });
                    let result = self
                        .llm
                        .chat_with(
                            &system_prompt,
                            &history,
                            &tool_specs,
                            &self.chat_options(),
                            Some(chunk_tx),
                        )
                        .instrument(iteration_span.clone())
                        .await;
                    forward_handle.await.ok();
                    result
                } else {
                    self.llm
                        .chat_with(
                            &system_prompt,
                            &history,
                            &tool_specs,
                            &self.chat_options(),
                            None,
                        )
                        .instrument(iteration_span.clone())
                        .await
                };
                let llm_elapsed = llm_start.elapsed();
                let response = match response {
                    Ok(r) => r,
                    Err(e) => {
                        llm_span.set_attribute(KeyValue::new("error", true));
                        llm_span.set_attribute(KeyValue::new(EXCEPTION_MESSAGE, e.to_string()));
                        llm_span.end();
                        crate::history::persist_error_recovery(&conv_store, conversation_id)
                            .instrument(iteration_span.clone())
                            .await;
                        self.metrics
                            .record_error(&parent_agent_id, "llm_error", "run_subagent");
                        let msg = format!("LLM error: {e}");
                        let _ = agent_store
                            .complete(
                                &spawn.agent_id,
                                assistant_storage::AgentStatus::Failed,
                                Some(&msg),
                            )
                            .instrument(iteration_span.clone())
                            .await;
                        let span = agent_cx.span();
                        span.set_attribute(KeyValue::new("agent.status", "failed"));
                        span.end();
                        break 'outer AgentReport {
                            status: AgentReportStatus::Failed,
                            content: msg,
                            data: None,
                        };
                    }
                };
                crate::otel_spans::finish_llm_span(
                    &mut llm_span,
                    response.meta(),
                    &response,
                    self.trace_content,
                    Some((
                        &self.metrics,
                        &parent_agent_id,
                        self.llm.provider_name(),
                        llm_elapsed,
                    )),
                );

                match response {
                    // ── Final answer ──────────────────────────────────────────
                    LlmResponse::FinalAnswer(text, _meta) => {
                        info!(
                            iteration,
                            agent_id = %spawn.agent_id,
                            "Subagent returned final answer"
                        );

                        if !text.trim().is_empty() {
                            let assistant_msg = {
                                let mut m = Message::assistant(conversation_id, &text);
                                m.turn = base_turn + iteration as i64 + 1;
                                m
                            };
                            if let Err(e) = persist_final_answer(
                                &conv_store,
                                &self.storage.message_timing_store(),
                                assistant_msg,
                                FinalAnswerMeta {
                                    traceparent: llm_traceparent,
                                    timing: None,
                                    model: Some(self.llm.model_name().to_string()),
                                },
                            )
                            .instrument(iteration_span.clone())
                            .await
                            {
                                warn!("Failed to persist subagent answer: {e}");
                            }
                        }

                        // Truncate for the summary column.
                        let summary: String = text.chars().take(500).collect();
                        let _ = agent_store
                            .complete(
                                &spawn.agent_id,
                                assistant_storage::AgentStatus::Completed,
                                Some(&summary),
                            )
                            .instrument(iteration_span.clone())
                            .await;

                        // Finalize the agent span with success.
                        let span = agent_cx.span();
                        span.set_attribute(KeyValue::new("agent.status", "completed"));
                        span.set_attribute(KeyValue::new(
                            "agent.iterations",
                            (iteration + 1) as i64,
                        ));
                        span.end();

                        // Spawn post-turn skill evaluation for this subagent (fire-and-forget).
                        // Subagents don't inherit active_skill from the parent, so the
                        // heuristic gate evaluates them as standalone turns.
                        if self.learning_config.enabled && self.learning_config.auto_create_skills {
                            crate::skill_learner::spawn_post_turn_eval(
                                crate::skill_learner::TurnContext {
                                    conversation_id,
                                    agent_id: spawn.agent_id.clone(),
                                    tool_count: subagent_tool_count,
                                    had_errors: subagent_had_errors,
                                    active_skill: None,
                                    history: history.to_vec(),
                                },
                                self.learning_config.clone(),
                                std::sync::Arc::clone(&self.storage),
                                std::sync::Arc::clone(&self.registry),
                                std::sync::Arc::clone(&self.llm),
                            );
                        }

                        break 'outer AgentReport {
                            status: AgentReportStatus::Completed,
                            content: text,
                            data: None,
                        };
                    }

                    // ── Tool calls ────────────────────────────────────────────
                    LlmResponse::ToolCalls(tool_call_resp) => {
                        // Emit batch thinking from tool-call response.
                        if let Some(ref thinking) = tool_call_resp.thinking
                            && let Some(ref parent_sink) = parent_event_sink
                        {
                            let _ = parent_sink
                                .send(OrchestratorEvent::SubagentEvent {
                                    agent_id: spawn.agent_id.clone(),
                                    inner: Box::new(OrchestratorEvent::Thinking(thinking.clone())),
                                })
                                .await;
                        }
                        let tool_call_items = tool_call_resp.items;
                        debug!(
                            count = tool_call_items.len(),
                            agent_id = %spawn.agent_id,
                            "Subagent requested tool execution(s)"
                        );

                        Self::persist_tool_calls(
                            &mut history,
                            &conv_store,
                            conversation_id,
                            base_turn + iteration as i64 + 1,
                            &tool_call_items,
                            tool_call_resp.provider_state.as_ref(),
                        )
                        .instrument(iteration_span.clone())
                        .await;

                        for tool_call_item in tool_call_items {
                            // Check cancellation between individual tool executions.
                            if cancel_token.is_cancelled() {
                                info!(
                                    agent_id = %spawn.agent_id,
                                    "Subagent cancelled during tool execution"
                                );
                                break;
                            }

                            let name = tool_call_item.name;
                            let params = tool_call_item.params;
                            let tool_call_id = tool_call_item.id;
                            let turn_index = base_turn + iteration as i64 + 1;

                            // -- OTel: tool span (child of agent span) ---------
                            let mut otel_span = crate::otel_spans::start_tool_span(
                                conversation_id,
                                iteration,
                                turn_index,
                                &Interface::Scheduler,
                                &name,
                                &params,
                                &agent_cx,
                                None, // subagent tools don't inherit active_skill
                            );

                            let ctx = ExecutionContext {
                                conversation_id,
                                agent_id: execution_agent_id.clone(),
                                turn: iteration as i64,
                                interface: Interface::Scheduler,
                                interactive: false,
                                run_id: None,
                                allowed_tools: allowed_tools.clone(),
                                depth: new_depth,
                                user_id: None,
                                org_id: None,
                                space_id: None,
                            };

                            let requires_confirm = self
                                .executor
                                .list_tools()
                                .iter()
                                .any(|h| h.name() == name && h.requires_confirmation());
                            let task_context = super::dispatch::task_context(&history);
                            let authorization = self
                                .authorize_tool_call(
                                    &name,
                                    &params,
                                    &ctx,
                                    requires_confirm,
                                    task_context,
                                    None,
                                    None,
                                )
                                .await;

                            let start = std::time::Instant::now();
                            let exec_result: Executed = match authorization {
                                Ok(()) => {
                                    self.execute_in_scope(ScopedCall {
                                        overlay: &overlay,
                                        name: &name,
                                        params: &params,
                                        ctx: &ctx,
                                        task_context,
                                        event_sink: None,
                                        tool_call_id: tool_call_id.as_deref(),
                                        scripts: &scripts,
                                        cancel: Some(&cancel_token),
                                        span: otel_span.span_context().clone(),
                                    })
                                    .instrument(iteration_span.clone())
                                    .await
                                }
                                Err(observation) => Ok(ToolOutput::error(observation)).into(),
                            };
                            let elapsed = start.elapsed();

                            if exec_result.result.is_err() {
                                subagent_had_errors = true;
                            }

                            // Subagent does not surface attachments to
                            // the parent — pass scratch vectors.
                            let mut scratch_attachments = Vec::new();
                            let mut scratch_attachment_ids = Vec::new();

                            // Create a child event sink that wraps events in SubagentEvent.
                            let (child_event_sink, forwarder) = parent_event_sink
                                .as_ref()
                                .map(|parent| forward_to_parent(parent, &spawn.agent_id))
                                .unzip();

                            self.finalize_tool_result(
                                &name,
                                Some(&params),
                                exec_result,
                                elapsed,
                                &mut otel_span,
                                &mut history,
                                &conv_store,
                                conversation_id,
                                turn_index,
                                &mut scratch_attachments,
                                &mut scratch_attachment_ids,
                                &mut subagent_active_skill,
                                child_event_sink.as_ref(),
                                tool_call_id.as_deref(),
                                None,
                            )
                            .await;
                            // The result goes out before the next step's text.
                            drop(child_event_sink);
                            if let Some(forwarder) = forwarder {
                                forwarder.await.ok();
                            }

                            subagent_tool_count += 1;
                        }
                    }

                    // ── Thinking ──────────────────────────────────────────────
                    LlmResponse::Thinking(text, _meta) => {
                        debug!(
                            iteration,
                            agent_id = %spawn.agent_id,
                            "Subagent emitted thinking step"
                        );
                        // Persist to DB so thinking is preserved for trace
                        // inspection, matching the behavior of the other two
                        // turn variants.
                        let thinking_msg = {
                            let mut m = Message::assistant(
                                conversation_id,
                                format!("<think>{text}</think>"),
                            );
                            m.turn = base_turn + iteration as i64 + 1;
                            m
                        };
                        if let Err(e) = conv_store.save_message(&thinking_msg).await {
                            warn!("Failed to persist subagent thinking step: {e}");
                        }
                        history.push(
                            ChatHistoryMessage::Text {
                                role: ChatRole::Assistant,
                                content: text,
                            },
                            Some(thinking_msg.id),
                        );
                    }
                }
            }

            // Reached iteration limit.
            crate::history::persist_error_recovery(&conv_store, conversation_id).await;
            self.metrics
                .record_error(&parent_agent_id, "max_iterations", "run_subagent");
            let msg = format!(
                "Subagent '{}' reached max iterations ({}) without a final answer",
                spawn.agent_id, self.max_iterations
            );
            let _ = agent_store
                .complete(
                    &spawn.agent_id,
                    assistant_storage::AgentStatus::Failed,
                    Some(&msg),
                )
                .await;
            let span = agent_cx.span();
            span.set_attribute(KeyValue::new("agent.status", "failed"));
            span.set_attribute(KeyValue::new(
                "agent.iterations",
                self.max_iterations as i64,
            ));
            span.end();
            AgentReport {
                status: AgentReportStatus::Failed,
                content: msg,
                data: None,
            }
        };

        // Emit SubagentCompleted to the parent conversation's event sink.
        if let Some(ref sink) = parent_event_sink {
            let status_str = match report.status {
                AgentReportStatus::Completed => "ok",
                AgentReportStatus::Failed => "error",
                AgentReportStatus::Cancelled => "cancelled",
            };
            let summary = report.content.chars().take(120).collect::<String>();
            let _ = sink
                .send(OrchestratorEvent::SubagentCompleted {
                    agent_id: spawn.agent_id.clone(),
                    status: status_str.to_string(),
                    summary,
                })
                .await;
        }

        let event_payload = serde_json::json!({
            "agent_id": spawn.agent_id,
            "conversation_id": conversation_id,
            "status": format!("{:?}", report.status),
            "content": report.content.clone(),
            "data": report.data.clone(),
        });
        if let Err(e) = webhook_dispatch::dispatch_event(
            self.storage.as_ref(),
            &parent_agent_id,
            assistant_core::topic::AGENT_REPORT,
            event_payload,
        )
        .await
        {
            warn!(error = %e, "Failed to dispatch agent.report webhooks");
        }

        Ok(report)
    }

    /// Request cancellation of a running sub-agent.
    ///
    /// Triggers the [`CancellationToken`] associated with the agent so the
    /// subagent loop exits at the next check point.  Also marks the agent as
    /// cancelled in the lifecycle database.
    async fn cancel_agent(&self, agent_id: &str) -> Result<bool> {
        let token = self.agent_cancellations.read().await.get(agent_id).cloned();
        // The token of a run that is over is cancelled until it is removed.
        let Some(token) = token.filter(|token| !token.is_cancelled()) else {
            return Ok(false);
        };
        info!(agent_id, "Cancelling subagent");
        token.cancel();
        // The loop also records this, but not while it waits for the LLM.
        self.storage
            .agent_store()
            .cancel_running(agent_id, None, "Cancelled by the agent tool")
            .await?;
        Ok(true)
    }
}
