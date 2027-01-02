//! Context compaction — automatic history truncation when the context window
//! approaches its limit.
//!
//! When the LLM reports that `input_tokens` has crossed the soft threshold
//! (`context_window - reserve_floor - soft_threshold`), the orchestrator
//! calls [`maybe_compact`] which:
//!
//! 1. Asks the LLM to produce a short summary of the conversation so far.
//! 2. Replaces the in-memory `history` with a single summary turn followed
//!    by the `keep_recent_turns` most recent turns.
//! 3. Records the summary, keyed by the last message it covers, so compaction
//!    survives turn boundaries. Stored messages are never deleted.
//!
//! If the old-turns transcript is larger than [`MAX_REQUEST_BYTES`], the history is
//! summarised in chunks before being merged into a final summary, preventing
//! the summary request itself from overflowing the context window.
//!
//! This mirrors OpenClaw's `contextWindow - reserveFloor(20k) - softThreshold(4k)`
//! trigger logic.

use std::sync::Arc;

use assistant_core::text::estimated_tokens;
use assistant_core::types::features::CompactionConfig;
use assistant_core::{
    ChatHistoryMessage, ChatRole, ContentBlock, LlmProvider, LlmResponse, ToolCallItem,
};
use assistant_storage::ConversationSummaryStore;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::history::TurnHistory;

/// Maximum bytes of transcript to include in a single summarisation request.
/// Transcripts larger than this are summarised in chunks first.
const MAX_REQUEST_BYTES: usize = 12_000;

/// Returns `true` when the reported `input_tokens` has crossed the soft
/// compaction threshold defined by `cfg`.
pub fn should_compact(input_tokens: u64, cfg: &CompactionConfig) -> bool {
    if !cfg.enabled {
        return false;
    }
    let trigger = cfg
        .context_window_tokens
        .saturating_sub(cfg.reserve_floor_tokens)
        .saturating_sub(cfg.soft_threshold_tokens);
    input_tokens >= trigger
}

/// Estimate the number of tokens in `history` with [`estimated_tokens`].
/// This is used as a pre-call fallback when the provider has not
/// yet returned token metadata.
pub fn estimate_tokens(history: &[ChatHistoryMessage]) -> u64 {
    estimated_tokens(history.iter().map(message_estimated_chars).sum())
}

/// Estimate total input tokens including the system prompt and tool specs.
///
/// The basic `estimate_tokens` only counts history characters. The actual
/// request also includes the system prompt and tool definitions, which can
/// add tens of thousands of tokens. This function provides a more accurate
/// pre-call estimate.
pub fn estimate_total_tokens(
    system_prompt: &str,
    history: &[ChatHistoryMessage],
    tool_specs: &[assistant_core::ToolSpec],
) -> u64 {
    let history_chars: usize = history.iter().map(message_estimated_chars).sum();
    let system_chars = system_prompt.len();
    let tool_chars: usize = tool_specs
        .iter()
        .map(|t| t.name.len() + t.description.len() + t.params_schema.to_string().len())
        .sum();
    estimated_tokens(history_chars + system_chars + tool_chars)
}

/// Hard-truncate history by dropping the oldest messages when the estimated
/// token count exceeds the hard limit (`context_window - reserve_floor`).
///
/// Unlike soft compaction (which summarises old turns via an LLM call), this
/// is a synchronous, zero-cost safety net that prevents sending an
/// over-limit request. It drops whole messages from the front of the
/// history until the estimate fits.
///
/// Returns `true` if any messages were dropped.
pub(crate) fn hard_truncate(
    system_prompt: &str,
    history: &mut TurnHistory,
    tool_specs: &[assistant_core::ToolSpec],
    cfg: &CompactionConfig,
) -> bool {
    let hard_limit = cfg
        .context_window_tokens
        .saturating_sub(cfg.reserve_floor_tokens);

    if hard_limit == 0 {
        return false;
    }

    let initial_len = history.len();
    while history.len() > 1 {
        let estimated = estimate_total_tokens(system_prompt, history, tool_specs);
        if estimated < hard_limit {
            break;
        }
        // Drop the oldest message.
        history.remove(0);
    }

    let dropped = history.len() < initial_len;
    if dropped {
        let n = initial_len - history.len();
        warn!(
            dropped_messages = n,
            hard_limit, "Hard-truncated {n} oldest messages to fit within context window"
        );
    }
    dropped
}

