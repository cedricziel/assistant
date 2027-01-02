//! Tool dispatch and result finalization for the orchestrator.
//!
//! Contains the permission gate, tool execution through the global executor,
//! result recording (metrics, OTel, persistence), and tool-call history helpers.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use assistant_core::mcp_app::McpApp;
use assistant_core::{
    Attachment, Capabilities, ChatHistoryMessage, ChatRole, HostedTool, ProviderState,
    ToolCallItem, ToolSpec, identity::UserId, preview, types::conversation::ExecutionContext,
    types::conversation::Interface, types::conversation::Message, types::conversation::MessageRole,
};
use assistant_storage::AttachmentStore as _AttachmentStoreTrait;
use assistant_storage::conversations::ConversationStore;
use assistant_storage::{SkillExecution, SkillOutcome};
use assistant_tool_executor::ToolOverlay;
use opentelemetry::trace::{Span as _, SpanContext, TraceContextExt as _};
use opentelemetry::{Context as OtelContext, KeyValue};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, debug, info, warn};
use uuid::Uuid;

use super::gate::ToolGate;
use super::nested::{CallerLease, NestedReport, NestedTurn, TurnScripts, callable_names};
use super::surface_hook::{RENDER_SURFACE_TOOL, SurfaceCall};
use super::{DispatchOutcome, Orchestrator, OrchestratorEvent, value_to_params_map};
use crate::history::TurnHistory;
use crate::interaction::{ToolCallScope, check_script_call};
use crate::run_code::{self, RUN_CODE_TOOL};
use crate::run_shell::{self, RUN_SHELL_TOOL};
use crate::webhook_dispatch;

/// A registry tool call a loop is about to run.
pub(crate) struct ScopedCall<'a> {
    pub overlay: &'a ToolOverlay,
    pub name: &'a str,
    pub params: &'a serde_json::Value,
    pub ctx: &'a ExecutionContext,
    pub task_context: Option<&'a str>,
    pub event_sink: Option<&'a mpsc::Sender<OrchestratorEvent>>,
    pub tool_call_id: Option<&'a str>,
    pub scripts: &'a Arc<TurnScripts>,
    /// Cancels what runs the call.
    pub cancel: Option<&'a CancellationToken>,
    /// The call's span, which nested spans go under.
    pub span: SpanContext,
}

/// What running a registry tool left: its own result and its nested calls.
pub(crate) struct Executed {
    pub result: anyhow::Result<assistant_core::ToolOutput>,
    pub nested: NestedReport,
}

impl From<anyhow::Result<assistant_core::ToolOutput>> for Executed {
    fn from(result: anyhow::Result<assistant_core::ToolOutput>) -> Self {
        Self {
            result,
            nested: NestedReport::default(),
        }
    }
}

/// How long one outer call's result waits for the `tool.result` webhooks of its
/// nested calls: a delivery's own timeout, so no longer than for one direct
/// call and one endpoint.
const NESTED_WEBHOOK_WAIT: Duration = Duration::from_secs(10);

/// The payload of a `tool.result` webhook.
fn tool_result_event(
    conversation_id: Uuid,
    turn_index: i64,
    tool_name: &str,
    status: &str,
    observation: &str,
) -> serde_json::Value {
    serde_json::json!({
        "conversation_id": conversation_id,
        "turn": turn_index,
        "tool_name": tool_name,
        "status": status,
        "observation": observation,
    })
}

/// Call metadata persisted on a tool row next to the observation.
#[derive(Clone, Copy)]
pub(crate) struct ToolResultMeta<'a> {
    /// Provider-supplied id of the call this row answers.
    pub tool_call_id: Option<&'a str>,
    /// `ok`, `error` or `denied`.
    pub status: &'a str,
    /// Capped structured render data; client-only.
    pub data: Option<&'a serde_json::Value>,
    /// The MCP App the tool declared; client-only.
    pub app: Option<&'a McpApp>,
}

impl ToolResultMeta<'_> {
    /// Metadata for rows that carry neither an id nor data (`end_turn`).
    pub(crate) const fn ok() -> Self {
        Self {
            tool_call_id: None,
            status: "ok",
            data: None,
            app: None,
        }
    }
}

/// Result of [`Orchestrator::finalize_tool_result`].
///
/// Carries a flag indicating whether the tool execution failed, so the
/// caller can update the per-turn `had_errors` accumulator. The
/// observation string is recorded into history and persisted internally
/// by `finalize_tool_result`, so callers do not need it back.
pub(crate) struct FinalizedTool {
    pub had_error: bool,
}

