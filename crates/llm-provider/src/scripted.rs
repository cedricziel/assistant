//! `ScriptedLlmProvider` — replays a queue of canned [`LlmResponse`] values.
//!
//! Use this for:
//! - Unit tests of upstream consumers (orchestrator, tool-executor) that
//!   don't need a real LLM backend.
//! - Offline / demo mode where the responses are baked in.
//! - Contract tests that need deterministic streaming behaviour.
//!
//! The provider does NOT require a network connection; it satisfies the
//! [`LlmProvider`] trait by popping responses from an internal queue. It
//! also records every call so tests can assert what the orchestrator
//! actually sent.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use assistant_core::{
    ChatHistoryMessage, ChatOptionsSupport, FakeClock, LlmProvider, LlmResponse, LlmResponseMeta,
    StreamChunk, ToolSpec,
    llm::provider::{Capabilities, ToolSupport},
};
use async_trait::async_trait;
use tokio::sync::mpsc;

/// A single recorded `chat` or `chat_streaming` call.
#[derive(Debug, Clone)]
pub struct RecordedCall {
    pub system_prompt: String,
    pub history: Vec<ChatHistoryMessage>,
    pub tools: Vec<ToolSpec>,
    /// `true` for `chat_streaming`, `false` for `chat`.
    pub streaming: bool,
}

/// One scripted `chat_streaming` call for
/// [`ScriptedLlmProvider::with_timed_streaming_calls`].
///
/// Each step advances the shared [`FakeClock`] by its duration, then sends
/// its chunk. After the last step the clock advances by
/// `advance_before_return` before the call returns, so tests can place the
/// end of the call at an exact offset from its start.
#[derive(Debug, Clone, Default)]
pub struct TimedCall {
    /// `(advance_before, chunk)` pairs, applied in order.
    pub steps: Vec<(Duration, StreamChunk)>,
    /// How far the clock moves after the last chunk, before the call returns.
    pub advance_before_return: Duration,
}

/// Internal state — wrapped in `Mutex` so the provider can be shared
/// across async tasks while still being mutable.
#[derive(Default)]
struct ScriptedData {
    responses: Vec<LlmResponse>,
    stream_chunks: Vec<StreamChunk>,
    embeddings: Vec<Vec<f32>>,
    recorded_calls: Vec<RecordedCall>,
    timed_calls: VecDeque<TimedCall>,
}

/// LLM provider that replays a fixed queue of canned responses.
///
/// Construct with [`ScriptedLlmProvider::new`], then optionally chain
/// [`with_canned_responses`](Self::with_canned_responses),
/// [`with_streaming_script`](Self::with_streaming_script), and
/// [`with_embeddings`](Self::with_embeddings).
///
/// ## Default behaviour
///
/// - When the response queue is empty, `chat` / `chat_streaming` return
///   a benign `FinalAnswer("(scripted: no more responses)", ...)`.
/// - When the streaming chunk queue is empty, `chat_streaming` emits a
///   single `StreamChunk::Text` with the final answer before returning.
/// - `embed` and `embed_batch` return queued vectors in order; an empty
///   queue yields a zero-length vector (so callers can detect "not
///   configured" without an explicit error).
pub struct ScriptedLlmProvider {
    state: Arc<Mutex<ScriptedData>>,
    clock: Option<FakeClock>,
    capabilities: Capabilities,
    chat_options_support: ChatOptionsSupport,
    provider_name: String,
    model_name: String,
}

