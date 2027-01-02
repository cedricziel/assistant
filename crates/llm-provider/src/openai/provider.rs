//! `OpenAIProvider` — [`LlmProvider`] implementation backed by the OpenAI **Responses API**.
//!
//! Migrated from the Chat Completions API to gain native `web_search` tool
//! support on all modern models (gpt-5, gpt-4o, o4-mini, …) rather than being
//! restricted to the three `*-search-preview` models.
//!
//! Supports two authentication modes:
//! - **API key** — standard `OPENAI_API_KEY` bearer token.
//! - **OAuth PKCE** — Codex subscription via ChatGPT sign-in.

use std::sync::Arc;

use async_openai::Client;
use async_openai::config::OpenAIConfig as AsyncOpenAIConfig;
use async_openai::types::embeddings::CreateEmbeddingRequestArgs;
use async_openai::types::responses::{
    CreateResponse, CreateResponseArgs, EasyInputMessage, FunctionCallOutput,
    FunctionCallOutputItemParam, FunctionTool, FunctionToolCall, InputContent, InputItem,
    InputParam, InputTextContent, Item, MessageType, OutputItem, OutputMessage,
    OutputMessageContent, OutputStatus, Response, ResponseFormatJsonSchema, ResponseTextParam,
    Role, TextResponseFormatConfiguration, Tool, ToolChoiceFunction, ToolChoiceOptions,
    ToolChoiceParam, WebSearchApproximateLocation, WebSearchApproximateLocationType, WebSearchTool,
    WebSearchToolSearchContextSize,
};
use async_trait::async_trait;
use futures::StreamExt as _;
use serde_json::Value;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, warn};

use assistant_core::Secret;
use assistant_core::types::llm::LlmConfig;
use assistant_core::types::llm::OpenAIUserLocation;
use assistant_core::{
    Capabilities, ChatHistoryMessage, ChatOptions, ChatOptionsSupport, ChatRole, ContentBlock,
    HostedTool, LlmProvider, LlmResponse, LlmResponseMeta, ResponseFormat, StreamChunk,
    ToolCallItem, ToolCallResponse, ToolChoice, ToolSpec, ToolSupport,
};

use crate::http::build_reqwest_client;
use crate::retry::{RetryConfig, is_transient_error_message, with_retry};

use super::oauth::OAuthManager;

/// Embedding model used when `[llm] embedding_model` is unset.
pub const DEFAULT_EMBEDDING_MODEL: &str = "text-embedding-3-small";

// ── OpenAIProviderConfig ──────────────────────────────────────────────────────

/// Configuration for the OpenAI backend.
#[derive(Debug, Clone)]
pub struct OpenAIProviderConfig {
    /// Model ID, e.g. `"gpt-4o"`, `"gpt-4.1"`.
    pub model: String,
    /// Base URL (default: `"https://api.openai.com/v1"`).
    pub base_url: String,
    /// Request timeout in seconds.
    pub timeout_secs: u64,
    /// `max_output_tokens` sent in every request.
    pub max_tokens: u32,
    /// Embedding model for vector search.
    pub embedding_model: String,
    /// Hosted web-search config (Responses API `Tool::WebSearch`).
    pub web_search: Option<OpenAIWebSearchConfig>,
}

impl Default for OpenAIProviderConfig {
    fn default() -> Self {
        Self {
            model: "gpt-4o".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            timeout_secs: 120,
            max_tokens: 8192,
            embedding_model: DEFAULT_EMBEDDING_MODEL.to_string(),
            web_search: None,
        }
    }
}

/// Resolved web-search configuration for the OpenAI provider.
#[derive(Debug, Clone)]
pub struct OpenAIWebSearchConfig {
    pub search_context_size: Option<String>,
    pub user_location: Option<OpenAIUserLocation>,
}

// ── OpenAIProvider ────────────────────────────────────────────────────────────

/// [`LlmProvider`] backed by the OpenAI **Responses API**.
///
/// Uses `async-openai` for HTTP transport.  For OAuth mode the internal
/// `Client` is recreated whenever the access token is refreshed.
pub struct OpenAIProvider {
    /// Current async-openai client.  Held behind a lock so OAuth token
    /// refreshes can swap in a new client atomically.
    client: RwLock<Client<AsyncOpenAIConfig>>,
    config: OpenAIProviderConfig,
    /// OAuth manager — `None` for API-key mode.
    oauth: Option<Arc<OAuthManager>>,
}

impl OpenAIProvider {
    /// Build from explicit config + an initial API key or OAuth token.
    pub fn new(config: OpenAIProviderConfig, api_key: &str) -> anyhow::Result<Self> {
        let oai_cfg = AsyncOpenAIConfig::new()
            .with_api_key(api_key)
            .with_api_base(&config.base_url);
        let client = Client::with_config(oai_cfg)
            .with_http_client(build_reqwest_client(config.timeout_secs)?);

        Ok(Self {
            client: RwLock::new(client),
            config,
            oauth: None,
        })
    }

    /// Build from explicit config + OAuth manager.
    pub fn new_with_oauth(
        config: OpenAIProviderConfig,
        oauth: OAuthManager,
    ) -> anyhow::Result<Self> {
        // Use a placeholder key; `ensure_fresh_client` will swap in the real token.
        let oai_cfg = AsyncOpenAIConfig::new()
            .with_api_key("oauth-placeholder")
            .with_api_base(&config.base_url);
        let client = Client::with_config(oai_cfg)
            .with_http_client(build_reqwest_client(config.timeout_secs)?);

        Ok(Self {
            client: RwLock::new(client),
            config,
            oauth: Some(Arc::new(oauth)),
        })
    }