/// Estimate character count for a message, including binary payload sizes for
/// image/document blocks that `message_text` would skip.
fn message_estimated_chars(msg: &ChatHistoryMessage) -> usize {
    match msg {
        ChatHistoryMessage::Text { content, .. } => content.len(),
        ChatHistoryMessage::MultimodalUser { content } => content
            .iter()
            .map(|b| match b {
                ContentBlock::Text(t) => t.len(),
                ContentBlock::Image { data, .. }
                | ContentBlock::Document { data, .. }
                | ContentBlock::Audio { data, .. } => data.len(),
            })
            .sum(),
        _ => message_text(msg).len(),
    }
}

/// Find the message index at which to split history so that the tail contains
/// at most `keep_turns` complete turns.
///
/// A "turn" begins at every user message (`Text { role: User }` or
/// `MultimodalUser`).  Because one turn can expand into many
/// `ChatHistoryMessage` entries (tool calls + results), splitting on raw
/// message count would silently prune far more context than configured.
fn find_split_for_turns(history: &[ChatHistoryMessage], keep_turns: usize) -> usize {
    if keep_turns == 0 {
        return history.len();
    }
    let mut turns_seen = 0usize;
    for (i, msg) in history.iter().enumerate().rev() {
        if is_user_turn_start(msg) {
            turns_seen += 1;
            if turns_seen == keep_turns {
                return i;
            }
        }
    }
    // Fewer turns in history than keep_turns — nothing to compact.
    history.len()
}

/// Returns `true` if `msg` marks the start of a new user turn.
fn is_user_turn_start(msg: &ChatHistoryMessage) -> bool {
    matches!(
        msg,
        ChatHistoryMessage::Text {
            role: ChatRole::User,
            ..
        } | ChatHistoryMessage::MultimodalUser { .. }
    )
}

/// Extract the most meaningful text representation of a history message for
/// use in a summarisation transcript.
fn message_text(msg: &ChatHistoryMessage) -> String {
    match msg {
        ChatHistoryMessage::Text { content, .. } => content.clone(),
        ChatHistoryMessage::MultimodalUser { content } => content
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Text(t) => Some(t.as_str()),
                ContentBlock::Image { .. }
                | ContentBlock::Document { .. }
                | ContentBlock::Audio { .. } => None,
            })
            .collect::<Vec<_>>()
            .join(" "),
        ChatHistoryMessage::AssistantToolCalls { items: calls, .. } => {
            let summaries: Vec<String> = calls
                .iter()
                .map(|c: &ToolCallItem| {
                    let args = serde_json::to_string(&c.params).unwrap_or_default();
                    format!("{}({})", c.name, args)
                })
                .collect();
            format!("[tool calls: {}]", summaries.join(", "))
        }
        ChatHistoryMessage::ToolResult { name, content } => {
            format!("[tool result for {name}]: {content}")
        }
    }
}