impl ScriptedLlmProvider {
    /// Create an empty scripted provider with default capabilities.
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(ScriptedData::default())),
            clock: None,
            capabilities: Capabilities {
                tools: ToolSupport::Native,
                streaming: true,
                vision: false,
                hosted_tools: Vec::new(),
                context_window_tokens: None,
            },
            chat_options_support: ChatOptionsSupport::default(),
            provider_name: "scripted".to_string(),
            model_name: "scripted-model".to_string(),
        }
    }

    /// Replace the queued chat responses. Calls consume from the front;
    /// when empty, a benign fallback is returned (see struct docs).
    pub fn with_canned_responses(self, responses: Vec<LlmResponse>) -> Self {
        if let Ok(mut s) = self.state.lock() {
            s.responses = responses;
        }
        self
    }

    /// Replace the queued streaming chunks. Each `chat_streaming` call
    /// consumes the entire queue before returning.
    pub fn with_streaming_script(self, chunks: Vec<StreamChunk>) -> Self {
        if let Ok(mut s) = self.state.lock() {
            s.stream_chunks = chunks;
        }
        self
    }

    /// Script `chat_streaming` calls with virtual timing.
    ///
    /// Each call consumes one [`TimedCall`] from the front, so successive
    /// calls play separate scripts. Once the queue is empty, calls fall back
    /// to [`with_streaming_script`](Self::with_streaming_script) behaviour.
    /// A timed call sends exactly its scripted chunks; it does not append the
    /// final answer text. The return value still comes from
    /// [`with_canned_responses`](Self::with_canned_responses).
    ///
    /// After sending each chunk the provider waits until the receiver has
    /// drained the channel before it advances `clock` again. A consumer that
    /// reads `clock.now_instant()` right after `recv()` therefore sees the
    /// scripted offsets exactly, provided the test runs on the current-thread
    /// runtime (the `#[tokio::test]` default).
    pub fn with_timed_streaming_calls(mut self, clock: FakeClock, calls: Vec<TimedCall>) -> Self {
        if let Ok(mut s) = self.state.lock() {
            s.timed_calls = calls.into();
        }
        self.clock = Some(clock);
        self
    }

    /// Replace the queued embedding vectors. `embed` consumes one per call.
    pub fn with_embeddings(self, embeddings: Vec<Vec<f32>>) -> Self {
        if let Ok(mut s) = self.state.lock() {
            s.embeddings = embeddings;
        }
        self
    }

    /// Override the reported provider name (default `"scripted"`).
    pub fn with_provider_name(mut self, name: impl Into<String>) -> Self {
        self.provider_name = name.into();
        self
    }

    /// Override the reported model name (default `"scripted-model"`).
    pub fn with_model_name(mut self, name: impl Into<String>) -> Self {
        self.model_name = name.into();
        self
    }

    /// Override the capability flags (defaults: tools=Native, streaming=true).
    pub fn with_chat_options_support(mut self, support: ChatOptionsSupport) -> Self {
        self.chat_options_support = support;
        self
    }

    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// Snapshot of every chat / chat_streaming call this provider has
    /// received, in order.
    pub fn recorded_calls(&self) -> Vec<RecordedCall> {
        match self.state.lock() {
            Ok(s) => s.recorded_calls.clone(),
            Err(p) => p.into_inner().recorded_calls.clone(),
        }
    }

    /// Number of recorded calls so far. Cheap accessor for assertions.
    pub fn call_count(&self) -> usize {
        match self.state.lock() {
            Ok(s) => s.recorded_calls.len(),
            Err(p) => p.into_inner().recorded_calls.len(),
        }
    }

    /// Pop the next timed script, paired with the clock it runs on.
    fn next_timed_call(&self) -> Option<(FakeClock, TimedCall)> {
        let clock = self.clock.clone()?;
        let mut state = match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        state.timed_calls.pop_front().map(|call| (clock, call))
    }

    fn record_and_pop_response(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
        streaming: bool,
    ) -> LlmResponse {
        let mut state = match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        state.recorded_calls.push(RecordedCall {
            system_prompt: system_prompt.to_string(),
            history: history.to_vec(),
            tools: tools.to_vec(),
            streaming,
        });
        if state.responses.is_empty() {
            return LlmResponse::FinalAnswer(
                "(scripted: no more responses)".to_string(),
                LlmResponseMeta::default(),
            );
        }
        state.responses.remove(0)
    }
}

/// Play one [`TimedCall`]: advance the clock, send the chunk, and wait for
/// the receiver to drain the channel before the next advance.
async fn play_timed_call(
    clock: &FakeClock,
    call: TimedCall,
    chunk_sink: Option<mpsc::Sender<StreamChunk>>,
) {
    for (advance_before, chunk) in call.steps {
        clock.advance(advance_before);
        if let Some(sink) = &chunk_sink
            && sink.send(chunk).await.is_ok()
        {
            while !sink.is_closed() && sink.capacity() != sink.max_capacity() {
                tokio::task::yield_now().await;
            }
        }
    }
    clock.advance(call.advance_before_return);
}

impl Default for ScriptedLlmProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl LlmProvider for ScriptedLlmProvider {
    fn capabilities(&self) -> Capabilities {
        self.capabilities.clone()
    }

    fn chat_options_support(&self) -> ChatOptionsSupport {
        self.chat_options_support
    }

    async fn chat(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
    ) -> Result<LlmResponse> {
        let response = self.record_and_pop_response(system_prompt, history, tools, false);
        // A non-streaming call plays its timed script too, without a sink,
        // so turns without a token sink can be timed on the fake clock.
        if let Some((clock, call)) = self.next_timed_call() {
            play_timed_call(&clock, call, None).await;
        }
        Ok(response)
    }

    async fn chat_streaming(
        &self,
        system_prompt: &str,
        history: &[ChatHistoryMessage],
        tools: &[ToolSpec],
        chunk_sink: Option<mpsc::Sender<StreamChunk>>,
    ) -> Result<LlmResponse> {
        let response = self.record_and_pop_response(system_prompt, history, tools, true);

        if let Some((clock, call)) = self.next_timed_call() {
            play_timed_call(&clock, call, chunk_sink).await;
            return Ok(response);
        }

        // Drain the streaming script into the sink (best-effort — channel
        // send errors are silently ignored to mirror the production
        // provider behaviour when the downstream stream closes early).
        let chunks: Vec<StreamChunk> = {
            let mut state = match self.state.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            std::mem::take(&mut state.stream_chunks)
        };
        if let Some(sink) = chunk_sink {
            for chunk in chunks {
                let _ = sink.send(chunk).await;
            }
            // If no scripted chunks, emit the final answer text as a
            // single chunk so consumers that count chunks see at least
            // one event.
            if let LlmResponse::FinalAnswer(text, _) = &response {
                let _ = sink.send(StreamChunk::Text(text.clone())).await;
            }
        }
        Ok(response)
    }

    async fn embed(&self, _text: &str) -> Result<Vec<f32>> {
        let mut state = match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if state.embeddings.is_empty() {
            return Ok(Vec::new());
        }
        Ok(state.embeddings.remove(0))
    }

    fn provider_name(&self) -> &str {
        &self.provider_name
    }

    fn model_name(&self) -> &str {
        &self.model_name
    }

    fn server_address(&self) -> &str {
        "scripted://local"
    }
}