    /// Convenience constructor directly from [`LlmConfig`].
    pub fn from_llm_config(cfg: &LlmConfig) -> anyhow::Result<Self> {
        let base_url = normalise_base_url(&cfg.base_url);
        let max_tokens = cfg.openai.max_tokens.unwrap_or(8192);

        let web_search = if cfg.openai.web_search.enabled {
            Some(OpenAIWebSearchConfig {
                search_context_size: cfg.openai.web_search.search_context_size.clone(),
                user_location: cfg.openai.web_search.user_location.clone(),
            })
        } else {
            None
        };

        let provider_cfg = OpenAIProviderConfig {
            model: cfg.model.clone(),
            base_url,
            timeout_secs: cfg.timeout_secs,
            max_tokens,
            embedding_model: cfg
                .embedding_model
                .clone()
                .unwrap_or_else(|| DEFAULT_EMBEDDING_MODEL.to_string()),
            web_search,
        };

        match cfg.openai.auth_mode {
            assistant_core::types::llm::OpenAIAuthMode::ApiKey => {
                let api_key = cfg
                    .api_key
                    .clone()
                    .or_else(|| std::env::var("OPENAI_API_KEY").ok().map(Secret::from))
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "OpenAI API key not found. Set api_key in [llm] config or \
                             OPENAI_API_KEY environment variable."
                        )
                    })?;
                Self::new(provider_cfg, api_key.expose())
            }
            assistant_core::types::llm::OpenAIAuthMode::OAuth => {
                let client_id = cfg.openai.oauth_client_id.clone().unwrap_or_default();
                anyhow::ensure!(
                    !client_id.is_empty(),
                    "OAuth mode requires openai.oauth_client_id in config"
                );
                let oauth = OAuthManager::new(client_id)?;
                Self::new_with_oauth(provider_cfg, oauth)
            }
        }
    }

    // ── Token management ──────────────────────────────────────────────────

    /// Ensure the client holds a valid token.  No-op for API-key mode.
    async fn ensure_fresh_client(&self) -> anyhow::Result<()> {
        let Some(ref oauth) = self.oauth else {
            return Ok(());
        };

        let token = oauth.ensure_valid_token().await?;

        let oai_cfg = AsyncOpenAIConfig::new()
            .with_api_key(&token)
            .with_api_base(&self.config.base_url);
        *self.client.write().await = Client::with_config(oai_cfg)
            .with_http_client(build_reqwest_client(self.config.timeout_secs)?);

        Ok(())
    }

    // ── Responses API tools ───────────────────────────────────────────────

    /// Build the `tools` array for the Responses API request.
    ///
    /// Includes function tools for the assistant's builtin tools, plus
    /// `Tool::WebSearch` when web search is configured.
    fn build_tools(&self, tool_specs: &[ToolSpec]) -> Vec<Tool> {
        let mut tools: Vec<Tool> = tool_specs.iter().map(tool_spec_to_responses).collect();

        if let Some(ref ws) = self.config.web_search {
            tools.push(build_web_search_tool(ws));
        }

        tools
    }

    fn build_request(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
        options: &ChatOptions,
    ) -> anyhow::Result<CreateResponse> {
        let api_tools = self.build_tools(tools);

        let mut builder = CreateResponseArgs::default();
        builder
            .model(&self.config.model)
            .input(InputParam::Items(build_input_items(history)))
            .max_output_tokens(self.config.max_tokens)
            .store(false);

        if !system_prompt.is_empty() {
            builder.instructions(system_prompt);
        }
        if let ResponseFormat::JsonSchema {
            name,
            schema,
            strict,
        } = &options.response_format
        {
            builder.text(ResponseTextParam {
                format: TextResponseFormatConfiguration::JsonSchema(ResponseFormatJsonSchema {
                    description: None,
                    name: name.clone(),
                    schema: schema.clone(),
                    strict: Some(*strict),
                }),
                verbosity: None,
            });
        }
        if !api_tools.is_empty() {
            builder.tools(api_tools);
            if let Some(choice) = openai_tool_choice(&options.tool_choice) {
                builder.tool_choice(choice);
            }
            if let Some(parallel) = options.parallel_tool_calls {
                builder.parallel_tool_calls(parallel);
            }
        }

        builder
            .build()
            .map_err(|e| anyhow::anyhow!("Failed to build OpenAI Responses request: {e}"))
    }

    // ── Non-streaming chat ────────────────────────────────────────────────

    async fn chat_non_streaming(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
        options: &ChatOptions,
    ) -> anyhow::Result<LlmResponse> {
        self.ensure_fresh_client().await?;

        debug!(model = %self.config.model, tools = tools.len(), "Sending Responses API request to OpenAI");

        let request = self.build_request(system_prompt, history, tools, options)?;

        let retry_config = RetryConfig::default();
        let response = with_retry(
            &retry_config,
            "OpenAI",
            |e: &anyhow::Error| is_transient_error_message(&e.to_string()),
            || {
                let client = &self.client;
                let req = request.clone();
                async move {
                    let client = client.read().await;
                    client
                        .responses()
                        .create(req)
                        .await
                        .map_err(|e| anyhow::anyhow!("OpenAI Responses request failed: {e}"))
                }
            },
        )
        .await?;

        debug!("OpenAI Responses API response received");

        parse_response(response)
    }

    // ── SSE streaming chat ────────────────────────────────────────────────

    async fn chat_sse(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
        options: &ChatOptions,
        chunk_sink: Option<mpsc::Sender<StreamChunk>>,
    ) -> anyhow::Result<LlmResponse> {
        self.ensure_fresh_client().await?;

        debug!(model = %self.config.model, "Sending streaming Responses API request to OpenAI");

        let request = self.build_request(system_prompt, history, tools, options)?;

        let retry_config = RetryConfig::default();
        let mut stream = with_retry(
            &retry_config,
            "OpenAI",
            |e: &anyhow::Error| is_transient_error_message(&e.to_string()),
            || {
                let client = &self.client;
                let req = request.clone();
                async move {
                    let client = client.read().await;
                    client.responses().create_stream(req).await.map_err(|e| {
                        anyhow::anyhow!("OpenAI streaming Responses request failed: {e}")
                    })
                }
            },
        )
        .await?;

        // Accumulate text deltas and watch for the completed response.
        let mut text_buf = String::new();
        let mut completed_response: Option<Response> = None;

        while let Some(result) = stream.next().await {
            let event =
                result.map_err(|e| anyhow::anyhow!("OpenAI Responses stream error: {e}"))?;

            use async_openai::types::responses::ResponseStreamEvent;
            match event {
                ResponseStreamEvent::ResponseOutputTextDelta(delta) => {
                    text_buf.push_str(&delta.delta);
                    if let Some(ref sink) = chunk_sink {
                        let _ = sink.send(StreamChunk::Text(delta.delta)).await;
                    }
                }
                ResponseStreamEvent::ResponseCompleted(completed) => {
                    completed_response = Some(completed.response);
                }
                // Ignore all other event types — we extract the final result
                // from the completed response.
                _ => {}
            }
        }

        debug!("OpenAI Responses SSE stream complete");

        // Prefer the completed response (it has structured output items + usage).
        if let Some(response) = completed_response {
            return parse_response(response);
        }

        // Fallback: no completed event (shouldn't happen normally).
        warn!("OpenAI Responses stream ended without a completed event, using buffered text");
        Ok(LlmResponse::FinalAnswer(
            text_buf,
            LlmResponseMeta::default(),
        ))
    }
}

