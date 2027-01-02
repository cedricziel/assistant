//! Shared LLM types used across the workspace.
//!
//! These types form the contract between the LLM provider implementations,
//! the orchestrator, and other consumers.  They live in `core` so that any
//! crate in the workspace can reference them without depending on a specific
//! provider crate.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

// ── Public types ──────────────────────────────────────────────────────────────

/// A single content block in a multimodal message.
///
/// Used by [`ChatHistoryMessage::MultimodalUser`] to carry a mix of text and
/// inline images.
#[derive(Debug, Clone)]
pub enum ContentBlock {
    /// A text segment.
    Text(String),
    /// A base64-encoded image.
    Image {
        /// MIME type, e.g. `"image/png"`, `"image/jpeg"`.
        media_type: String,
        /// Base64-encoded image data (no data-URI prefix).
        data: String,
    },
    /// A base64-encoded document (e.g. PDF).
    ///
    /// Providers with native document support (Anthropic) serialize this as a
    /// `"document"` content block.  Others should receive a text-extracted
    /// fallback via [`ContentBlock::Text`] instead — the orchestrator handles
    /// the conversion before reaching the provider.
    Document {
        /// MIME type, e.g. `"application/pdf"`.
        media_type: String,
        /// Base64-encoded document data.
        data: String,
    },
    /// A base64-encoded recording of the user's voice message. Sent only to
    /// providers that report [`ChatOptionsSupport::audio_input`], and only
    /// for the current turn; everywhere else the message's text stands in.
    ///
    /// [`ChatOptionsSupport::audio_input`]: crate::ChatOptionsSupport::audio_input
    Audio {
        /// MIME type, e.g. `"audio/ogg"`.
        media_type: String,
        /// Base64-encoded audio data.
        data: String,
    },
}

/// A single message in the chat history as tracked by the caller.
///
/// The enum reflects the structurally distinct message kinds in the
/// Ollama (and OpenAI-compatible) multi-turn tool-calling format:
///
/// * `Text` — a plain user, assistant, or system message.
/// * `MultimodalUser` — a user message with mixed text and image content.
/// * `AssistantToolCalls` — the assistant's decision to invoke one or more
///   tools.  Serialises to `{"role":"assistant","content":"","tool_calls":[…]}`.
///   Carries the provider's [`ProviderState`] for that turn, if any.
/// * `ToolResult` — the result returned for a single tool invocation.
///   Serialises to `{"role":"tool","name":"…","content":"…"}`. Its `name` is
///   the real tool's; a provider that sends a name replays
///   [`ToolCallItem::written_call`]'s.
#[derive(Debug, Clone)]
pub enum ChatHistoryMessage {
    /// A plain text message (user / assistant / system).
    Text { role: ChatRole, content: String },
    /// A user message with mixed text and image content blocks.
    ///
    /// Providers that do not support vision should extract only the
    /// [`ContentBlock::Text`] parts and discard images.
    MultimodalUser { content: Vec<ContentBlock> },
    /// The assistant requested one or more tool calls in a single turn.
    AssistantToolCalls {
        items: Vec<ToolCallItem>,
        provider_state: Option<ProviderState>,
    },
    /// The result of a single tool invocation.
    ToolResult { name: String, content: String },
}

/// Chat participant role.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatRole {
    System,
    User,
    Assistant,
    Tool,
}

/// A single tool call requested by the model.
///
/// `name` and `params` are those of the tool that runs, also when the model
/// called it through a wrapper tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallItem {
    pub name: String,
    pub params: serde_json::Value,
    /// Provider-assigned call ID (e.g. Anthropic `tool_use_id`).
    /// `None` for providers that do not use IDs (Ollama).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The wrapper tool the model called this one through, such as
    /// `mcp-call`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

impl ToolCallItem {
    /// The name and arguments the model wrote. Providers replay these in
    /// history; everything else uses the real tool's.
    pub fn written_call(&self) -> (&str, Cow<'_, serde_json::Value>) {
        match &self.via {
            Some(wrapper) => (
                wrapper,
                Cow::Owned(serde_json::json!({"name": self.name, "arguments": self.params})),
            ),
            None => (&self.name, Cow::Borrowed(&self.params)),
        }
    }

