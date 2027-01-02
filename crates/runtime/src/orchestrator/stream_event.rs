//! Structured events emitted by the orchestrator during a streaming turn.
//!
//! [`OrchestratorEvent`] is the richer replacement for raw `String` tokens.
//! Consumers receive the full semantic context of what the orchestrator is
//! doing — not just the text being produced — which enables UIs to render
//! live tool-call indicators, status messages, and completion badges.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::interaction::InteractionOutcome;

/// A single event emitted by the orchestrator during a streaming turn.
///
/// Events flow through the `mpsc::Sender<OrchestratorEvent>` handed to
/// [`Orchestrator::submit_streaming`]. The sender is released when the turn
/// result arrives, so callers drain their receiver until it closes.
///
/// The serde form (`{"type": "token", "data": "…"}`) is the wire format of the
/// run event relay (`turn.event`), so renaming a variant breaks a worker and a
/// streaming process of different versions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum OrchestratorEvent {
    /// An incremental text token produced by the LLM.
    Token(String),

    /// A human-readable status update while the turn is in progress.
    ///
    /// Examples: `"Calling tool: web-search"`, `"Processing results…"`.
    Status {
        /// Human-readable status message.
        message: String,
        /// Provider-assigned tool-call ID (e.g. Anthropic `tool_use_id`).
        /// `None` for status messages that are not tool-call related.
        tool_call_id: Option<String>,
    },

    /// A tool call completed (successfully or with an error).
    ToolResult {
        /// The name of the tool that was called.
        tool_name: String,
        /// `"ok"` on success, `"error"` or `"denied"` otherwise.
        status: String,
        /// The arguments passed to the tool (JSON object).
        arguments: Option<serde_json::Value>,
        /// The tool's output, truncated to a reasonable display length.
        result: Option<String>,
        /// Provider-assigned tool-call ID (e.g. Anthropic `tool_use_id`).
        /// `None` for providers that do not use IDs (Ollama).
        tool_call_id: Option<String>,
        /// Structured render data from `ToolOutput.data`, capped at
        /// `TOOL_RESULT_DATA_LIMIT_BYTES` (32 KiB) in the orchestrator.
        /// `None` when the tool produced none, the data was over the cap, or
        /// the call was denied. Never reaches the LLM, webhooks or adapters.
        data: Option<serde_json::Value>,
        /// The MCP App the tool declared, taken out of `ToolOutput.data`
        /// before the cap. Client-only, like `data`.
        app: Option<Box<assistant_core::mcp_app::McpApp>>,
    },

    /// A skill run completed (success or failure).
    ///
    /// Emitted after a skill tool invocation finishes so that notification
    /// handlers can fire a "Skill complete" push without needing to know
    /// which tool names map to skills.
    SkillComplete {
        /// The skill name (matches the skill's `name` field).
        skill_name: String,
        /// Whether the skill succeeded (`true`) or failed (`false`).
        success: bool,
        /// Short human-readable description of the outcome (first 120 chars).
        summary: String,
    },

    /// The orchestrator encountered a critical error that prevented it from
    /// producing a response (e.g. LLM timeout, safety gate block).
    AgentError {
        /// Human-readable description of the error.
        message: String,
    },

    /// Internal reasoning / chain-of-thought produced by the LLM.
    ///
    /// Streamed to the client so UIs can render an expandable "Thinking…"
    /// section in the message timeline.
    Thinking(String),

    /// A subagent process was started.
    SubagentStarted {
        /// Identifier of the spawned subagent.
        agent_id: String,
        /// The task description given to the subagent.
        task: String,
    },

    /// A subagent process completed.
    SubagentCompleted {
        /// Identifier of the completed subagent.
        agent_id: String,
        /// `"ok"` on success, `"error"` on failure.
        status: String,
        /// Short summary of the subagent's result.
        summary: String,
    },

    /// An inner event produced by a running subagent.
    ///
    /// Wraps any orchestrator event produced during a subagent's tool loop so
    /// that consumers can render nested timelines (thinking, tool calls, tokens)
    /// scoped to the subagent.
    SubagentEvent {
        /// Identifier of the subagent that produced this event.
        agent_id: String,
        /// The inner event (token, thinking, tool result, etc.).
        inner: Box<OrchestratorEvent>,
    },

    /// A `voice-response` tool call produced synthesised audio that clients
    /// should auto-play.
    ///
    /// Emitted immediately after the tool result is finalised so that
    /// voice-enabled web clients can retrieve and play the audio without
    /// waiting for the full turn to complete.
    AudioReady {
        /// The UUID of the audio blob in the server's [`AudioStore`].
        /// Retrieve via `GET /api/audio/{audio_id}`.
        audio_id: String,
    },

    /// A generative-UI surface was created, or its status changed.
    ///
    /// Carries A2UI v1.0 messages untouched in `messages`. A status change
    /// (`active` to `submitted`) re-emits the event with an empty `messages`
    /// list. The CLI and A2A projectors render only `fallback_text`.
    SurfaceUpdate {
        /// UUID of the surface.
        surface_id: String,
        /// Provider-assigned tool-call ID, when the surface came from a tool call.
        tool_call_id: Option<String>,
        /// Id of the tool-call message the surface is anchored to.
        anchor_message_id: String,
        /// Index of the call within the anchor message.
        anchor_call_index: u32,
        /// Human-readable surface title.
        title: String,
        /// Plain-text rendering for clients that cannot render the surface.
        fallback_text: String,
        /// Surface status: `"active"` or `"submitted"`.
        status: String,
        /// A2UI v1.0 messages; empty for a status-only update.
        messages: Vec<serde_json::Value>,
    },

    /// The turn asked its owner a question and is now waiting for the answer
    /// (ADR-0017). `request` holds the kind-specific fields.
    InteractionRequested {
        interaction_id: String,
        kind: String,
        tool_call_id: Option<String>,
        created_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
        /// Whether the kind renders a card in the timeline.
        renders_card: bool,
        request: serde_json::Value,
    },

    /// An interaction ended: answered, cancelled or expired.
    InteractionResolved {
        interaction_id: String,
        kind: String,
        resolved_at: DateTime<Utc>,
        outcome: InteractionOutcome,
    },
}