// ── LlmProvider impl ─────────────────────────────────────────────────────────

#[async_trait]
impl LlmProvider for OpenAIProvider {
    fn capabilities(&self) -> Capabilities {
        let mut hosted_tools = Vec::new();
        if self.config.web_search.is_some() {
            hosted_tools.push(HostedTool::WebSearch);
        }
        Capabilities {
            tools: ToolSupport::Native,
            streaming: true,
            vision: true,
            hosted_tools,
            context_window_tokens: Some(128_000),
        }
    }

    async fn chat(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
    ) -> anyhow::Result<LlmResponse> {
        self.chat_non_streaming(system_prompt, history, tools, &ChatOptions::default())
            .await
    }

    async fn chat_streaming(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
        chunk_sink: Option<mpsc::Sender<StreamChunk>>,
    ) -> anyhow::Result<LlmResponse> {
        self.chat_sse(
            system_prompt,
            history,
            tools,
            &ChatOptions::default(),
            chunk_sink,
        )
        .await
    }

    fn chat_options_support(&self) -> ChatOptionsSupport {
        ChatOptionsSupport {
            tool_choice: true,
            parallel_tool_calls: true,
            json_schema: true,
            audio_input: false,
            audio_output: false,
        }
    }

    async fn chat_with(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
        options: &ChatOptions,
        chunk_sink: Option<mpsc::Sender<StreamChunk>>,
    ) -> anyhow::Result<LlmResponse> {
        match chunk_sink {
            Some(sink) => {
                self.chat_sse(system_prompt, history, tools, options, Some(sink))
                    .await
            }
            None => {
                self.chat_non_streaming(system_prompt, history, tools, options)
                    .await
            }
        }
    }

    async fn embed(&self, text: &str) -> anyhow::Result<Vec<f32>> {
        self.ensure_fresh_client().await?;

        let request = CreateEmbeddingRequestArgs::default()
            .model(&self.config.embedding_model)
            .input(text)
            .build()
            .map_err(|e| anyhow::anyhow!("Failed to build embedding request: {e}"))?;

        let client = self.client.read().await;
        let response = client
            .embeddings()
            .create(request)
            .await
            .map_err(|e| anyhow::anyhow!("OpenAI embedding request failed: {e}"))?;

        let embedding = response
            .data
            .first()
            .ok_or_else(|| anyhow::anyhow!("OpenAI returned empty embedding data"))?;

        Ok(embedding.embedding.clone())
    }

    fn provider_name(&self) -> &str {
        "openai"
    }

    fn model_name(&self) -> &str {
        &self.config.model
    }

    fn server_address(&self) -> &str {
        &self.config.base_url
    }
}

// ── Input conversion helpers ──────────────────────────────────────────────────