/// Format a slice of messages into a labelled transcript string.
fn build_transcript(messages: &[ChatHistoryMessage]) -> String {
    messages
        .iter()
        .enumerate()
        .map(|(i, msg)| {
            let role_label = match msg {
                ChatHistoryMessage::Text { role, .. } => match role {
                    ChatRole::User => "User",
                    ChatRole::Assistant => "Assistant",
                    ChatRole::System => "System",
                    ChatRole::Tool => "Tool",
                },
                ChatHistoryMessage::MultimodalUser { .. } => "User",
                ChatHistoryMessage::AssistantToolCalls { .. } => "Assistant",
                ChatHistoryMessage::ToolResult { .. } => "Tool",
            };
            format!("[Turn {i}] {role_label}: {}", message_text(msg))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Ask the LLM to summarise `transcript`.  Returns `None` on failure.
async fn summarise(llm: &Arc<dyn LlmProvider>, transcript: &str) -> Option<String> {
    let prompt = format!(
        "Summarise the following conversation history concisely, \
         preserving all important facts, decisions, and context. \
         Output only the summary, no preamble.\n\n{transcript}"
    );
    match llm
        .chat(
            "You are a helpful assistant that summarises conversations.",
            &[ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: prompt,
            }],
            &[],
        )
        .await
    {
        Ok(LlmResponse::FinalAnswer(text, _)) => Some(text),
        Ok(_) => {
            warn!("Compaction summary returned unexpected response variant");
            None
        }
        Err(e) => {
            warn!(error = %e, "Compaction summary LLM call failed");
            None
        }
    }
}

/// Summarise `messages` using chunked iterative summarisation when the
/// transcript exceeds [`MAX_REQUEST_BYTES`].
///
/// Returns `None` if every LLM call fails.
async fn summarise_messages(
    llm: &Arc<dyn LlmProvider>,
    messages: &[ChatHistoryMessage],
) -> Option<String> {
    let mut text = build_transcript(messages);

    while text.len() > MAX_REQUEST_BYTES {
        let mut summaries = Vec::new();
        for chunk in chunks(&text) {
            match summarise(llm, chunk).await {
                Some(summary) => summaries.push(summary),
                None => {
                    warn!("Chunk summarisation failed; truncating transcript instead");
                    return summarise(llm, most_recent(&text)).await;
                }
            }
        }
        let merged = summaries.join("\n\n---\n\n");
        // Summaries as long as their input would never fit in one request.
        text = if merged.len() < text.len() {
            merged
        } else {
            most_recent(&merged).to_string()
        };
    }

    summarise(llm, &text).await
}

/// Split `text` at character boundaries into pieces of at most
/// [`MAX_REQUEST_BYTES`].
fn chunks(mut text: &str) -> Vec<&str> {
    let mut chunks = Vec::new();
    while !text.is_empty() {
        let (chunk, rest) = text.split_at(text.floor_char_boundary(MAX_REQUEST_BYTES));
        chunks.push(chunk);
        text = rest;
    }
    chunks
}

/// The end of `text`, at most [`MAX_REQUEST_BYTES`] long.
fn most_recent(text: &str) -> &str {
    &text[text.ceil_char_boundary(text.len().saturating_sub(MAX_REQUEST_BYTES))..]
}

/// The assistant message that stands in for compacted messages.
pub(crate) fn summary_message(summary: &str) -> ChatHistoryMessage {
    ChatHistoryMessage::Text {
        role: ChatRole::Assistant,
        content: format!("[Conversation summary — earlier context compacted]\n\n{summary}"),
    }
}

/// Record `summary` as covering `conversation_id` through the message
/// `through`. Without a persisted row to name (the summarised range ends in a
/// summary or a synthetic repair) nothing is written. The stored messages are
/// never touched.
async fn persist_summary(
    summaries: &dyn ConversationSummaryStore,
    conversation_id: Uuid,
    through: Option<Uuid>,
    summary: &str,
) {
    let Some(through_message_id) = through else {
        warn!("Compaction split maps to no persisted message; summary not persisted");
        return;
    };
    if let Err(e) = summaries
        .insert(conversation_id, through_message_id, summary)
        .await
    {
        warn!(error = %e, "Failed to persist conversation summary; in-memory compaction still applies");
    }
}

/// Compact the conversation history in-place.
///
/// Produces a summary of the old turns via the LLM, then replaces the
/// `history` slice with:
///   `[summary turn, …keep_recent_turns most-recent turns]`
///
/// If `summaries` and a conversation id are provided, the summary is also
/// recorded through the last summarised message, so the next turn's history
/// builder applies it. No stored message is deleted or rewritten.
///
/// Returns `true` if compaction was performed, `false` if there was nothing
/// to compact or the summary request failed.
pub(crate) async fn maybe_compact(
    history: &mut TurnHistory,
    llm: &Arc<dyn LlmProvider>,
    cfg: &CompactionConfig,
    summaries: Option<(&dyn ConversationSummaryStore, Uuid)>,
) -> bool {
    let keep = cfg.keep_recent_turns;

    let split_at = find_split_for_turns(history, keep);

    if split_at == 0 || split_at >= history.len() {
        debug!("Skipping compaction: not enough turns to compact");
        return false;
    }

    let old_turns = &history[..split_at];

    info!(
        old_messages = split_at,
        keep_recent_turns = keep,
        "Compacting context window"
    );

    let summary = match summarise_messages(llm, old_turns).await {
        Some(s) => s,
        None => {
            warn!("All compaction summarisation attempts failed; skipping compaction");
            return false;
        }
    };

    // The summary runs through the last summarised row; read it before the
    // prefix is replaced.
    let through = history.row_id(split_at - 1);
    history.replace_prefix_with_summary(split_at, summary_message(&summary));

    info!(
        new_history_len = history.len(),
        "Context compaction complete"
    );

    // Record the summary so the next turn does not reload the full history.
    if let Some((store, conv_id)) = summaries {
        persist_summary(store, conv_id, through, &summary).await;
    }

    true
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use assistant_core::types::features::CompactionConfig;

    fn cfg(enabled: bool, window: u64, floor: u64, soft: u64, keep: usize) -> CompactionConfig {
        CompactionConfig {
            enabled,
            context_window_tokens: window,
            reserve_floor_tokens: floor,
            soft_threshold_tokens: soft,
            keep_recent_turns: keep,
        }
    }

    #[test]
    fn should_compact_once_the_window_minus_both_reserves_is_used() {
        // Triggers at 200_000 - 20_000 - 30_000 = 150_000 tokens.
        let config = cfg(true, 200_000, 20_000, 30_000, 10);
        assert!(!should_compact(149_999, &config), "below the trigger");
        assert!(should_compact(150_000, &config), "at the trigger");
        assert!(should_compact(175_000, &config), "above the trigger");

        let reserves_exceed_window = cfg(true, 1_000, 800, 500, 5);
        assert!(should_compact(0, &reserves_exceed_window), "trigger is 0");

        let disabled = cfg(false, 200_000, 20_000, 4_000, 10);
        assert!(!should_compact(190_000, &disabled), "disabled");
    }

    #[test]
    fn find_split_counts_turns_not_messages() {
        // 2 turns, each with a user msg + tool call + tool result + assistant reply
        let history = vec![
            // turn 1
            ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "q1".into(),
            },
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "t".into(),
                content: "r".into(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "a1".into(),
            },
            // turn 2
            ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "q2".into(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "a2".into(),
            },
        ];

        // keep 1 turn → split at the start of turn 2 (index 4)
        assert_eq!(find_split_for_turns(&history, 1), 4);
        // keep 2 turns → split at start of turn 1 (index 0) → nothing to compact
        assert_eq!(find_split_for_turns(&history, 2), 0);
    }

    #[test]
    fn message_text_extracts_multimodal() {
        let msg = ChatHistoryMessage::MultimodalUser {
            content: vec![
                ContentBlock::Text("hello".into()),
                ContentBlock::Image {
                    data: "base64data".into(),
                    media_type: "image/png".into(),
                },
                ContentBlock::Text(" world".into()),
            ],
        };
        assert_eq!(message_text(&msg), "hello  world");
    }

    #[test]
    fn message_text_tool_result_uses_content() {
        let msg = ChatHistoryMessage::ToolResult {
            name: "bash".into(),
            content: "exit code 0".into(),
        };
        assert!(message_text(&msg).contains("exit code 0"));
        assert!(message_text(&msg).contains("bash"));
    }

    #[test]
    fn estimate_tokens_rough() {
        let history = vec![ChatHistoryMessage::Text {
            role: ChatRole::User,
            content: "a".repeat(400),
        }];
        // 400 chars / 4 = 100 tokens
        assert_eq!(estimate_tokens(&history), 100);
    }

    /// Regression: a conversation with ~703k bytes of content (~175,780 estimated
    /// tokens) must trigger compaction with the default config.  The old default
    /// soft_threshold of 4,000 produced a trigger at 176,000 — just 220 tokens
    /// above the estimate — causing real conversations to silently exceed the
    /// context window.
    #[test]
    fn default_config_triggers_on_near_limit_conversation() {
        let default_cfg = CompactionConfig::default();

        // 703,122 bytes of content (matches the real stuck conversation on schorschvm).
        // estimate_tokens uses 4 chars/token → 703_122 / 4 = 175_780 tokens.
        let large_tool_output = "x".repeat(703_122);
        let history = vec![ChatHistoryMessage::ToolResult {
            name: "bash".into(),
            content: large_tool_output,
        }];

        let estimated = estimate_tokens(&history);
        assert!(
            should_compact(estimated, &default_cfg),
            "expected compaction to trigger for estimated={estimated} tokens with default config \
             (window={}, floor={}, soft={}), trigger={}",
            default_cfg.context_window_tokens,
            default_cfg.reserve_floor_tokens,
            default_cfg.soft_threshold_tokens,
            default_cfg
                .context_window_tokens
                .saturating_sub(default_cfg.reserve_floor_tokens)
                .saturating_sub(default_cfg.soft_threshold_tokens),
        );
    }

    #[test]
    fn estimate_total_tokens_includes_system_and_tools() {
        let history = vec![ChatHistoryMessage::Text {
            role: ChatRole::User,
            content: "a".repeat(400),
        }];
        let system_prompt = "b".repeat(200);
        let tools = vec![assistant_core::ToolSpec {
            name: "test-tool".into(),
            description: "A test tool".into(),
            params_schema: serde_json::json!({"type": "object"}),
            is_mutating: false,
            requires_confirmation: false,
            requires_rich_client: false,
            mcp_policy: None,
        }];

        let history_only = estimate_tokens(&history);
        let total = estimate_total_tokens(&system_prompt, &history, &tools);

        assert!(
            total > history_only,
            "total estimate ({total}) should be larger than history-only ({history_only})"
        );
    }

    #[test]
    fn hard_truncate_drops_messages_when_over_limit() {
        // Context window = 1000 tokens, reserve = 200 → hard limit = 800 tokens.
        // Each message is 400 chars = 100 estimated tokens.
        let c = cfg(true, 1_000, 200, 100, 2);
        let history: Vec<ChatHistoryMessage> = (0..10)
            .map(|i| ChatHistoryMessage::Text {
                role: if i % 2 == 0 {
                    ChatRole::User
                } else {
                    ChatRole::Assistant
                },
                content: "x".repeat(400),
            })
            .collect();

        // 10 messages × 100 tokens = 1000 tokens > 800 hard limit
        let mut history = TurnHistory::unmapped(history);
        let dropped = hard_truncate("", &mut history, &[], &c);
        assert!(dropped, "should have dropped messages");
        assert!(
            history.len() < 10,
            "should have fewer messages after truncation"
        );

        // The remaining history should fit within the hard limit.
        let remaining_estimate = estimate_total_tokens("", &history, &[]);
        assert!(
            remaining_estimate < 800,
            "remaining estimate ({remaining_estimate}) should be below hard limit (800)"
        );
    }

    #[test]
    fn hard_truncate_noop_when_under_limit() {
        let c = cfg(true, 200_000, 20_000, 30_000, 10);
        let history = vec![
            ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "hello".into(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "hi there".into(),
            },
        ];
        let original_len = history.len();
        let mut history = TurnHistory::unmapped(history);
        let dropped = hard_truncate("system prompt", &mut history, &[], &c);
        assert!(!dropped, "should not have dropped any messages");
        assert_eq!(history.len(), original_len);
    }

    #[test]
    fn hard_truncate_preserves_at_least_one_message() {
        // Even when a single message exceeds the limit, we keep at least 1.
        let c = cfg(true, 100, 50, 10, 1);
        let history = vec![ChatHistoryMessage::Text {
            role: ChatRole::User,
            content: "x".repeat(10_000),
        }];
        let mut history = TurnHistory::unmapped(history);
        hard_truncate("", &mut history, &[], &c);
        assert_eq!(history.len(), 1, "should keep at least one message");
    }

    // ── maybe_compact end-to-end with ScriptedLlmProvider ───────────────────

    use assistant_core::LlmResponse;
    use assistant_core::LlmResponseMeta;
    use assistant_core::types::conversation::Message;
    use assistant_llm_provider::scripted::ScriptedLlmProvider;
    use assistant_storage::{
        ConversationStore, InMemoryConversationStore, InMemoryConversationSummaryStore,
        InMemoryMessageFeedbackStore, MessageFeedbackRating, MessageFeedbackStore,
    };
    use uuid::Uuid;

    fn turn_history() -> Vec<ChatHistoryMessage> {
        // 3 user turns; keep_recent_turns=1 means turns 1 and 2 get compacted.
        vec![
            ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "What is the capital of France?".into(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "Paris.".into(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "And Germany?".into(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "Berlin.".into(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "Spain?".into(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "Madrid.".into(),
            },
        ]
    }

    #[tokio::test]
    async fn maybe_compact_replaces_old_turns_with_summary() {
        let llm: Arc<dyn LlmProvider> = Arc::new(ScriptedLlmProvider::new().with_canned_responses(
            vec![LlmResponse::FinalAnswer(
                "User asked about capitals of France and Germany; assistant answered Paris and Berlin.".into(),
                LlmResponseMeta::default(),
            )],
        ));
        let cfg = cfg(true, 200_000, 20_000, 30_000, 1);
        let history = turn_history();
        let initial_len = history.len();

        let mut history = TurnHistory::unmapped(history);
        let compacted = maybe_compact(&mut history, &llm, &cfg, None).await;
        assert!(compacted);
        assert!(history.len() < initial_len);
        // First message after compaction is the summary turn.
        let summary = match &history[0] {
            ChatHistoryMessage::Text { role, content } => {
                assert!(matches!(role, ChatRole::Assistant));
                content.clone()
            }
            _ => panic!("expected first message to be a Text turn"),
        };
        assert!(summary.contains("summary"));
        assert!(summary.contains("Paris"));
        // Last user message (Spain?) must still be present in the kept tail.
        let kept_user_content: Vec<_> = history
            .iter()
            .filter_map(|m| match m {
                ChatHistoryMessage::Text {
                    role: ChatRole::User,
                    content,
                } => Some(content.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(kept_user_content, vec!["Spain?"]);
    }

    #[tokio::test]
    async fn maybe_compact_skips_when_nothing_to_compact() {
        let llm: Arc<dyn LlmProvider> = Arc::new(ScriptedLlmProvider::new());
        // keep_recent_turns=10 ≫ available turns in history → split_at == 0 → noop.
        let cfg = cfg(true, 200_000, 20_000, 30_000, 10);
        let history = turn_history();
        let before = history.clone();
        let mut history = TurnHistory::unmapped(history);
        let compacted = maybe_compact(&mut history, &llm, &cfg, None).await;
        assert!(!compacted);
        assert_eq!(history.len(), before.len());
    }

    #[tokio::test]
    async fn maybe_compact_returns_false_when_summary_returns_unexpected_variant() {
        // The summariser only accepts FinalAnswer; any other variant is
        // treated as failure → `summarise` returns None → maybe_compact
        // short-circuits without touching the history layout.
        let llm: Arc<dyn LlmProvider> =
            Arc::new(ScriptedLlmProvider::new().with_canned_responses(vec![
                LlmResponse::Thinking("just reasoning".into(), LlmResponseMeta::default()),
            ]));
        let cfg = cfg(true, 200_000, 20_000, 30_000, 1);
        let history = turn_history();
        let before_len = history.len();
        let mut history = TurnHistory::unmapped(history);
        let compacted = maybe_compact(&mut history, &llm, &cfg, None).await;
        assert!(!compacted);
        assert_eq!(
            history.len(),
            before_len,
            "history must remain unchanged on failure"
        );
    }

    /// Six stored messages (u1 a1 u2 a2 u3 a3) saved to `conv_store`, plus the
    /// history built from them with each entry mapped to its row.
    async fn stored_history(
        conv_store: &InMemoryConversationStore,
    ) -> (Uuid, Vec<Uuid>, TurnHistory) {
        let conv = conv_store.create_conversation(None).await.unwrap();
        let mut history = TurnHistory::default();
        let mut ids = Vec::new();
        for (i, msg) in turn_history().into_iter().enumerate() {
            let (role, content) = match &msg {
                ChatHistoryMessage::Text { role, content } => (role.clone(), content.clone()),
                other => panic!("unexpected {other:?}"),
            };
            let stored = match role {
                ChatRole::User => Message::user(conv.id, content),
                _ => Message::assistant(conv.id, content),
            };
            let mut stored = stored;
            stored.turn = i as i64;
            conv_store.save_message(&stored).await.unwrap();
            history.push(msg, Some(stored.id));
            ids.push(stored.id);
        }
        (conv.id, ids, history)
    }

    #[tokio::test]
    async fn maybe_compact_keeps_every_message_and_records_a_summary() {
        let llm: Arc<dyn LlmProvider> =
            Arc::new(ScriptedLlmProvider::new().with_canned_responses(vec![
                LlmResponse::FinalAnswer("compacted summary".into(), LlmResponseMeta::default()),
            ]));
        let conv_store = InMemoryConversationStore::new();
        let summaries = InMemoryConversationSummaryStore::new();
        let cfg = cfg(true, 200_000, 20_000, 30_000, 1);
        let (conv_id, ids, mut history) = stored_history(&conv_store).await;

        let compacted = maybe_compact(&mut history, &llm, &cfg, Some((&summaries, conv_id))).await;
        assert!(compacted);

        let stored = conv_store.load_history(conv_id).await.unwrap();
        assert_eq!(
            stored.iter().map(|m| m.id).collect::<Vec<_>>(),
            ids,
            "compaction must not delete or rewrite any stored message"
        );
        // keep_recent_turns = 1 keeps "Spain?"/"Madrid." (ids[4], ids[5]), so the
        // summary runs through the last summarised row, ids[3].
        let summary = summaries
            .newest_on_path(conv_id, &ids)
            .await
            .unwrap()
            .expect("a summary row is recorded");
        assert_eq!(summary.through_message_id, ids[3]);
        assert_eq!(summary.content, "compacted summary");
    }

    /// A user's vote must outlive compaction: the visible feedback UI ships
    /// only because compaction no longer deletes and re-inserts messages, and
    /// the feedback table cascades from `messages`.
    #[tokio::test]
    async fn maybe_compact_keeps_feedback_on_a_surviving_message() {
        let llm: Arc<dyn LlmProvider> =
            Arc::new(ScriptedLlmProvider::new().with_canned_responses(vec![
                LlmResponse::FinalAnswer("compacted summary".into(), LlmResponseMeta::default()),
            ]));
        let conv_store = InMemoryConversationStore::new();
        let summaries = InMemoryConversationSummaryStore::new();
        let feedback = InMemoryMessageFeedbackStore::new();
        let cfg = cfg(true, 200_000, 20_000, 30_000, 1);
        let (conv_id, ids, mut history) = stored_history(&conv_store).await;

        // ids[1] is in the prefix the summary replaces in the context window.
        feedback
            .set(
                conv_id,
                ids[1],
                "user-1",
                MessageFeedbackRating::Positive,
                Some("clear"),
            )
            .await
            .unwrap();

        assert!(
            maybe_compact(&mut history, &llm, &cfg, Some((&summaries, conv_id))).await,
            "the history is compacted for the next turn"
        );

        let stored_ids: Vec<_> = conv_store
            .load_history(conv_id)
            .await
            .unwrap()
            .iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(
            stored_ids, ids,
            "compaction must not delete or rewrite stored messages"
        );
        let row = feedback
            .get(ids[1], "user-1")
            .await
            .unwrap()
            .expect("the vote survives compaction on the same message id");
        assert_eq!(row.message_id, ids[1]);
        assert_eq!(row.rating, MessageFeedbackRating::Positive);
        assert_eq!(row.comment.as_deref(), Some("clear"));
    }

    #[tokio::test]
    async fn maybe_compact_skips_persistence_when_the_split_maps_to_no_row() {
        let llm: Arc<dyn LlmProvider> =
            Arc::new(ScriptedLlmProvider::new().with_canned_responses(vec![
                LlmResponse::FinalAnswer("compacted summary".into(), LlmResponseMeta::default()),
            ]));
        let conv_store = InMemoryConversationStore::new();
        let summaries = InMemoryConversationSummaryStore::new();
        let cfg = cfg(true, 200_000, 20_000, 30_000, 1);
        let (conv_id, ids, stored) = stored_history(&conv_store).await;
        // The entry just before the split (index 3) has no persisted row.
        let mut history = TurnHistory::default();
        for (i, (msg, id)) in stored.messages().iter().zip(stored.row_ids()).enumerate() {
            history.push(msg.clone(), if i == 3 { None } else { id });
        }

        let compacted = maybe_compact(&mut history, &llm, &cfg, Some((&summaries, conv_id))).await;

        assert!(compacted, "the in-memory compaction still applies");
        assert_eq!(history.len(), 3, "summary plus the two kept messages");
        assert!(
            summaries
                .newest_on_path(conv_id, &ids)
                .await
                .unwrap()
                .is_none(),
            "no summary row is written without a resolvable split"
        );
    }

    /// History large enough to exceed `MAX_REQUEST_BYTES` (12k) forces
    /// `summarise_messages` into its chunked path: each chunk gets its own
    /// LLM call, then the merged result gets a final summarisation.
    #[tokio::test]
    async fn maybe_compact_uses_chunked_summarisation_for_large_history() {
        // Build a history whose transcript exceeds 12k chars. 5 turns of
        // ~3000 chars each + role labels easily clears the threshold.
        let big = "x".repeat(3000);
        let mut history: Vec<ChatHistoryMessage> = Vec::new();
        for i in 0..6 {
            history.push(ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: format!("Question {i}: {big}"),
            });
            history.push(ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: format!("Answer {i}: {big}"),
            });
        }
        // Add a final user turn so keep_recent_turns=1 has something to keep
        // and the older 6 turns remain to be summarised.
        history.push(ChatHistoryMessage::Text {
            role: ChatRole::User,
            content: "what's next?".into(),
        });

        // Queue enough chunk summaries + a final merge summary. The exact
        // number of chunks depends on transcript size; queue 10 generous
        // FinalAnswer responses — extras are ignored.
        let mut responses: Vec<LlmResponse> = Vec::new();
        for i in 0..10 {
            responses.push(LlmResponse::FinalAnswer(
                format!("chunk-{i} summary"),
                LlmResponseMeta::default(),
            ));
        }
        let scripted = Arc::new(ScriptedLlmProvider::new().with_canned_responses(responses));
        let llm: Arc<dyn LlmProvider> = scripted.clone();

        let cfg = cfg(true, 200_000, 20_000, 30_000, 1);
        let mut history = TurnHistory::unmapped(history);
        let compacted = maybe_compact(&mut history, &llm, &cfg, None).await;
        assert!(compacted);
        // First message is the summary turn; last preserves the "what's next?" prompt.
        let first = match &history[0] {
            ChatHistoryMessage::Text { content, .. } => content.clone(),
            _ => panic!("expected first message to be a Text turn"),
        };

        let prompts: Vec<String> = scripted
            .recorded_calls()
            .iter()
            .map(|call| format!("{:?}", call.history))
            .collect();
        let (merge, chunks) = prompts.split_last().unwrap();
        assert!(chunks.len() > 1, "a large history takes several calls");
        for i in 0..6 {
            assert!(
                chunks.iter().any(|p| p.contains(&format!("Question {i}"))),
                "question {i} is in a summarised chunk"
            );
        }
        for i in 0..chunks.len() {
            assert!(merge.contains(&format!("chunk-{i} summary")), "{merge}");
        }
        assert!(
            first.contains(&format!("chunk-{} summary", chunks.len())),
            "the history keeps the merged summary, got: {first}"
        );
    }

    fn summaries(texts: &[&str]) -> Vec<LlmResponse> {
        texts
            .iter()
            .map(|text| LlmResponse::FinalAnswer(text.to_string(), LlmResponseMeta::default()))
            .collect()
    }

    /// Summarises one user message of `content` with the scripted `responses`.
    /// Returns the summary and the transcript text of each request.
    async fn summarise_scripted(
        content: &str,
        responses: Vec<LlmResponse>,
    ) -> (Option<String>, Vec<String>) {
        let scripted = Arc::new(ScriptedLlmProvider::new().with_canned_responses(responses));
        let llm: Arc<dyn LlmProvider> = scripted.clone();
        let message = ChatHistoryMessage::Text {
            role: ChatRole::User,
            content: content.to_string(),
        };
        let summary = summarise_messages(&llm, &[message]).await;
        let requests = scripted
            .recorded_calls()
            .iter()
            .map(|call| match &call.history[0] {
                ChatHistoryMessage::Text { content, .. } => {
                    content.split_once("\n\n").unwrap().1.to_string()
                }
                other => panic!("expected a text prompt, got {other:?}"),
            })
            .collect();
        (summary, requests)
    }

    #[tokio::test]
    async fn chunks_cut_inside_a_character_keep_every_character() {
        for padding in ["", "a", "aa"] {
            let content = format!("{padding}{}", "€".repeat(6_000));

            let (summary, requests) =
                summarise_scripted(&content, summaries(&["one", "two", "all"])).await;

            assert_eq!(summary.as_deref(), Some("all"));
            assert_eq!(
                requests[..2].concat(),
                format!("[Turn 0] User: {content}"),
                "padding {padding:?}"
            );
            assert_eq!(requests[2], "one\n\n---\n\ntwo");
        }
    }

    #[tokio::test]
    async fn a_failed_chunk_falls_back_to_the_most_recent_text() {
        for padding in ["", "a", "aa"] {
            let content = format!("{}{padding}", "€".repeat(6_000));
            let mut responses = summaries(&["", "recent"]);
            responses[0] = LlmResponse::Thinking(String::new(), LlmResponseMeta::default());

            let (summary, requests) = summarise_scripted(&content, responses).await;

            assert_eq!(summary.as_deref(), Some("recent"), "padding {padding:?}");
            assert!(content.ends_with(&requests[1]));
            assert!(requests[1].len() > 11_900, "{}", requests[1].len());
        }
    }

    #[tokio::test]
    async fn chunk_summaries_too_long_for_one_request_are_summarised_again() {
        let long = "ü".repeat(4_000);

        let (summary, requests) = summarise_scripted(
            &"x".repeat(30_000),
            summaries(&[&long, &long, "last", "first half", "second half", "all"]),
        )
        .await;

        assert_eq!(summary.as_deref(), Some("all"));
        assert!(requests[4].ends_with("last"), "the newest summary is kept");
        assert_eq!(requests[5], "first half\n\n---\n\nsecond half");
    }

    #[tokio::test]
    async fn summaries_longer_than_their_input_still_end_in_one_request() {
        let long = "ü".repeat(20_000);

        let (summary, requests) =
            summarise_scripted(&"x".repeat(13_000), summaries(&[&long, &long, "all"])).await;

        assert_eq!(summary.as_deref(), Some("all"));
        assert_eq!(requests.len(), 3);
    }
}
