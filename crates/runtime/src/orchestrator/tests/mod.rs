use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use assistant_core::tool::{ToolHandler, ToolOutput};
use assistant_core::types::conversation::ExecutionContext;
use assistant_core::{
    BusMessage, ClaimFilter, LlmProvider, MessageBus, MessageStatus, PublishRequest, topic,
    types::agent::OrgConfig,
};
use assistant_llm_provider::ollama::client::{LlmClient, LlmClientConfig};
use assistant_storage::{StorageLayer, registry::SkillRegistry};
use assistant_tool_executor::ToolExecutor;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::Orchestrator;

// ── Helpers ───────────────────────────────────────────────────────────────

/// A [`MessageBus`] that records which message ids were touched, and can fail
/// the reads of turn results.
struct SpyBus {
    inner: Arc<dyn MessageBus>,
    touched: std::sync::Mutex<Vec<Uuid>>,
    results_unreadable: AtomicBool,
    failed_reads: AtomicUsize,
}

impl SpyBus {
    fn new(inner: Arc<dyn MessageBus>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            touched: Default::default(),
            results_unreadable: AtomicBool::new(false),
            failed_reads: AtomicUsize::new(0),
        })
    }

    fn touches(&self) -> Vec<Uuid> {
        self.touched.lock().unwrap().clone()
    }
}

#[async_trait]
impl MessageBus for SpyBus {
    async fn publish(&self, request: PublishRequest) -> anyhow::Result<Uuid> {
        self.inner.publish(request).await
    }

    async fn claim_filtered(
        &self,
        topic: &str,
        worker_id: &str,
        filter: &ClaimFilter,
    ) -> anyhow::Result<Option<BusMessage>> {
        if topic == topic::TURN_RESULT && self.results_unreadable.load(Ordering::SeqCst) {
            self.failed_reads.fetch_add(1, Ordering::SeqCst);
            anyhow::bail!("injected: database is locked");
        }
        self.inner.claim_filtered(topic, worker_id, filter).await
    }

    async fn ack(&self, message_id: Uuid) -> anyhow::Result<()> {
        self.inner.ack(message_id).await
    }

    async fn nack(&self, message_id: Uuid) -> anyhow::Result<()> {
        self.inner.nack(message_id).await
    }

    async fn touch(&self, message_id: Uuid) -> anyhow::Result<()> {
        self.touched.lock().unwrap().push(message_id);
        self.inner.touch(message_id).await
    }

    async fn fail(&self, message_id: Uuid) -> anyhow::Result<()> {
        self.inner.fail(message_id).await
    }

    async fn list(
        &self,
        topic: &str,
        status: Option<MessageStatus>,
        limit: u32,
    ) -> anyhow::Result<Vec<BusMessage>> {
        self.inner.list(topic, status, limit).await
    }

    async fn reap_stale(&self, timeout: Duration) -> anyhow::Result<u64> {
        self.inner.reap_stale(timeout).await
    }

    async fn purge(&self, older_than: DateTime<Utc>) -> anyhow::Result<u64> {
        self.inner.purge(older_than).await
    }

    async fn has_active_message(&self, conversation_id: &str, topic: &str) -> anyhow::Result<bool> {
        self.inner.has_active_message(conversation_id, topic).await
    }
}

/// Minimal Ollama final-answer response.
fn ollama_answer(text: &str) -> Value {
    json!({
        "model": "test",
        "message": { "role": "assistant", "content": text },
        "done": true
    })
}

/// Ollama response with empty content but non-empty thinking — triggers
/// `LlmResponse::Thinking` in the LLM client parser.
fn ollama_thinking(thought: &str) -> Value {
    json!({
        "model": "test",
        "message": { "role": "assistant", "content": "", "thinking": thought },
        "done": true
    })
}

/// Build an Ollama tool-call response with no arguments per call.
fn ollama_tool_calls(names: &[&str]) -> Value {
    ollama_tool_calls_with_args(&names.iter().map(|n| (*n, json!({}))).collect::<Vec<_>>())
}

/// Build a tool-call Ollama response where each entry is `(name, arguments)`.
fn ollama_tool_calls_with_args(calls: &[(&str, Value)]) -> Value {
    let tc: Vec<Value> = calls
        .iter()
        .map(|(n, a)| json!({ "function": { "name": n, "arguments": a } }))
        .collect();
    json!({
        "model": "test",
        "message": { "role": "assistant", "content": null, "tool_calls": tc },
        "done": true
    })
}

/// Mount a mock that returns a final answer for every POST /api/chat.
async fn mount_answer(server: &MockServer, text: &str) {
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer(text)))
        .mount(server)
        .await;
}

/// Orchestrator plumbing tests drive arbitrary mock tools; the permission
/// policy itself is covered in `permission.rs`. Built-in hard denies still
/// apply.
fn allow_all_tools(config: &mut OrgConfig) {
    config.permissions.allow = vec!["*".parse().expect("valid rule")];
}

/// Build an [`Orchestrator`] wired to `base_url` with a fresh in-memory DB.
async fn build(base_url: &str) -> (Arc<Orchestrator>, Arc<StorageLayer>) {
    let mut config = OrgConfig::default();
    config.memory.enabled = false;
    allow_all_tools(&mut config);
    build_with_config(base_url, config).await
}

async fn build_with_config(
    base_url: &str,
    config: OrgConfig,
) -> (Arc<Orchestrator>, Arc<StorageLayer>) {
    build_customized(base_url, config, |o| o).await
}