/// Build the Responses API input items from conversation history.
///
/// Maps our internal [`ChatHistoryMessage`] types to the Responses API
/// [`InputItem`] format.
fn build_input_items(history: &[ChatHistoryMessage]) -> Vec<InputItem> {
    let mut items: Vec<InputItem> = Vec::with_capacity(history.len());

    for entry in history {
        match entry {
            ChatHistoryMessage::Text { role, content } => {
                let api_role = match role {
                    ChatRole::System => Role::Developer,
                    ChatRole::User => Role::User,
                    ChatRole::Assistant => Role::Assistant,
                    ChatRole::Tool => {
                        // Bare tool-role text — shouldn't happen normally.
                        // Send as user message to avoid dropping it.
                        Role::User
                    }
                };
                items.push(InputItem::EasyMessage(EasyInputMessage {
                    r#type: MessageType::Message,
                    role: api_role,
                    content: async_openai::types::responses::EasyInputContent::Text(
                        content.clone(),
                    ),
                    phase: None,
                }));
            }

            ChatHistoryMessage::MultimodalUser { content } => {
                let parts: Vec<InputContent> = content
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlock::Text(text) => {
                            Some(InputContent::InputText(InputTextContent {
                                text: text.clone(),
                                prompt_cache_breakpoint: None,
                            }))
                        }
                        ContentBlock::Image { media_type, data } => {
                            let data_uri = format!("data:{media_type};base64,{data}");
                            Some(InputContent::InputImage(
                                async_openai::types::responses::InputImageContent {
                                    detail: async_openai::types::responses::ImageDetail::Auto,
                                    file_id: None,
                                    image_url: Some(data_uri),
                                    prompt_cache_breakpoint: None,
                                },
                            ))
                        }
                        ContentBlock::Document { .. } => {
                            // OpenAI does not support native document blocks.
                            // The orchestrator should have converted these to Text.
                            None
                        }
                        ContentBlock::Audio { .. } => None,
                    })
                    .collect();

                items.push(InputItem::EasyMessage(EasyInputMessage {
                    r#type: MessageType::Message,
                    role: Role::User,
                    content: async_openai::types::responses::EasyInputContent::ContentList(parts),
                    phase: None,
                }));
            }

            ChatHistoryMessage::AssistantToolCalls { items: calls, .. } => {
                // Each tool call becomes a FunctionCall item that we feed back
                // as input for conversation context.
                for call in calls {
                    let call_id = call
                        .id
                        .clone()
                        .unwrap_or_else(|| "call_unknown".to_string());
                    let (name, arguments) = call.written_call();
                    items.push(InputItem::Item(Item::FunctionCall(FunctionToolCall {
                        arguments: serde_json::to_string(&arguments)
                            .unwrap_or_else(|_| "{}".to_string()),
                        call_id: call_id.clone(),
                        name: name.to_owned(),
                        id: None,
                        status: Some(OutputStatus::Completed),
                        namespace: None,
                        r#async: None,
                        caller: None,
                    })));
                }
            }

            ChatHistoryMessage::ToolResult { name: _, content } => {
                // Find the call_id for the most recent unmatched FunctionCall.
                let call_id = find_preceding_call_id(&items);
                items.push(InputItem::Item(Item::FunctionCallOutput(
                    FunctionCallOutputItemParam {
                        call_id: Some(call_id),
                        output: FunctionCallOutput::Text(content.clone()),
                        id: None,
                        status: None,
                        caller: None,
                        name: None,
                        namespace: None,
                    },
                )));
            }
        }
    }

    items
}

/// Find the call_id for the most recent unmatched FunctionCall item.
///
/// The Responses API requires `FunctionCallOutput.call_id` to match a preceding
/// `FunctionCall.call_id`. We track which call_ids have already been consumed
/// by a FunctionCallOutput and return the first unmatched one.
fn find_preceding_call_id(items: &[InputItem]) -> String {
    let mut function_call_ids: Vec<String> = Vec::new();
    let mut matched_ids: Vec<String> = Vec::new();

    for item in items {
        match item {
            InputItem::Item(Item::FunctionCall(fc)) => {
                function_call_ids.push(fc.call_id.clone());
            }
            InputItem::Item(Item::FunctionCallOutput(fco)) => {
                matched_ids.extend(fco.call_id.clone());
            }
            _ => {}
        }
    }

    // Find the first unmatched call_id
    for id in &function_call_ids {
        if !matched_ids.contains(id) {
            return id.clone();
        }
    }

    // Fallback — shouldn't happen in well-formed conversations
    "call_unknown".to_string()
}

// ── Tool conversion helpers ───────────────────────────────────────────────────

/// Convert a [`ToolSpec`] to the Responses API `Tool::Function`.
fn tool_spec_to_responses(tool: &ToolSpec) -> Tool {
    Tool::Function(FunctionTool {
        name: tool.name.clone(),
        description: Some(tool.description.clone()),
        parameters: Some(tool.normalized_params_schema()),
        strict: Some(false),
        defer_loading: None,
        r#async: None,
        output_schema: None,
        allowed_callers: None,
    })
}

// ── Web search helpers ────────────────────────────────────────────────────────

/// Build a `Tool::WebSearch` from the provider-level config.
///
/// The Responses API web search works with all models (gpt-5, gpt-4o,
/// o4-mini, etc.) — the model decides per-turn whether to search.
fn build_web_search_tool(cfg: &OpenAIWebSearchConfig) -> Tool {
    let search_context_size = cfg.search_context_size.as_deref().and_then(|s| match s {
        "low" => Some(WebSearchToolSearchContextSize::Low),
        "medium" => Some(WebSearchToolSearchContextSize::Medium),
        "high" => Some(WebSearchToolSearchContextSize::High),
        _ => None,
    });

    let user_location = cfg
        .user_location
        .as_ref()
        .map(|loc| WebSearchApproximateLocation {
            r#type: WebSearchApproximateLocationType::Approximate,
            city: loc.city.clone(),
            country: loc.country.clone(),
            region: loc.region.clone(),
            timezone: loc.timezone.clone(),
        });

    Tool::WebSearch(WebSearchTool {
        filters: None,
        user_location,
        search_context_size,
        search_content_types: None,
        external_web_access: None,
    })
}