impl Orchestrator {
    /// Whether a turn's client can render rich UI such as an A2UI surface.
    ///
    /// Only an interactive web turn at depth 0 can: `quick-message` and voice
    /// are `Interface::Web` but not interactive, a CLI turn is interactive but
    /// has no renderer, and subagents have no user attached.
    pub(crate) fn rich_client_turn(interface: &Interface, interactive: bool, depth: u32) -> bool {
        interactive && *interface == Interface::Web && depth == 0
    }

    /// Filter tool specs based on provider capabilities and the turn's client.
    ///
    /// Suppresses builtin tools when the provider offers an equivalent
    /// hosted tool (e.g. suppress `web-search` when the provider has
    /// native web search), and drops `requires_rich_client` tools unless
    /// `rich_client` is set (see [`Self::rich_client_turn`]).
    pub(crate) fn filter_tool_specs(
        specs: Vec<ToolSpec>,
        caps: &Capabilities,
        rich_client: bool,
    ) -> Vec<ToolSpec> {
        specs
            .into_iter()
            .filter(|spec| {
                (rich_client || !spec.requires_rich_client)
                    && !Self::tool_suppressed_by_caps(spec, caps)
            })
            .collect()
    }

    fn tool_suppressed_by_caps(spec: &ToolSpec, caps: &Capabilities) -> bool {
        if caps.hosted_tools.contains(&HostedTool::WebSearch) && spec.name == "web-search" {
            return true;
        }
        if caps.hosted_tools.contains(&HostedTool::WebFetch) && spec.name == "web-fetch" {
            return true;
        }
        false
    }

    /// Build a tool-call assistant message for persistence.
    pub(crate) fn make_tool_call_message(
        conversation_id: Uuid,
        turn: i64,
        items: &[ToolCallItem],
    ) -> Message {
        let mut m = Message::assistant(conversation_id, "");
        m.turn = turn;
        m.tool_calls_json = serde_json::to_string(items).ok();
        m
    }

    /// Build a tool-result message for persistence.
    pub(crate) fn make_tool_result_message(
        conversation_id: Uuid,
        turn: i64,
        tool_name: &str,
        observation: &str,
        meta: ToolResultMeta<'_>,
    ) -> Message {
        let mut m = Message::new(conversation_id, MessageRole::Tool, observation);
        m.turn = turn;
        m.skill_name = Some(tool_name.to_string());
        m.tool_call_id = meta.tool_call_id.map(str::to_string);
        m.tool_status = Some(meta.status.to_string());
        m.tool_data_json = meta.data.and_then(|data| serde_json::to_string(data).ok());
        m.tool_app_json = meta.app.and_then(|app| serde_json::to_string(app).ok());
        m
    }

    /// Record tool calls in the chat history and persist them to the database.
    ///
    /// This is the common pre-execution step shared by all turn variants
    /// (extension-tools, core, and subagent). Returns the id of the persisted
    /// tool-call message, which surfaces anchor to.
    pub(crate) async fn persist_tool_calls(
        history: &mut TurnHistory,
        conv_store: &dyn ConversationStore,
        conversation_id: Uuid,
        turn_index: i64,
        tool_call_items: &[ToolCallItem],
        provider_state: Option<&ProviderState>,
    ) -> Uuid {
        let mut tc_msg = Self::make_tool_call_message(conversation_id, turn_index, tool_call_items);
        tc_msg.provider_state_json = provider_state.and_then(|s| serde_json::to_string(s).ok());
        history.push(
            ChatHistoryMessage::AssistantToolCalls {
                items: tool_call_items.to_vec(),
                provider_state: provider_state.cloned(),
            },
            Some(tc_msg.id),
        );
        if let Err(e) = conv_store.save_message(&tc_msg).await {
            warn!("Failed to persist tool-call message: {e}");
        }
        tc_msg.id
    }

    /// Process a tool execution result: record metrics, set OTel span
    /// attributes, collect attachments, end the span, append to history,
    /// and persist the tool-result message to the database.
    ///
    /// Returns the observation string that was fed back to the LLM.
    /// Maximum length for the tool result string included in SSE events and
    /// API responses.  Keeps payloads small while still giving clients useful
    /// context.
    const TOOL_RESULT_DISPLAY_LIMIT: usize = 512;