/// Like [`build_with_config`], but lets the test adjust the orchestrator
/// (e.g. attach a confirmation callback) before it is shared.
async fn build_customized(
    base_url: &str,
    config: OrgConfig,
    customize: impl FnOnce(Orchestrator) -> Orchestrator,
) -> (Arc<Orchestrator>, Arc<StorageLayer>) {
    build_with_llm(ollama_llm(base_url), config, customize).await
}

/// An Ollama client pointed at `base_url`, with retries off.
fn ollama_llm(base_url: &str) -> Arc<dyn LlmProvider> {
    Arc::new(
        LlmClient::new(LlmClientConfig {
            model: "test".to_string(),
            base_url: base_url.to_string(),
            timeout_secs: 10,
            retry_config: assistant_llm_provider::retry::RetryConfig::disabled(),
        })
        .unwrap(),
    )
}

/// Like [`build_customized`], with a caller-supplied provider instead of an
/// Ollama client pointed at a mock server.
async fn build_with_llm(
    llm: Arc<dyn LlmProvider>,
    config: OrgConfig,
    customize: impl FnOnce(Orchestrator) -> Orchestrator,
) -> (Arc<Orchestrator>, Arc<StorageLayer>) {
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let orch = orchestrator_over(&storage, llm, config, customize).await;
    (orch, storage)
}

/// An orchestrator over `storage` and its message bus. A second one over the
/// same storage stands in for an orchestrator in another process.
async fn orchestrator_over(
    storage: &Arc<StorageLayer>,
    llm: Arc<dyn LlmProvider>,
    config: OrgConfig,
    customize: impl FnOnce(Orchestrator) -> Orchestrator,
) -> Arc<Orchestrator> {
    let bus: Arc<dyn MessageBus> = Arc::new(storage.message_bus());
    orchestrator_on_bus(storage, bus, llm, config, customize).await
}

/// [`orchestrator_over`] with a bus that is not the storage's own.
async fn orchestrator_on_bus(
    storage: &Arc<StorageLayer>,
    bus: Arc<dyn MessageBus>,
    llm: Arc<dyn LlmProvider>,
    config: OrgConfig,
    customize: impl FnOnce(Orchestrator) -> Orchestrator,
) -> Arc<Orchestrator> {
    let registry = Arc::new(SkillRegistry::new(storage.pool.clone()).await.unwrap());
    let executor = Arc::new(ToolExecutor::new(
        storage.clone(),
        llm.clone(),
        registry.clone(),
        Arc::new(config.clone()),
    ));
    let orch = Arc::new(customize(Orchestrator::new(
        llm,
        storage.clone(),
        executor.clone(),
        registry,
        bus,
        &config,
    )));
    executor.set_subagent_runner(orch.clone());
    orch
}

/// Like [`build`], but also returns the [`ToolExecutor`] so tests can
/// register custom ambient tools before driving a turn.
async fn build_with_executor(
    base_url: &str,
) -> (Arc<Orchestrator>, Arc<StorageLayer>, Arc<ToolExecutor>) {
    let mut config = OrgConfig::default();
    config.memory.enabled = false;
    allow_all_tools(&mut config);
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let registry = Arc::new(SkillRegistry::new(storage.pool.clone()).await.unwrap());
    let llm: Arc<dyn LlmProvider> = Arc::new(
        LlmClient::new(LlmClientConfig {
            model: "test".to_string(),
            base_url: base_url.to_string(),
            timeout_secs: 10,
            retry_config: assistant_llm_provider::retry::RetryConfig::disabled(),
        })
        .unwrap(),
    );
    let executor = Arc::new(ToolExecutor::new(
        storage.clone(),
        llm.clone(),
        registry.clone(),
        Arc::new(config.clone()),
    ));
    let bus: Arc<dyn MessageBus> = Arc::new(storage.message_bus());
    let orch = Arc::new(Orchestrator::new(
        llm,
        storage.clone(),
        executor.clone(),
        registry.clone(),
        bus,
        &config,
    ));
    executor.set_subagent_runner(orch.clone());
    (orch, storage, executor)
}

/// Extract the `messages` array from an intercepted Ollama request body.
fn messages_in(req: &wiremock::Request) -> Vec<Value> {
    let body: Value = serde_json::from_slice(&req.body).unwrap();
    body["messages"].as_array().cloned().unwrap_or_default()
}

/// A fake extension tool that records how many times it was called.
/// Shared with sibling test modules.
struct MockExtTool {
    tool_name: &'static str,
    call_count: AtomicUsize,
}

impl MockExtTool {
    fn new(name: &'static str) -> Self {
        Self {
            tool_name: name,
            call_count: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.call_count.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ToolHandler for MockExtTool {
    fn name(&self) -> &str {
        self.tool_name
    }

    fn description(&self) -> &str {
        "mock extension tool"
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "text": { "type": "string" }
            },
            "required": []
        })
    }

    async fn run(
        &self,
        _params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        self.call_count.fetch_add(1, Ordering::SeqCst);
        Ok(ToolOutput::success("ok"))
    }
}

mod active_skill;
mod ask_user;
mod branch;
mod bus_worker;
mod call_context;
mod cancel_across_processes;
mod cancelled_reply;
mod channel_runner;
mod chat_options;
mod dispatch;
mod end_turn;
mod final_answer_meta;
mod history;
mod misc;
mod model_override;
mod multimodal;
mod nested_tools;
mod permission;
mod response_media;
mod run_code;
mod sanitize;
mod skill_executions;
mod streaming;
mod subagent;
mod summary_history;
mod surfaces;
mod tool_data;
mod turn_anchors;
mod turn_options;
mod turn_timing;
mod turn_tools;
mod voice_reply;