// ── Response parsing helpers ──────────────────────────────────────────────────

/// Parse a completed [`Response`] into our [`LlmResponse`].
///
/// The Responses API returns a flat `output: Vec<OutputItem>` containing
/// messages, function calls, web search calls, reasoning items, etc.
/// We extract function calls and text content from the output.
fn parse_response(response: Response) -> anyhow::Result<LlmResponse> {
    let meta = extract_response_meta(&response);

    let mut tool_calls: Vec<ToolCallItem> = Vec::new();
    let mut text_parts: Vec<String> = Vec::new();

    for item in &response.output {
        match item {
            OutputItem::FunctionCall(fc) => {
                let params = serde_json::from_str::<Value>(&fc.arguments)
                    .unwrap_or(Value::Object(serde_json::Map::new()));
                tool_calls.push(ToolCallItem {
                    name: fc.name.clone(),
                    params,
                    id: Some(fc.call_id.clone()),
                    via: None,
                });
            }
            OutputItem::Message(msg) => {
                extract_message_text(msg, &mut text_parts);
            }
            OutputItem::WebSearchCall(_) => {
                // Web search calls are handled internally by the API;
                // the result appears as message text with citations.
                debug!("OpenAI: web search call in output (handled by API)");
            }
            OutputItem::Reasoning(_) => {
                // Reasoning items from o-series models — we could surface
                // these but for now just log.
                debug!("OpenAI: reasoning item in output");
            }
            other => {
                debug!(?other, "OpenAI: unhandled output item type");
            }
        }
    }

    // Priority: tool calls > text.
    if !tool_calls.is_empty() {
        debug!(
            count = tool_calls.len(),
            "OpenAI Responses: tool calls received"
        );
        return Ok(LlmResponse::ToolCalls(ToolCallResponse {
            items: tool_calls,
            meta,
            thinking: None,
            provider_state: None,
        }));
    }

    let content = text_parts.join("");
    debug!("OpenAI Responses: final answer received");
    Ok(LlmResponse::FinalAnswer(content, meta))
}

/// Extract text from an [`OutputMessage`].
fn extract_message_text(msg: &OutputMessage, text_parts: &mut Vec<String>) {
    for content in &msg.content {
        match content {
            OutputMessageContent::OutputText(ot) => {
                text_parts.push(ot.text.clone());
            }
            OutputMessageContent::Refusal(r) => {
                text_parts.push(format!("[Refusal: {}]", r.refusal));
            }
        }
    }
}

/// Extract [`LlmResponseMeta`] from a Responses API response.
fn extract_response_meta(response: &Response) -> LlmResponseMeta {
    let status = format!("{:?}", response.status).to_lowercase();

    LlmResponseMeta {
        model: Some(response.model.clone()),
        response_id: Some(response.id.clone()),
        input_tokens: response.usage.as_ref().map(|u| u.input_tokens as u64),
        output_tokens: response.usage.as_ref().map(|u| u.output_tokens as u64),
        cached_input_tokens: response
            .usage
            .as_ref()
            .map(|u| u64::from(u.input_tokens_details.cached_tokens)),
        cache_write_input_tokens: response
            .usage
            .as_ref()
            .and_then(|u| u.input_tokens_details.cache_write_tokens)
            .and_then(|t| u64::try_from(t).ok()),
        reasoning_tokens: response
            .usage
            .as_ref()
            .map(|u| u64::from(u.output_tokens_details.reasoning_tokens)),
        finish_reason: Some(status),
        cost_usd: None,
        ..LlmResponseMeta::default()
    }
}

// ── URL normalisation ─────────────────────────────────────────────────────────

