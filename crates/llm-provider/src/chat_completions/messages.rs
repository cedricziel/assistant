//! Chat Completions message conversion helpers.
//!
//! Converts [`ChatHistoryMessage`] slices into the `async-openai` Chat
//! Completions request format.  Shared by all OpenAI-compatible providers
//! (such as Moonshot).

use async_openai::types::chat::{
    ChatCompletionMessageToolCall, ChatCompletionMessageToolCalls,
    ChatCompletionRequestAssistantMessageArgs, ChatCompletionRequestMessage,
    ChatCompletionRequestSystemMessageArgs, ChatCompletionRequestToolMessageArgs,
    ChatCompletionRequestUserMessageArgs, FunctionCall,
};
use serde_json::{Value, json};
use tracing::warn;

use assistant_core::{ChatHistoryMessage, ChatRole, ContentBlock};

// ── async-openai typed messages ──────────────────────────────────────────────

/// Build `async-openai` Chat Completions messages from conversation history.
pub fn build_chat_messages(
    system_prompt: &str,
    history: &[ChatHistoryMessage],
) -> (Vec<ChatCompletionRequestMessage>, Vec<(String, String)>) {
    let mut messages: Vec<ChatCompletionRequestMessage> = Vec::with_capacity(history.len() + 1);
    let mut pending_ids: Vec<(String, String)> = Vec::new();

    if !system_prompt.is_empty()
        && let Ok(msg) = ChatCompletionRequestSystemMessageArgs::default()
            .content(system_prompt)
            .build()
    {
        messages.push(ChatCompletionRequestMessage::System(msg));
    }

    for entry in history {
        match entry {
            ChatHistoryMessage::Text { role, content } => match role {
                ChatRole::System => {
                    if let Ok(msg) = ChatCompletionRequestSystemMessageArgs::default()
                        .content(content.as_str())
                        .build()
                    {
                        messages.push(ChatCompletionRequestMessage::System(msg));
                    }
                }
                ChatRole::User => {
                    if let Ok(msg) = ChatCompletionRequestUserMessageArgs::default()
                        .content(content.as_str())
                        .build()
                    {
                        messages.push(ChatCompletionRequestMessage::User(msg));
                    }
                }
                ChatRole::Assistant => {
                    if let Ok(msg) = ChatCompletionRequestAssistantMessageArgs::default()
                        .content(content.as_str())
                        .build()
                    {
                        messages.push(ChatCompletionRequestMessage::Assistant(msg));
                    }
                }
                ChatRole::Tool => {
                    if let Ok(msg) = ChatCompletionRequestUserMessageArgs::default()
                        .content(content.as_str())
                        .build()
                    {
                        messages.push(ChatCompletionRequestMessage::User(msg));
                    }
                }
            },

            ChatHistoryMessage::MultimodalUser { content } => {
                let parts_json: Vec<Value> = content
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlock::Text(text) => Some(json!({"type": "text", "text": text})),
                        ContentBlock::Image { media_type, data } => {
                            let data_uri = format!("data:{media_type};base64,{data}");
                            Some(json!({
                                "type": "image_url",
                                "image_url": { "url": data_uri }
                            }))
                        }
                        ContentBlock::Document { .. } | ContentBlock::Audio { .. } => None,
                    })
                    .collect();

                let msg_json = json!({"role": "user", "content": parts_json});
                match serde_json::from_value::<ChatCompletionRequestMessage>(msg_json) {
                    Ok(msg) => messages.push(msg),
                    Err(e) => {
                        warn!(
                            error = %e,
                            "Failed to deserialize multimodal message; falling back to text-only"
                        );
                        let text: String = content
                            .iter()
                            .filter_map(|b| match b {
                                ContentBlock::Text(t) => Some(t.as_str()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        if let Ok(msg) = ChatCompletionRequestUserMessageArgs::default()
                            .content(text.as_str())
                            .build()
                        {
                            messages.push(ChatCompletionRequestMessage::User(msg));
                        }
                    }
                }
            }

            ChatHistoryMessage::AssistantToolCalls { items: calls, .. } => {
                let tc_enums: Vec<ChatCompletionMessageToolCalls> = calls
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let id = c.id.clone().unwrap_or_else(|| format!("call_{i}"));
                        pending_ids.push((c.name.clone(), id.clone()));
                        let (name, arguments) = c.written_call();
                        ChatCompletionMessageToolCalls::Function(ChatCompletionMessageToolCall {
                            id,
                            function: FunctionCall {
                                name: name.to_owned(),
                                arguments: serde_json::to_string(&arguments)
                                    .unwrap_or_else(|_| "{}".to_string()),
                            },
                        })
                    })
                    .collect();

                if let Ok(msg) = ChatCompletionRequestAssistantMessageArgs::default()
                    .tool_calls(tc_enums)
                    .build()
                {
                    messages.push(ChatCompletionRequestMessage::Assistant(msg));
                }
            }

            ChatHistoryMessage::ToolResult { name, content } => {
                let pos = pending_ids.iter().position(|(n, _)| n == name);
                let tool_call_id = if let Some(idx) = pos {
                    pending_ids.remove(idx).1
                } else {
                    warn!(tool = %name, "no pending tool-call ID for tool result, using fallback");
                    format!("call_unknown_{name}")
                };

                if let Ok(msg) = ChatCompletionRequestToolMessageArgs::default()
                    .tool_call_id(&tool_call_id)
                    .content(content.as_str())
                    .build()
                {
                    messages.push(ChatCompletionRequestMessage::Tool(msg));
                }
            }
        }
    }

    (messages, pending_ids)
}