    /// The tool name and arguments inside a wrapper call's `arguments`, or
    /// `None` if they name no tool or its arguments are not an object.
    pub fn parse_wrapped_call(arguments: &serde_json::Value) -> Option<(&str, &serde_json::Value)> {
        let name = arguments.get("name")?.as_str().filter(|n| !n.is_empty())?;
        let inner = arguments.get("arguments").filter(|a| a.is_object())?;
        Some((name, inner))
    }
}

/// Provider-specific state that must travel with an assistant tool-call turn
/// and be sent back unchanged on later calls, such as OpenRouter's
/// `reasoning_details`. A provider only reads state whose `provider` matches
/// its own name, so switching providers never leaks it elsewhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderState {
    /// [`LlmProvider::provider_name`](crate::LlmProvider::provider_name) of the
    /// provider that produced it.
    pub provider: String,
    /// Model that produced it.
    pub model: String,
    pub data: serde_json::Value,
}

/// Metadata returned alongside the model's response.
///
/// Fields are best-effort: providers populate what they can, leaving the rest
/// as `None` / `0`.  The struct is intentionally cheap to clone.
/// What a [`GeneratedMedia`] item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Audio,
}

/// Media a model generated alongside its answer, such as an image or a
/// spoken reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedMedia {
    pub kind: MediaKind,
    pub mime: String,
    /// Shared on clone, so copies of the response metadata stay cheap.
    pub data: bytes::Bytes,
}

#[derive(Debug, Clone, Default)]
pub struct LlmResponseMeta {
    /// Model identifier echoed by the provider (e.g. `"qwen2.5:7b"`).
    pub model: Option<String>,
    /// Number of tokens in the prompt (input), including cached tokens.
    pub input_tokens: Option<u64>,
    /// Number of tokens in the completion (output), including reasoning tokens.
    pub output_tokens: Option<u64>,
    /// Input tokens served from the provider's prompt cache.
    pub cached_input_tokens: Option<u64>,
    /// Input tokens written to the provider's prompt cache.
    pub cache_write_input_tokens: Option<u64>,
    /// Output tokens spent on reasoning.
    pub reasoning_tokens: Option<u64>,
    /// Cost of the call in US dollars, when the provider reports it.
    pub cost_usd: Option<f64>,
    /// Provider-specific finish/stop reason (e.g. `"stop"`, `"tool_calls"`).
    pub finish_reason: Option<String>,
    /// Provider-assigned response/message ID.
    pub response_id: Option<String>,
    /// Images and audio generated with the answer.
    pub media: Vec<GeneratedMedia>,
}

/// How long one turn took, measured by the orchestrator.
///
/// Persisted per assistant message and delivered to clients so they can show
/// time to first token, total time and tokens per second.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnTiming {
    /// Turn start to the first visible answer token. `None` when the turn
    /// had no token sink.
    pub time_to_first_token_ms: Option<u64>,
    /// Turn start to just before the final answer is persisted.
    pub total_ms: u64,
    /// Output tokens summed over every LLM call. `None` if any call did not
    /// report a count.
    pub output_tokens: Option<u64>,
    /// Time spent generating tokens. `None` when `output_tokens` is `None`.
    pub decode_ms: Option<u64>,
}

/// Structured payload for a tool-call response from the LLM.
///
/// Carries the tool calls themselves, response metadata, and any thinking
/// that was produced alongside the tool calls (which would otherwise be
/// discarded by providers that treat response types as mutually exclusive).
#[derive(Debug, Clone)]
pub struct ToolCallResponse {
    /// The tool invocations requested by the model.
    pub items: Vec<ToolCallItem>,
    /// Response-level metadata (token counts, model, etc.).
    pub meta: LlmResponseMeta,
    /// Thinking/reasoning that preceded the tool calls.
    /// `None` if no thinking was produced, or if thinking was already
    /// streamed via `StreamChunk::Thinking` during the call.
    pub thinking: Option<String>,
    /// State to store with this turn and send back on later calls.
    pub provider_state: Option<ProviderState>,
}