/// Ensure the base URL ends with `/v1` for the OpenAI API.
fn normalise_base_url(url: &str) -> String {
    // If the user set the default Ollama URL, replace with OpenAI default.
    if url == "http://localhost:11434" {
        return "https://api.openai.com/v1".to_string();
    }
    let trimmed = url.trim_end_matches('/');
    if trimmed.ends_with("/v1") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/v1")
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

/// The Responses API `tool_choice` for `choice`, or `None` to send the default.
fn openai_tool_choice(choice: &ToolChoice) -> Option<ToolChoiceParam> {
    match choice {
        ToolChoice::Auto => None,
        ToolChoice::None => Some(ToolChoiceParam::Option(ToolChoiceOptions::None)),
        ToolChoice::Required => Some(ToolChoiceParam::Option(ToolChoiceOptions::Required)),
        ToolChoice::Tool(name) => Some(ToolChoiceParam::Function(ToolChoiceFunction {
            name: name.clone(),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use assistant_core::{ChatHistoryMessage, ChatRole, ToolCallItem};

    #[test]
    fn extract_response_meta_reads_cached_and_reasoning_tokens() {
        let response: Response = serde_json::from_value(serde_json::json!({
            "id": "resp_1",
            "object": "response",
            "created_at": 0,
            "model": "gpt-5.6",
            "status": "completed",
            "output": [],
            "usage": {
                "input_tokens": 1200,
                "input_tokens_details": {"cached_tokens": 1024},
                "output_tokens": 80,
                "output_tokens_details": {"reasoning_tokens": 64},
                "total_tokens": 1280
            }
        }))
        .unwrap();
        let meta = extract_response_meta(&response);
        assert_eq!(
            meta.input_tokens,
            Some(1200),
            "input_tokens already include cached"
        );
        assert_eq!(meta.cached_input_tokens, Some(1024));
        assert_eq!(meta.reasoning_tokens, Some(64));
        assert_eq!(meta.cost_usd, None);
    }

    #[test]
    fn normalise_base_url_adds_v1() {
        assert_eq!(
            normalise_base_url("https://api.openai.com"),
            "https://api.openai.com/v1"
        );
    }

    #[test]
    fn normalise_base_url_keeps_existing_v1() {
        assert_eq!(
            normalise_base_url("https://api.openai.com/v1"),
            "https://api.openai.com/v1"
        );
    }

    #[test]
    fn normalise_base_url_replaces_ollama_default() {
        assert_eq!(
            normalise_base_url("http://localhost:11434"),
            "https://api.openai.com/v1"
        );
    }

    #[test]
    fn build_input_items_user_assistant() {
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
        let items = build_input_items(&history);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn build_input_items_system_becomes_developer() {
        let history = vec![ChatHistoryMessage::Text {
            role: ChatRole::System,
            content: "you are helpful".to_string(),
        }];
        let items = build_input_items(&history);
        assert_eq!(items.len(), 1);
        match &items[0] {
            InputItem::EasyMessage(msg) => {
                assert_eq!(msg.role, Role::Developer);
            }
            _ => panic!("Expected EasyMessage"),
        }
    }

    #[test]
    fn build_input_items_tool_calls_and_results() {
        let history = vec![
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![ToolCallItem {
                    name: "my-tool".to_string(),
                    params: serde_json::json!({"key": "val"}),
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
        let items = build_input_items(&history);
        // FunctionCall + FunctionCallOutput
        assert_eq!(items.len(), 2);

        // Verify the call_id matches
        match (&items[0], &items[1]) {
            (
                InputItem::Item(Item::FunctionCall(fc)),
                InputItem::Item(Item::FunctionCallOutput(fco)),
            ) => {
                assert_eq!(fc.call_id, "call_123");
                assert_eq!(fco.call_id.as_deref(), Some("call_123"));
            }
            _ => panic!("Expected FunctionCall and FunctionCallOutput"),
        }
    }

    #[test]
    fn build_input_items_replays_a_wrapped_call_as_the_wrapper() {
        let history = vec![
            ChatHistoryMessage::AssistantToolCalls {
                items: vec![ToolCallItem {
                    name: "mcp__gh__create_issue".into(),
                    params: serde_json::json!({"title": "Bug"}),
                    id: Some("c1".into()),
                    via: Some("mcp-call".into()),
                }],
                provider_state: None,
            },
            ChatHistoryMessage::ToolResult {
                name: "mcp__gh__create_issue".into(),
                content: "done".into(),
            },
        ];

        let sent = serde_json::to_value(build_input_items(&history)).unwrap();

        assert_eq!(sent[0]["name"], "mcp-call");
        assert_eq!(
            sent[0]["arguments"],
            r#"{"name":"mcp__gh__create_issue","arguments":{"title":"Bug"}}"#
        );
        assert_eq!(sent[1]["call_id"], "c1");
        assert!(sent[1].get("name").is_none(), "{sent}");
    }

    #[test]
    fn tool_spec_conversion() {
        let spec = ToolSpec {
            name: "file-read".to_string(),
            description: "Read a file".to_string(),
            params_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }),
            is_mutating: false,
            requires_confirmation: false,
            requires_rich_client: false,
            mcp_policy: None,
        };
        let tool = tool_spec_to_responses(&spec);
        match tool {
            Tool::Function(ft) => {
                assert_eq!(ft.name, "file-read");
                assert_eq!(ft.description, Some("Read a file".to_string()));
                assert!(ft.parameters.is_some());
            }
            _ => panic!("Expected Tool::Function"),
        }
    }

    // ── Web search tool tests ─────────────────────────────────────────────

    #[test]
    fn build_web_search_tool_defaults() {
        let cfg = OpenAIWebSearchConfig {
            search_context_size: None,
            user_location: None,
        };
        let tool = build_web_search_tool(&cfg);
        match tool {
            Tool::WebSearch(ws) => {
                assert!(ws.search_context_size.is_none());
                assert!(ws.user_location.is_none());
            }
            _ => panic!("Expected Tool::WebSearch"),
        }
    }

    #[test]
    fn build_web_search_tool_with_context_size() {
        for (input, expected) in [
            ("low", WebSearchToolSearchContextSize::Low),
            ("medium", WebSearchToolSearchContextSize::Medium),
            ("high", WebSearchToolSearchContextSize::High),
        ] {
            let cfg = OpenAIWebSearchConfig {
                search_context_size: Some(input.to_string()),
                user_location: None,
            };
            let tool = build_web_search_tool(&cfg);
            match tool {
                Tool::WebSearch(ws) => {
                    assert_eq!(ws.search_context_size, Some(expected));
                }
                _ => panic!("Expected Tool::WebSearch"),
            }
        }
    }

    #[test]
    fn build_web_search_tool_invalid_context_size_ignored() {
        let cfg = OpenAIWebSearchConfig {
            search_context_size: Some("ultra".to_string()),
            user_location: None,
        };
        let tool = build_web_search_tool(&cfg);
        match tool {
            Tool::WebSearch(ws) => {
                assert!(ws.search_context_size.is_none());
            }
            _ => panic!("Expected Tool::WebSearch"),
        }
    }

    #[test]
    fn build_web_search_tool_with_user_location() {
        let cfg = OpenAIWebSearchConfig {
            search_context_size: None,
            user_location: Some(OpenAIUserLocation {
                country: Some("GB".to_string()),
                city: Some("London".to_string()),
                region: Some("London".to_string()),
                timezone: Some("Europe/London".to_string()),
            }),
        };
        let tool = build_web_search_tool(&cfg);
        match tool {
            Tool::WebSearch(ws) => {
                let loc = ws.user_location.expect("user_location should be set");
                assert_eq!(loc.country, Some("GB".to_string()));
                assert_eq!(loc.city, Some("London".to_string()));
            }
            _ => panic!("Expected Tool::WebSearch"),
        }
    }

    #[test]
    fn capabilities_without_web_search() {
        let provider =
            OpenAIProvider::new(OpenAIProviderConfig::default(), "test-key").expect("should build");
        let caps = provider.capabilities();
        assert!(caps.hosted_tools.is_empty());
    }

    #[test]
    fn capabilities_with_web_search() {
        let cfg = OpenAIProviderConfig {
            web_search: Some(OpenAIWebSearchConfig {
                search_context_size: None,
                user_location: None,
            }),
            ..Default::default()
        };
        let provider = OpenAIProvider::new(cfg, "test-key").expect("should build");
        let caps = provider.capabilities();
        assert_eq!(
            caps.hosted_tools,
            vec![HostedTool::WebSearch],
            "Responses API web search works on all models"
        );
    }

    #[test]
    fn capabilities_with_web_search_any_model() {
        // Responses API web search works with gpt-4o, gpt-5, o4-mini, etc.
        for model in ["gpt-4o", "gpt-5", "o4-mini", "gpt-4.1"] {
            let cfg = OpenAIProviderConfig {
                model: model.to_string(),
                web_search: Some(OpenAIWebSearchConfig {
                    search_context_size: None,
                    user_location: None,
                }),
                ..Default::default()
            };
            let provider = OpenAIProvider::new(cfg, "test-key").expect("should build");
            let caps = provider.capabilities();
            assert_eq!(
                caps.hosted_tools,
                vec![HostedTool::WebSearch],
                "web search should work on model {model}"
            );
        }
    }

    #[test]
    fn build_input_items_multimodal() {
        let history = vec![ChatHistoryMessage::MultimodalUser {
            content: vec![
                ContentBlock::Text("Look at this".to_string()),
                ContentBlock::Image {
                    media_type: "image/png".to_string(),
                    data: "base64data".to_string(),
                },
            ],
        }];
        let items = build_input_items(&history);
        assert_eq!(items.len(), 1);
        match &items[0] {
            InputItem::EasyMessage(msg) => {
                assert_eq!(msg.role, Role::User);
            }
            _ => panic!("Expected EasyMessage with content list"),
        }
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
        let items = serde_json::to_string(&build_input_items(&history)).unwrap();
        assert!(!items.contains("T2dnUw=="), "{items}");
        assert!(items.contains("[Voice message]: hi"), "{items}");
    }

    #[test]
    fn find_preceding_call_id_matches_correctly() {
        let items = vec![
            InputItem::Item(Item::FunctionCall(FunctionToolCall {
                arguments: "{}".to_string(),
                call_id: "call_1".to_string(),
                name: "tool-a".to_string(),
                id: None,
                status: Some(OutputStatus::Completed),
                namespace: None,
                r#async: None,
                caller: None,
            })),
            InputItem::Item(Item::FunctionCallOutput(FunctionCallOutputItemParam {
                call_id: Some("call_1".to_string()),
                output: FunctionCallOutput::Text("done".to_string()),
                id: None,
                status: None,
                caller: None,
                name: None,
                namespace: None,
            })),
            InputItem::Item(Item::FunctionCall(FunctionToolCall {
                arguments: "{}".to_string(),
                call_id: "call_2".to_string(),
                name: "tool-b".to_string(),
                id: None,
                status: Some(OutputStatus::Completed),
                namespace: None,
                r#async: None,
                caller: None,
            })),
        ];
        // call_1 is matched, call_2 is unmatched → should return call_2
        let id = find_preceding_call_id(&items);
        assert_eq!(id, "call_2");
    }

    mod chat_options {
        use serde_json::{Value, json};

        use assistant_core::{ChatHistoryMessage, ChatOptions, ChatRole, ToolChoice, ToolSpec};

        use super::super::{OpenAIProvider, OpenAIProviderConfig};

        fn request(tools: &[ToolSpec], options: ChatOptions) -> Value {
            let provider = OpenAIProvider::new(OpenAIProviderConfig::default(), "test").unwrap();
            let history = [ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "hi".into(),
            }];
            let request = provider
                .build_request("sys", &history, tools, &options)
                .unwrap();
            serde_json::to_value(request).unwrap()
        }

        fn tool() -> ToolSpec {
            ToolSpec {
                name: "submit".into(),
                description: "Submit".into(),
                params_schema: json!({"type": "object"}),
                is_mutating: false,
                requires_confirmation: false,
                requires_rich_client: false,
                mcp_policy: None,
            }
        }

        fn choose(tool_choice: ToolChoice) -> ChatOptions {
            ChatOptions {
                tool_choice,
                ..ChatOptions::default()
            }
        }

        #[test]
        fn default_options_send_neither_field() {
            let body = request(&[tool()], ChatOptions::default());
            assert!(body.get("tool_choice").is_none(), "{body}");
            assert!(body.get("parallel_tool_calls").is_none(), "{body}");
        }

        #[test]
        fn tool_choices_map_to_responses_values() {
            let cases = [
                (ToolChoice::None, json!("none")),
                (ToolChoice::Required, json!("required")),
                (
                    ToolChoice::Tool("submit".into()),
                    json!({"type": "function", "name": "submit"}),
                ),
            ];
            for (choice, expected) in cases {
                let body = request(&[tool()], choose(choice.clone()));
                assert_eq!(body["tool_choice"], expected, "{choice:?}");
            }
        }

        #[test]
        fn parallel_tool_calls_is_sent() {
            let options = ChatOptions {
                parallel_tool_calls: Some(false),
                ..ChatOptions::default()
            };
            assert_eq!(
                request(&[tool()], options)["parallel_tool_calls"],
                json!(false)
            );
        }

        #[test]
        fn no_options_without_tools() {
            let options = ChatOptions {
                tool_choice: ToolChoice::Required,
                parallel_tool_calls: Some(false),
                ..ChatOptions::default()
            };
            let body = request(&[], options);
            assert!(body.get("tool_choice").is_none(), "{body}");
            assert!(body.get("parallel_tool_calls").is_none(), "{body}");
        }
    }

    mod embedding_model {
        use assistant_core::Secret;
        use assistant_core::types::llm::{LlmConfig, LlmProviderKind};

        use super::super::OpenAIProvider;

        fn provider(embedding_model: Option<&str>) -> OpenAIProvider {
            OpenAIProvider::from_llm_config(&LlmConfig {
                provider: LlmProviderKind::OpenAI,
                api_key: Some(Secret::new("test")),
                embedding_model: embedding_model.map(String::from),
                ..LlmConfig::default()
            })
            .unwrap()
        }

        #[test]
        fn unset_embedding_model_uses_the_openai_default() {
            assert_eq!(
                provider(None).config.embedding_model,
                "text-embedding-3-small"
            );
        }

        #[test]
        fn configured_embedding_model_is_used() {
            assert_eq!(
                provider(Some("text-embedding-3-large"))
                    .config
                    .embedding_model,
                "text-embedding-3-large"
            );
        }
    }

    mod structured_output {
        use serde_json::{Value, json};
        use wiremock::matchers::{body_partial_json, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        use assistant_core::{
            ChatHistoryMessage, ChatOptions, ChatRole, LlmProvider, ResponseFormat, chat_structured,
        };

        use super::super::{OpenAIProvider, OpenAIProviderConfig};

        fn schema() -> Value {
            json!({
                "type": "object",
                "properties": {"verdict": {"type": "string"}},
                "required": ["verdict"],
                "additionalProperties": false,
            })
        }

        fn history() -> Vec<ChatHistoryMessage> {
            vec![ChatHistoryMessage::Text {
                role: ChatRole::User,
                content: "judge this".into(),
            }]
        }

        fn provider(base_url: &str) -> OpenAIProvider {
            let config = OpenAIProviderConfig {
                base_url: base_url.to_string(),
                ..OpenAIProviderConfig::default()
            };
            OpenAIProvider::new(config, "test").unwrap()
        }

        #[test]
        fn reports_native_json_schema_support() {
            assert!(provider("http://unused").chat_options_support().json_schema);
        }

        #[test]
        fn json_schema_format_is_sent_as_text_format() {
            let options = ChatOptions {
                response_format: ResponseFormat::JsonSchema {
                    name: "decision".into(),
                    schema: schema(),
                    strict: true,
                },
                ..ChatOptions::default()
            };
            let request = provider("http://unused")
                .build_request("sys", &history(), &[], &options)
                .unwrap();
            let body = serde_json::to_value(request).unwrap();
            assert_eq!(
                body["text"]["format"],
                json!({"type": "json_schema", "name": "decision", "schema": schema(), "strict": true})
            );
        }

        #[test]
        fn text_format_sends_no_text_field() {
            let request = provider("http://unused")
                .build_request("sys", &history(), &[], &ChatOptions::default())
                .unwrap();
            let body = serde_json::to_value(request).unwrap();
            assert!(body.get("text").is_none(), "{body}");
        }

        #[tokio::test]
        async fn chat_structured_uses_the_native_schema() {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/responses"))
                .and(body_partial_json(json!({
                    "text": {"format": {"type": "json_schema", "name": "decision", "strict": true}},
                })))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "id": "resp_1",
                    "object": "response",
                    "created_at": 0,
                    "model": "gpt-4o",
                    "status": "completed",
                    "output": [{
                        "type": "message",
                        "id": "msg_1",
                        "role": "assistant",
                        "status": "completed",
                        "content": [{
                            "type": "output_text",
                            "text": "{\"verdict\": \"keep\"}",
                            "annotations": [],
                        }],
                    }],
                })))
                .expect(1)
                .mount(&server)
                .await;

            let value = chat_structured(
                &provider(&server.uri()),
                "sys",
                &history(),
                "decision",
                &schema(),
            )
            .await
            .unwrap();
            assert_eq!(value, json!({"verdict": "keep"}));
        }
    }
}