// ── Raw JSON messages (for non-standard request paths) ───────────────────────

/// Build raw JSON messages from conversation history.
///
/// Used by providers that need to send non-standard request bodies (e.g.
/// Moonshot's `$web_search` with `builtin_function` tools).
pub fn build_raw_messages(system_prompt: &str, history: &[ChatHistoryMessage]) -> Vec<Value> {
    let mut messages: Vec<Value> = Vec::with_capacity(history.len() + 1);
    // (real name, call ID, name the model wrote) of calls without a result.
    let mut pending: Vec<(&str, String, &str)> = Vec::new();

    if !system_prompt.is_empty() {
        messages.push(json!({"role": "system", "content": system_prompt}));
    }

    for entry in history {
        match entry {
            ChatHistoryMessage::Text { role, content } => {
                let role_str = match role {
                    ChatRole::System => "system",
                    ChatRole::User => "user",
                    ChatRole::Assistant => "assistant",
                    ChatRole::Tool => "user",
                };
                messages.push(json!({"role": role_str, "content": content}));
            }

            ChatHistoryMessage::MultimodalUser { content } => {
                let parts: Vec<Value> = content
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlock::Text(text) => Some(json!({"type": "text", "text": text})),
                        ContentBlock::Image { media_type, data } => {
                            let data_uri = format!("data:{media_type};base64,{data}");
                            Some(json!({"type": "image_url", "image_url": {"url": data_uri}}))
                        }
                        ContentBlock::Document { .. } | ContentBlock::Audio { .. } => None,
                    })
                    .collect();
                messages.push(json!({"role": "user", "content": parts}));
            }

            ChatHistoryMessage::AssistantToolCalls { items: calls, .. } => {
                let tool_calls: Vec<Value> = calls
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let id = c.id.clone().unwrap_or_else(|| format!("call_{i}"));
                        let (name, arguments) = c.written_call();
                        pending.push((&c.name, id.clone(), name));
                        json!({
                            "id": id,
                            "type": "function",
                            "function": {
                                "name": name,
                                "arguments": serde_json::to_string(&arguments)
                                    .unwrap_or_else(|_| "{}".to_string()),
                            }
                        })
                    })
                    .collect();
                messages
                    .push(json!({"role": "assistant", "content": null, "tool_calls": tool_calls}));
            }

            ChatHistoryMessage::ToolResult { name, content } => {
                let pos = pending.iter().position(|(n, _, _)| n == name);
                let (tool_call_id, written) = if let Some(idx) = pos {
                    let (_, id, written) = pending.remove(idx);
                    (id, written)
                } else {
                    warn!(tool = %name, "no pending tool-call ID for tool result, using fallback");
                    (format!("call_unknown_{name}"), name.as_str())
                };
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": tool_call_id,
                    "name": written,
                    "content": content,
                }));
            }
        }
    }

    messages
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use assistant_core::ToolCallItem;

    // ── Typed message builder tests ──────────────────────────────────────

    /// The `(tool_call_id, content)` of each tool result in `messages`.
    fn tool_results(messages: &[ChatCompletionRequestMessage]) -> Vec<(String, String)> {
        let field = |message: &Value, key: &str| message[key].as_str().unwrap().to_string();
        messages
            .iter()
            .map(|message| serde_json::to_value(message).unwrap())
            .filter(|message| message["role"] == "tool")
            .map(|message| (field(&message, "tool_call_id"), field(&message, "content")))
            .collect()
    }

    fn result(id: &str, content: &str) -> (String, String) {
        (id.to_string(), content.to_string())
    }

    #[test]
    fn build_chat_messages_system_prompt() {
        let (msgs, _) = build_chat_messages("You are helpful.", &[]);
        assert_eq!(msgs.len(), 1);
    }

    #[test]
    fn build_chat_messages_text_exchange() {
        let history = vec![
            ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "hello".to_string(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "hi there".to_string(),
            },
        ];
        let (msgs, _) = build_chat_messages("sys", &history);
        assert_eq!(msgs.len(), 3);
    }

    #[test]
    fn build_chat_messages_tool_calls_and_results() {
        let history = vec![
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![ToolCallItem {
                    name: "my-tool".to_string(),
                    params: json!({"key": "val"}),
                    id: Some("call_123".to_string()),
                    via: None,
                }],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "my-tool".to_string(),
                content: "result".to_string(),
            },
        ];
        let (msgs, pending) = build_chat_messages("", &history);
        assert_eq!(msgs.len(), 2);
        assert!(pending.is_empty());
    }

    #[test]
    fn build_chat_messages_multi_turn_tool_calls() {
        let history = vec![
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![ToolCallItem {
                    name: "tool-a".to_string(),
                    params: json!({}),
                    id: Some("call_r1".to_string()),
                    via: None,
                }],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "tool-a".to_string(),
                content: "result-a".to_string(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "thinking...".to_string(),
            },
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![ToolCallItem {
                    name: "tool-b".to_string(),
                    params: json!({}),
                    id: Some("call_r2".to_string()),
                    via: None,
                }],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "tool-b".to_string(),
                content: "result-b".to_string(),
            },
        ];
        let (msgs, pending) = build_chat_messages("sys", &history);
        assert_eq!(msgs.len(), 6);
        assert!(pending.is_empty(), "all tool results should be consumed");
        assert_eq!(
            tool_results(&msgs),
            [result("call_r1", "result-a"), result("call_r2", "result-b")]
        );
    }

    #[test]
    fn build_chat_messages_late_tool_result_preserves_id() {
        let history = vec![
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![
                    ToolCallItem {
                        name: "tool-a".to_string(),
                        params: json!({}),
                        id: Some("call_a".to_string()),
                        via: None,
                    },
                    ToolCallItem {
                        name: "tool-b".to_string(),
                        params: json!({}),
                        id: Some("call_b".to_string()),
                        via: None,
                    },
                ],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "tool-a".to_string(),
                content: "result-a".to_string(),
            },
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![ToolCallItem {
                    name: "tool-c".to_string(),
                    params: json!({}),
                    id: Some("call_c".to_string()),
                    via: None,
                }],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "tool-b".to_string(),
                content: "result-b".to_string(),
            },
            ChatHistoryMessage::ToolResult {
                name: "tool-c".to_string(),
                content: "result-c".to_string(),
            },
        ];
        let (msgs, pending) = build_chat_messages("", &history);
        assert_eq!(msgs.len(), 5);
        assert!(pending.is_empty(), "all tool results should be consumed");
        assert_eq!(
            tool_results(&msgs),
            [
                result("call_a", "result-a"),
                result("call_b", "result-b"),
                result("call_c", "result-c"),
            ]
        );
    }

    // ── Raw message builder tests ────────────────────────────────────────

    #[test]
    fn build_raw_messages_system_prompt() {
        let msgs = build_raw_messages("You are helpful.", &[]);
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["role"], "system");
    }

    #[test]
    fn build_raw_messages_text_exchange() {
        let history = vec![
            ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "hello".to_string(),
            },
            ChatHistoryMessage::Text {
                role: ChatRole::Assistant,
                content: "hi there".to_string(),
            },
        ];
        let msgs = build_raw_messages("sys", &history);
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[2]["role"], "assistant");
    }

    #[test]
    fn build_raw_messages_tool_calls_and_results() {
        let history = vec![
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![ToolCallItem {
                    name: "my-tool".to_string(),
                    params: json!({"key": "val"}),
                    id: Some("call_123".to_string()),
                    via: None,
                }],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "my-tool".to_string(),
                content: "result".to_string(),
            },
        ];
        let msgs = build_raw_messages("", &history);
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[1]["tool_call_id"], "call_123");
    }

    #[test]
    fn build_raw_messages_late_tool_result_preserves_id() {
        let history = vec![
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![
                    ToolCallItem {
                        name: "tool-a".to_string(),
                        params: json!({}),
                        id: Some("call_a".to_string()),
                        via: None,
                    },
                    ToolCallItem {
                        name: "tool-b".to_string(),
                        params: json!({}),
                        id: Some("call_b".to_string()),
                        via: None,
                    },
                ],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "tool-a".to_string(),
                content: "result-a".to_string(),
            },
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![ToolCallItem {
                    name: "tool-c".to_string(),
                    params: json!({}),
                    id: Some("call_c".to_string()),
                    via: None,
                }],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "tool-b".to_string(),
                content: "result-b".to_string(),
            },
            ChatHistoryMessage::ToolResult {
                name: "tool-c".to_string(),
                content: "result-c".to_string(),
            },
        ];
        let msgs = build_raw_messages("", &history);
        assert_eq!(msgs.len(), 5);
        assert_eq!(
            msgs[3]["tool_call_id"], "call_b",
            "tool-b must keep its original call ID"
        );
        assert_eq!(msgs[4]["tool_call_id"], "call_c");
    }

    // ── Raw message builder — uncovered branches ──────────────────────────

    use assistant_core::ContentBlock;

    #[test]
    fn build_raw_messages_multimodal_emits_image_url_parts() {
        let history = vec![ChatHistoryMessage::MultimodalUser {
            content: vec![
                ContentBlock::Text("look".into()),
                ContentBlock::Image {
                    media_type: "image/png".into(),
                    data: "iVBORw==".into(),
                },
            ],
        }];
        let msgs = build_raw_messages("", &history);
        assert_eq!(msgs.len(), 1);
        let parts = msgs[0]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["type"], "text");
        assert_eq!(parts[1]["type"], "image_url");
        // Data URL contains the base64 payload.
        assert!(
            parts[1]["image_url"]["url"]
                .as_str()
                .unwrap()
                .contains("iVBORw==")
        );
    }

    #[test]
    fn audio_blocks_are_dropped() {
        let history = vec![ChatHistoryMessage::MultimodalUser {
            content: vec![
                ContentBlock::Text("[Voice message]: hi".into()),
                ContentBlock::Audio {
                    media_type: "audio/ogg".into(),
                    data: "T2dnUw==".into(),
                },
            ],
        }];
        let raw = build_raw_messages("", &history);
        let parts = raw[0]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 1, "only the text: {parts:?}");
        assert_eq!(parts[0]["type"], "text");
        let (typed, _) = build_chat_messages("", &history);
        let typed = serde_json::to_string(&typed).unwrap();
        assert!(!typed.contains("T2dnUw=="), "{typed}");
        assert!(typed.contains("[Voice message]: hi"), "{typed}");
    }

    #[test]
    fn build_raw_messages_multimodal_drops_documents() {
        let history = vec![ChatHistoryMessage::MultimodalUser {
            content: vec![
                ContentBlock::Text("describe".into()),
                ContentBlock::Document {
                    media_type: "application/pdf".into(),
                    data: "JVBERi".into(),
                },
            ],
        }];
        let msgs = build_raw_messages("", &history);
        let parts = msgs[0]["content"].as_array().unwrap();
        // Document is filtered out — only the text block remains.
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0]["type"], "text");
    }

    #[test]
    fn build_raw_messages_assistant_tool_call_without_id_synthesises_one() {
        let history = vec![ChatHistoryMessage::AssistantToolCalls {
            items: vec![ToolCallItem {
                name: "shell".into(),
                params: json!({}),
                id: None,
                via: None,
            }],
            provider_state: None,
        }];
        let msgs = build_raw_messages("", &history);
        let calls = msgs[0]["tool_calls"].as_array().unwrap();
        let id = calls[0]["id"].as_str().unwrap();
        assert!(id.starts_with("call_"), "got: {id}");
    }

    #[test]
    fn build_raw_messages_tool_result_without_matching_call_uses_unknown_fallback() {
        let history = vec![ChatHistoryMessage::ToolResult {
            name: "ghost".into(),
            content: "unmatched".into(),
        }];
        let msgs = build_raw_messages("", &history);
        let id = msgs[0]["tool_call_id"].as_str().unwrap();
        assert!(id.contains("ghost"), "got: {id}");
    }

    // ── build_chat_messages — multimodal branch (uncovered) ───────────────

    #[test]
    fn build_chat_messages_multimodal_user_path() {
        let history = vec![ChatHistoryMessage::MultimodalUser {
            content: vec![
                ContentBlock::Text("hi".into()),
                ContentBlock::Image {
                    media_type: "image/jpeg".into(),
                    data: "/9j/4AAQ".into(),
                },
            ],
        }];
        let (msgs, _) = build_chat_messages("", &history);
        assert_eq!(msgs.len(), 1);
    }

    // ── Wrapped calls ─────────────────────────────────────────────────────

    /// A call made through `mcp-call`, then a direct call of the same tool.
    fn wrapped_and_direct() -> Vec<ChatHistoryMessage> {
        let item = |id: &str, via: Option<&str>| ToolCallItem {
            name: "mcp__gh__create_issue".into(),
            params: json!({"title": "Bug"}),
            id: Some(id.into()),
            via: via.map(str::to_owned),
        };
        let result = |content: &str| ChatHistoryMessage::ToolResult {
            name: "mcp__gh__create_issue".into(),
            content: content.into(),
        };
        vec![
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![item("c1", Some("mcp-call")), item("c2", None)],
                provider_state: None,
            },
            result("first"),
            result("second"),
        ]
    }

    const WRAPPED: &str = r#"{"name":"mcp__gh__create_issue","arguments":{"title":"Bug"}}"#;

    #[test]
    fn typed_messages_replay_a_wrapped_call_as_the_wrapper() {
        let (messages, pending) = build_chat_messages("", &wrapped_and_direct());

        let sent = serde_json::to_value(&messages).unwrap();
        let calls = &sent[0]["tool_calls"];
        assert_eq!(calls[0]["function"]["name"], "mcp-call");
        assert_eq!(calls[0]["function"]["arguments"], WRAPPED);
        assert_eq!(calls[1]["function"]["name"], "mcp__gh__create_issue");
        assert_eq!(calls[1]["function"]["arguments"], r#"{"title":"Bug"}"#);
        assert_eq!(
            tool_results(&messages),
            [
                ("c1".into(), "first".into()),
                ("c2".into(), "second".into())
            ]
        );
        assert!(pending.is_empty(), "{pending:?}");
    }

    #[test]
    fn raw_messages_replay_a_wrapped_call_and_name_its_result_after_the_wrapper() {
        let messages = build_raw_messages("", &wrapped_and_direct());

        let calls = &messages[0]["tool_calls"];
        assert_eq!(calls[0]["function"]["name"], "mcp-call");
        assert_eq!(calls[0]["function"]["arguments"], WRAPPED);
        assert_eq!(messages[1]["name"], "mcp-call");
        assert_eq!(messages[1]["tool_call_id"], "c1");
        assert_eq!(messages[2]["name"], "mcp__gh__create_issue");
        assert_eq!(messages[2]["tool_call_id"], "c2");
    }
}