/// The outcome of a single LLM chat invocation.
#[derive(Debug, Clone)]
pub enum LlmResponse {
    /// The model wants to call one or more tools.
    ToolCalls(ToolCallResponse),
    /// The model has a definitive answer for the user.
    FinalAnswer(String, LlmResponseMeta),
    /// The model emitted only a reasoning step (no action yet).
    Thinking(String, LlmResponseMeta),
}

impl LlmResponse {
    /// Access the response metadata regardless of variant.
    pub fn meta(&self) -> &LlmResponseMeta {
        match self {
            LlmResponse::ToolCalls(resp) => &resp.meta,
            LlmResponse::FinalAnswer(_, m) => m,
            LlmResponse::Thinking(_, m) => m,
        }
    }

    pub fn meta_mut(&mut self) -> &mut LlmResponseMeta {
        match self {
            LlmResponse::ToolCalls(resp) => &mut resp.meta,
            LlmResponse::FinalAnswer(_, m) => m,
            LlmResponse::Thinking(_, m) => m,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{GeneratedMedia, LlmResponseMeta, MediaKind, ToolCallItem};

    fn call(via: Option<&str>) -> ToolCallItem {
        ToolCallItem {
            name: "mcp__gh__create_issue".into(),
            params: json!({"title": "Bug", "body": "text"}),
            id: Some("c1".into()),
            via: via.map(str::to_owned),
        }
    }

    #[test]
    fn a_direct_call_is_stored_and_written_as_before() {
        let call = call(None);
        assert_eq!(
            serde_json::to_string(&call).unwrap(),
            r#"{"name":"mcp__gh__create_issue","params":{"title":"Bug","body":"text"},"id":"c1"}"#
        );
        let (name, arguments) = call.written_call();
        assert_eq!(name, "mcp__gh__create_issue");
        assert_eq!(*arguments, call.params);
    }

    #[test]
    fn a_stored_call_without_via_loads() {
        let call: ToolCallItem =
            serde_json::from_str(r#"{"name":"bash","params":{},"id":"c1"}"#).unwrap();
        assert_eq!(call.via, None);
    }

    #[test]
    fn via_survives_serialization() {
        let stored = serde_json::to_string(&call(Some("mcp-call"))).unwrap();
        let loaded: ToolCallItem = serde_json::from_str(&stored).unwrap();
        assert_eq!(loaded.via.as_deref(), Some("mcp-call"), "{stored}");
        assert_eq!(
            loaded.name, "mcp__gh__create_issue",
            "the real name is kept"
        );
    }

    #[test]
    fn a_wrapped_call_is_written_as_the_wrapper_and_parses_back() {
        let call = call(Some("mcp-call"));
        let (name, arguments) = call.written_call();
        assert_eq!(name, "mcp-call");
        assert_eq!(
            arguments.to_string(),
            r#"{"name":"mcp__gh__create_issue","arguments":{"title":"Bug","body":"text"}}"#
        );
        assert_eq!(
            ToolCallItem::parse_wrapped_call(&arguments),
            Some((call.name.as_str(), &call.params))
        );
    }

    #[test]
    fn a_malformed_wrapper_does_not_parse() {
        for malformed in [
            json!({"arguments": {}}),
            json!({"name": "", "arguments": {}}),
            json!({"name": 1, "arguments": {}}),
            json!({"name": "mcp__gh__create_issue"}),
            json!({"name": "mcp__gh__create_issue", "arguments": []}),
            json!({"name": "mcp__gh__create_issue", "arguments": "{}"}),
            json!({"name": "mcp__gh__create_issue", "arguments": null}),
            Value::Null,
        ] {
            assert_eq!(
                ToolCallItem::parse_wrapped_call(&malformed),
                None,
                "{malformed}"
            );
        }
    }

    #[test]
    fn generated_media_clones_share_their_bytes() {
        let meta = LlmResponseMeta {
            media: vec![GeneratedMedia {
                kind: MediaKind::Image,
                mime: "image/png".into(),
                data: bytes::Bytes::from(vec![0u8; 1024]),
            }],
            ..LlmResponseMeta::default()
        };
        let copy = meta.clone();
        assert_eq!(
            copy.media[0].data.as_ptr(),
            meta.media[0].data.as_ptr(),
            "the clone shares the buffer"
        );
    }
}