    /// Maximum serialized size of the structured `data` carried on a
    /// `ToolResult` event. Larger payloads are dropped whole: cutting JSON
    /// generically would produce half-valid shapes.
    pub(crate) const TOOL_RESULT_DATA_LIMIT_BYTES: usize = 32 * 1024;

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn finalize_tool_result(
        &self,
        tool_name: &str,
        tool_arguments: Option<&serde_json::Value>,
        executed: impl Into<Executed>,
        elapsed: std::time::Duration,
        otel_span: &mut opentelemetry::global::BoxedSpan,
        history: &mut TurnHistory,
        conv_store: &dyn ConversationStore,
        conversation_id: Uuid,
        turn_index: i64,
        turn_attachments: &mut Vec<Attachment>,
        turn_attachment_ids: &mut Vec<Uuid>,
        active_skill: &mut Option<String>,
        event_sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        tool_call_id: Option<&str>,
        surface: Option<SurfaceCall<'_>>,
    ) -> FinalizedTool {
        let Executed {
            result: exec_result,
            mut nested,
        } = executed.into();
        let duration_ms = elapsed.as_millis() as i64;
        self.metrics
            .record_tool_call(&self.agent_id, tool_name, elapsed);

        // `render-surface` output is consumed here, before the voice, data and
        // observation handling below can see it.
        let mut exec_result = match exec_result {
            Ok(output) if tool_name == RENDER_SURFACE_TOOL => Ok(self
                .surface_hook(output, surface, conversation_id, event_sink, tool_call_id)
                .await),
            other => other,
        };

        let mut tool_status = "ok";

        // Calls made while a skill is active count as executions of it; the
        // `skill` call that activates a skill does not.
        let skill_in_use = active_skill.clone();
        let failure = match &exec_result {
            Ok(output) if output.success => None,
            Ok(output) => Some(output.content.clone()),
            Err(err) => Some(err.to_string()),
        };

        // Taken out of the output, so clients do not show it as a result.
        if tool_name == "skill"
            && let Ok(output) = &mut exec_result
            && let Some(data) = output.data.take()
            && let Some(name) = data.get("loaded_skill").and_then(|v| v.as_str())
        {
            *active_skill = Some(name.to_string());
        }

        // For the voice-response tool we need to extract the audio_id before
        // consuming the output below.
        let voice_audio_id: Option<String> = if tool_name == "voice-response" {
            if let Ok(ref output) = exec_result {
                output
                    .data
                    .as_ref()
                    .and_then(|d| d.get("audio_id"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            } else {
                None
            }
        } else {
            None
        };

        // Kept whether or not the outer tool succeeds.
        self.keep_attachments(
            std::mem::take(&mut nested.attachments),
            conversation_id,
            turn_attachments,
            turn_attachment_ids,
        )
        .await;

        let mut had_error = false;
        let mut data = None;
        let mut app = None;
        let observation = match exec_result {
            Ok(mut output) => {
                debug!(tool = %tool_name, duration_ms, "Tool execution completed");
                // Structured render data goes to the event only: take it before
                // anything else sees the output so it cannot leak into the LLM
                // history, the persisted observation or the webhook payload.
                if let Some(cost) = reported_cost(output.data.as_ref()) {
                    otel_span.set_attribute(KeyValue::new("assistant.llm.cost_usd", cost));
                }
                let mut raw = output.data.take();
                app = McpApp::take_from(&mut raw);
                data = Self::cap_tool_data(tool_name, raw);
                // A tool-level failure (`ToolOutput::error`, non-zero bash
                // exit) is an error even though the call itself returned `Ok`.
                if !output.success {
                    tool_status = "error";
                }
                otel_span.set_attribute(KeyValue::new("duration_ms", duration_ms));
                otel_span.set_attribute(KeyValue::new("tool_status", tool_status));
                otel_span.set_attribute(KeyValue::new("tool_observation", output.content.clone()));
                self.keep_attachments(
                    std::mem::take(&mut output.attachments),
                    conversation_id,
                    turn_attachments,
                    turn_attachment_ids,
                )
                .await;
                output.content.clone()
            }
            Err(err) => {
                warn!(tool = %tool_name, %err, "Tool execution failed");
                self.metrics
                    .record_error(&self.agent_id, "tool_error", tool_name);
                let msg = err.to_string();
                otel_span.set_attribute(KeyValue::new("duration_ms", duration_ms));
                otel_span.set_attribute(KeyValue::new("tool_status", "error"));
                otel_span.set_attribute(KeyValue::new("tool_error", msg.clone()));
                tool_status = "error";
                had_error = true;
                format!("Error executing '{tool_name}': {msg}")
            }
        };

        otel_span.end();

        let observation = match nested.notice() {
            Some(notice) => format!("{observation}\n{notice}"),
            None => observation,
        };
        data = nested.record_in(data, Self::TOOL_RESULT_DATA_LIMIT_BYTES);
        // A nested call that ran counts as a direct one does; a denied or
        // cancelled one leaves no more than a direct one would.
        let mut nested_events = Vec::new();
        for call in &nested.calls {
            if !matches!(call.status, "ok" | "error") {
                continue;
            }
            if let Some(skill_name) = skill_in_use.clone() {
                let failure = (call.status == "error").then(|| call.observation.clone());
                let duration_ms = call.duration.as_millis() as i64;
                self.record_skill_execution(
                    skill_name,
                    &call.tool,
                    conversation_id,
                    failure,
                    duration_ms,
                )
                .await;
            }
            nested_events.push(tool_result_event(
                conversation_id,
                turn_index,
                &call.tool,
                call.status,
                &call.observation,
            ));
        }
        // Together: one after the other, a slow endpoint would hold the turn
        // for its timeout once per call.
        webhook_dispatch::dispatch_batch(
            self.storage.clone(),
            self.agent_id.clone(),
            assistant_core::topic::TOOL_RESULT,
            nested_events,
            NESTED_WEBHOOK_WAIT,
        )
        .await;

        if let Some(skill_name) = skill_in_use {
            self.record_skill_execution(
                skill_name,
                tool_name,
                conversation_id,
                failure,
                duration_ms,
            )
            .await;
        }

        let tr_msg = Self::make_tool_result_message(
            conversation_id,
            turn_index,
            tool_name,
            &observation,
            ToolResultMeta {
                tool_call_id,
                status: tool_status,
                data: data.as_ref(),
                app: app.as_ref(),
            },
        );
        crate::history::append_tool_result(history, tool_name, &observation, Some(tr_msg.id));
        if let Err(e) = conv_store.save_message(&tr_msg).await {
            warn!("Failed to persist tool-result message: {e}");
        }

        self.send_tool_result_webhooks(
            conversation_id,
            turn_index,
            tool_name,
            tool_status,
            &observation,
        )
        .await;

        if let Some(sink) = event_sink {
            let truncated_result = if observation.len() > Self::TOOL_RESULT_DISPLAY_LIMIT {
                let cut = observation.floor_char_boundary(Self::TOOL_RESULT_DISPLAY_LIMIT);
                let mut s = observation[..cut].to_string();
                s.push('…');
                Some(s)
            } else {
                Some(observation.clone())
            };
            let _ = sink
                .send(OrchestratorEvent::ToolResult {
                    tool_name: tool_name.to_string(),
                    status: tool_status.to_string(),
                    arguments: tool_arguments.cloned(),
                    result: truncated_result,
                    tool_call_id: tool_call_id.map(|s| s.to_string()),
                    data,
                    app: app.map(Box::new),
                })
                .await;

            // For the voice-response tool, emit a dedicated AudioReady event
            // so voice-enabled clients can auto-play the synthesised audio
            // without waiting for the full turn to finish.
            if let Some(ref audio_id) = voice_audio_id {
                let _ = sink
                    .send(OrchestratorEvent::AudioReady {
                        audio_id: audio_id.clone(),
                    })
                    .await;
            }
        }

        // When an AudioStore is available, retrieve the synthesised audio
        // blob and append it to the turn attachments so that channel
        // adapters (Matrix, Slack, Signal, …) can deliver it as a file.
        if let Some(ref audio_id_str) = voice_audio_id
            && let Some(ref store) = self.audio_store
            && let Ok(id) = Uuid::parse_str(audio_id_str)
        {
            if let Some((data, mime_type)) = store.get(id).await {
                let ext = match mime_type.as_str() {
                    "audio/mpeg" | "audio/mp3" => "mp3",
                    "audio/ogg" => "ogg",
                    "audio/wav" | "audio/x-wav" => "wav",
                    "audio/webm" => "webm",
                    "audio/flac" => "flac",
                    "audio/aac" => "aac",
                    "audio/mp4" | "audio/m4a" => "m4a",
                    "audio/opus" => "opus",
                    _ => "audio",
                };
                turn_attachments.push(Attachment {
                    filename: format!("voice-response.{ext}"),
                    mime_type,
                    data,
                });
            } else {
                warn!(audio_id = %audio_id_str, "AudioStore entry expired or missing; skipping audio attachment");
            }
        }

        FinalizedTool { had_error }
    }

    /// Persist what a tool attached and hand it to the turn.
    async fn keep_attachments(
        &self,
        attachments: Vec<Attachment>,
        conversation_id: Uuid,
        turn_attachments: &mut Vec<Attachment>,
        turn_attachment_ids: &mut Vec<Uuid>,
    ) {
        let store = self.storage.attachment_store();
        for att in &attachments {
            let meta = assistant_core::AttachmentMeta {
                id: Uuid::new_v4(),
                message_id: None,
                conversation_id,
                agent_id: self.agent_id.clone(),
                filename: att.filename.clone(),
                mime_type: att.mime_type.clone(),
                size_bytes: att.data.len() as u64,
                created_at: self.clock.now(),
            };
            match store.store(&meta, &att.data).await {
                Ok(()) => {
                    debug!(
                        attachment_id = %meta.id,
                        filename = %meta.filename,
                        "Persisted outbound tool attachment"
                    );
                    turn_attachment_ids.push(meta.id);
                }
                Err(e) => {
                    warn!(
                        filename = %att.filename,
                        error = %e,
                        "Failed to persist tool attachment"
                    );
                }
            }
        }
        turn_attachments.extend(attachments);
    }

    async fn send_tool_result_webhooks(
        &self,
        conversation_id: Uuid,
        turn_index: i64,
        tool_name: &str,
        status: &str,
        observation: &str,
    ) {
        let payload =
            tool_result_event(conversation_id, turn_index, tool_name, status, observation);
        if let Err(e) = webhook_dispatch::dispatch_event(
            self.storage.as_ref(),
            &self.agent_id,
            assistant_core::topic::TOOL_RESULT,
            payload,
        )
        .await
        {
            warn!(tool = %tool_name, error = %e, "Failed to dispatch tool.result webhooks");
        }
    }

    /// Drop `data` whole when its serialized form exceeds
    /// [`Self::TOOL_RESULT_DATA_LIMIT_BYTES`].
    fn cap_tool_data(
        tool_name: &str,
        data: Option<serde_json::Value>,
    ) -> Option<serde_json::Value> {
        let value = data?;
        let size = value.to_string().len();
        if size > Self::TOOL_RESULT_DATA_LIMIT_BYTES {
            warn!(
                tool = %tool_name,
                size,
                limit = Self::TOOL_RESULT_DATA_LIMIT_BYTES,
                "Dropping tool result data over the size cap"
            );
            return None;
        }
        Some(value)
    }

    /// Append one tool call to the skill execution log.
    async fn record_skill_execution(
        &self,
        skill_name: String,
        tool_name: &str,
        conversation_id: Uuid,
        failure: Option<String>,
        duration_ms: i64,
    ) {
        let execution = SkillExecution {
            skill_name,
            agent_id: self.agent_id.clone(),
            conversation_id,
            tool_name: tool_name.to_string(),
            outcome: if failure.is_some() {
                SkillOutcome::Error
            } else {
                SkillOutcome::Success
            },
            error: failure,
            duration_ms,
            created_at: self.clock.now(),
        };
        if let Err(e) = self.skill_executions.record(&execution).await {
            warn!(skill = %execution.skill_name, error = %e, "Failed to record skill execution");
        }
    }

    /// Run the permission pipeline for one tool call; see
    /// [`ToolGate::authorize`](super::gate::ToolGate::authorize).
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn authorize_tool_call(
        &self,
        name: &str,
        params: &serde_json::Value,
        ctx: &ExecutionContext,
        requires_confirmation: bool,
        task_context: Option<&str>,
        event_sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        tool_call_id: Option<&str>,
    ) -> Result<(), String> {
        self.gate
            .authorize(
                name,
                params,
                ctx,
                requires_confirmation,
                task_context,
                event_sink,
                tool_call_id,
            )
            .await
    }

    /// The gate for one turn's calls, which knows the tools of that turn.
    fn gate_for(&self, overlay: &ToolOverlay) -> Arc<ToolGate> {
        if overlay.is_empty() {
            return self.gate.clone();
        }
        Arc::new(ToolGate {
            overlay: overlay.clone(),
            ..(*self.gate).clone()
        })
    }

    /// Tell the model, in the descriptions of `run-code` and `run-shell`,
    /// which tools their scripts of this turn can call: those the turn offers
    /// and allows, less what the rules refuse whatever the arguments.
    pub(crate) async fn describe_code_tools(
        &self,
        specs: &mut [ToolSpec],
        overlay: &ToolOverlay,
        offered: &HashSet<String>,
        allowed_tools: Option<&[String]>,
        user_id: Option<&UserId>,
        interactive: bool,
    ) {
        let runs_code = |name: &str| name == RUN_CODE_TOOL || name == RUN_SHELL_TOOL;
        if !specs.iter().any(|spec| runs_code(&spec.name)) {
            return;
        }
        let can_ask = interactive && self.gate.confirmation_callback.is_some();
        let saved = self.gate.policy.saved_rules(user_id).await;
        let mut listed: Vec<(bool, String)> =
            callable_names(&self.executor, overlay, allowed_tools, offered)
                .into_iter()
                .filter(|(_, name)| {
                    let confirms = self
                        .executor
                        .resolve(overlay, name)
                        .is_some_and(|h| h.requires_confirmation());
                    self.gate.policy.may_allow(name, &saved, confirms, can_ask)
                })
                .map(|(code_name, name)| (name.starts_with("mcp__"), code_name))
                .collect();
        // Built-in tools first: a long list is cut at its end.
        listed.sort();
        let names: Vec<&str> = listed.iter().map(|(_, name)| name.as_str()).collect();
        for spec in specs.iter_mut() {
            match spec.name.as_str() {
                RUN_CODE_TOOL => spec.description = run_code::description_for(&names),
                RUN_SHELL_TOOL => spec.description = run_shell::description_for(&names),
                _ => {}
            }
        }
    }

    /// The gate for the calls a running tool makes, such as a script's. A
    /// person is only asked about one that an approval can show in full.
    fn nested_gate(&self, overlay: &ToolOverlay) -> Arc<ToolGate> {
        Arc::new(ToolGate {
            screen: Some(check_script_call),
            ..(*self.gate_for(overlay)).clone()
        })
    }

    /// Run an authorised call through the executor, with the turn's events and
    /// a [`NestedToolCaller`](assistant_core::nested_tools::NestedToolCaller)
    /// in scope. Every loop that executes a registry tool goes through here, so
    /// that none inherits the scope of an outer call.
    pub(crate) async fn execute_in_scope(&self, call: ScopedCall<'_>) -> Executed {
        let ScopedCall {
            overlay,
            name,
            params,
            ctx,
            task_context,
            event_sink,
            tool_call_id,
            scripts,
            cancel,
            span,
        } = call;
        let turn = NestedTurn {
            gate: self.nested_gate(overlay),
            executor: self.executor.clone(),
            overlay: overlay.clone(),
            ctx: ctx.clone(),
            task_context: task_context.map(str::to_owned),
            event_sink: Mutex::new(event_sink.cloned()),
            tool_call_id: tool_call_id.map(str::to_owned),
            scripts: scripts.clone(),
            max_calls: self.code_max_tool_calls,
            metrics: self.metrics.clone(),
            metrics_agent_id: self.agent_id.clone(),
            span_cx: OtelContext::current().with_remote_span_context(span),
            log_span: Mutex::new(tracing::Span::current()),
        };
        let ended = cancel.map_or_else(CancellationToken::new, CancellationToken::child_token);
        let lease = CallerLease::new(turn, ended);
        let call = ToolCallScope {
            event_sink: event_sink.cloned(),
            tool_call_id: tool_call_id.map(str::to_owned),
            nested_tools: Some(lease.caller()),
        };
        let result = call
            .scope(
                self.executor
                    .execute_with(overlay, name, value_to_params_map(params), ctx),
            )
            .await;
        Executed {
            result,
            nested: lease.finish(),
        }
    }

    /// Dispatch a single tool call through the global executor, applying the
    /// permission gate.
    ///
    /// Runs the permission pipeline, records a denial
    /// in OTel/history/DB when refused, and otherwise executes and finalizes
    /// the result.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn dispatch_global_tool(
        &self,
        name: &str,
        params: &serde_json::Value,
        ctx: &ExecutionContext,
        otel_span: &mut opentelemetry::global::BoxedSpan,
        history: &mut TurnHistory,
        conv_store: &dyn ConversationStore,
        conversation_id: Uuid,
        turn_index: i64,
        turn_attachments: &mut Vec<Attachment>,
        turn_attachment_ids: &mut Vec<Uuid>,
        overlay: &ToolOverlay,
        active_skill: &mut Option<String>,
        instrument_span: &tracing::Span,
        event_sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        tool_call_id: Option<&str>,
        surface: Option<SurfaceCall<'_>>,
        scripts: &Arc<TurnScripts>,
    ) -> DispatchOutcome {
        let requires_confirm = self
            .executor
            .resolve(overlay, name)
            .is_some_and(|h| h.requires_confirmation());

        let authorization = self
            .gate_for(overlay)
            .authorize(
                name,
                params,
                ctx,
                requires_confirm,
                task_context(history),
                event_sink,
                tool_call_id,
            )
            .await;
        if let Err(observation) = authorization {
            info!(%observation);
            otel_span.set_attribute(KeyValue::new("tool_status", "denied"));
            otel_span.set_attribute(KeyValue::new("tool_error", observation.clone()));
            let tr_msg = Self::make_tool_result_message(
                conversation_id,
                turn_index,
                name,
                &observation,
                ToolResultMeta {
                    tool_call_id,
                    status: "denied",
                    data: None,
                    app: None,
                },
            );
            crate::history::append_tool_result(history, name, &observation, Some(tr_msg.id));
            if let Err(e) = conv_store
                .save_message(&tr_msg)
                .instrument(instrument_span.clone())
                .await
            {
                warn!("Failed to persist tool-result message: {e}");
            }
            otel_span.end();
            if let Some(sink) = event_sink {
                let _ = sink
                    .send(OrchestratorEvent::ToolResult {
                        tool_name: name.to_string(),
                        status: "denied".to_string(),
                        arguments: Some(params.clone()),
                        result: Some(observation.clone()),
                        tool_call_id: tool_call_id.map(|s| s.to_string()),
                        data: None,
                        app: None,
                    })
                    .await;
            }
            return DispatchOutcome::Denied;
        }

        if let Some(sink) = event_sink {
            let _ = sink
                .send(OrchestratorEvent::Status {
                    message: format!("Calling tool: {name}"),
                    tool_call_id: tool_call_id.map(|s| s.to_string()),
                })
                .await;
        }

        let start = std::time::Instant::now();
        let exec_result = self
            .execute_in_scope(ScopedCall {
                overlay,
                name,
                params,
                ctx,
                task_context: task_context(history),
                event_sink,
                tool_call_id,
                scripts,
                cancel: None,
                span: otel_span.span_context().clone(),
            })
            .instrument(instrument_span.clone())
            .await;
        let elapsed = start.elapsed();

        let result = self
            .finalize_tool_result(
                name,
                Some(params),
                exec_result,
                elapsed,
                otel_span,
                history,
                conv_store,
                conversation_id,
                turn_index,
                turn_attachments,
                turn_attachment_ids,
                active_skill,
                event_sink,
                tool_call_id,
                surface,
            )
            .await;

        DispatchOutcome::Executed {
            had_error: result.had_error,
        }
    }
}

/// The user's most recent message, truncated: the task the permission
/// pipeline weighs a tool call against.
pub(crate) fn task_context(history: &[ChatHistoryMessage]) -> Option<&str> {
    const MAX_CHARS: usize = 1_000;
    history.iter().rev().find_map(|m| match m {
        ChatHistoryMessage::Text {
            role: ChatRole::User,
            content,
        } => Some(preview(content, MAX_CHARS)),
        _ => None,
    })
}

/// The cost in US dollars a tool reported as `cost_usd` in its data, such as
/// `image-generate`'s generation cost.
fn reported_cost(data: Option<&serde_json::Value>) -> Option<f64> {
    data?.get("cost_usd")?.as_f64()
}

#[cfg(test)]
mod cost_tests {
    use serde_json::json;

    use super::reported_cost;

    #[test]
    fn reads_cost_usd_from_tool_data() {
        assert_eq!(
            reported_cost(Some(&json!({"images": 1, "cost_usd": 0.04}))),
            Some(0.04)
        );
        assert_eq!(reported_cost(Some(&json!({"cost_usd": null}))), None);
        assert_eq!(reported_cost(Some(&json!({"images": 1}))), None);
        assert_eq!(reported_cost(None), None);
    }
}
