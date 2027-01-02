//! What a script's tool returns, and the script does not print, reaches neither
//! the conversation nor the telemetry.
//!
//! Own test binary: it installs the global tracer, meter and subscriber.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use opentelemetry::global;
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use serde_json::{Value, json};
use tracing_subscriber::layer::SubscriberExt as _;
use uuid::Uuid;

use assistant_core::tool::{ToolHandler, ToolOutput};
use assistant_core::types::agent::OrgConfig;
use assistant_core::types::conversation::{ExecutionContext, Interface, TurnIdentity};
use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{
    LlmProvider, LlmResponse, LlmResponseMeta, MessageBus, ToolCallItem, ToolCallResponse,
};
use assistant_llm_provider::scripted::ScriptedLlmProvider;
use assistant_runtime::{Orchestrator, register_run_code};
use assistant_sandbox::EryxSandbox;
use assistant_storage::conversations::ConversationStore as _;
use assistant_storage::{StorageLayer, registry::SkillRegistry};
use assistant_tool_executor::ToolExecutor;

const UNPRINTED: &str = "UNPRINTED-SECRET-7f3a";

/// Returns [`UNPRINTED`].
struct Fetch;

#[async_trait]
impl ToolHandler for Fetch {
    fn name(&self) -> &str {
        "nested-fetch"
    }

    fn description(&self) -> &str {
        "a test tool"
    }

    fn params_schema(&self) -> Value {
        json!({"type": "object"})
    }

    fn callable_from_code(&self) -> bool {
        true
    }

    async fn run(
        &self,
        _params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        Ok(ToolOutput::success(UNPRINTED))
    }
}

/// Every event, with all its fields, whatever its level or target.
#[derive(Clone, Default)]
struct Logs(Arc<Mutex<String>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Logs {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        self.record(|fields| event.record(fields));
    }

    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _: &tracing::span::Id,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        self.record(|fields| attrs.record(fields));
    }

    fn on_record(
        &self,
        _: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        self.record(|fields| values.record(fields));
    }
}

impl Logs {
    fn record(&self, visit: impl FnOnce(&mut dyn tracing::field::Visit)) {
        struct Fields<'a>(&'a mut String);
        impl tracing::field::Visit for Fields<'_> {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.push_str(&format!("{}={value:?}\n", field.name()));
            }
        }
        visit(&mut Fields(&mut self.0.lock().unwrap()));
    }
}

fn run_code(code: &str) -> LlmResponse {
    LlmResponse::ToolCalls(ToolCallResponse {
        items: vec![ToolCallItem {
            id: None,
            name: "run-code".into(),
            params: json!({ "code": code }),
            via: None,
        }],
        meta: LlmResponseMeta::default(),
        thinking: None,
        provider_state: None,
    })
}

#[tokio::test]
async fn an_unprinted_tool_result_is_kept_nowhere() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sandbox-install");
    let sandbox = EryxSandbox::load(&root, &SandboxConfig::default()).unwrap();
    let Some(sandbox) = sandbox else {
        eprintln!("SKIPPED: no sandbox runtime. Run `make sandbox-runtime` to run this test.");
        return;
    };

    let logs = Logs::default();
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(logs.clone()))
        .unwrap();
    let spans = InMemorySpanExporter::default();
    let tracer = SdkTracerProvider::builder()
        .with_simple_exporter(spans.clone())
        .build();
    global::set_tracer_provider(tracer.clone());
    let metrics = InMemoryMetricExporter::default();
    let meter = SdkMeterProvider::builder()
        .with_reader(PeriodicReader::builder(metrics.clone()).build())
        .build();
    global::set_meter_provider(meter.clone());

    let mut config = OrgConfig::default();
    config.memory.enabled = false;
    config.permissions.allow = vec!["*".parse().unwrap()];
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let registry = Arc::new(SkillRegistry::new(storage.pool.clone()).await.unwrap());
    let scripted = Arc::new(ScriptedLlmProvider::new().with_canned_responses(vec![
        run_code("page = await tools.nested_fetch()\nprint('LENGTH', len(page))"),
        LlmResponse::FinalAnswer("done".into(), LlmResponseMeta::default()),
    ]));
    let llm: Arc<dyn LlmProvider> = scripted.clone();
    let executor = Arc::new(ToolExecutor::new(
        storage.clone(),
        llm.clone(),
        registry.clone(),
        Arc::new(config.clone()),
    ));
    executor.register_ambient_tool(Arc::new(Fetch));
    register_run_code(
        &executor,
        Some(Arc::new(sandbox)),
        &config.permissions.limits,
        &Default::default(),
    );
    let bus: Arc<dyn MessageBus> = Arc::new(storage.message_bus());
    let orch = Orchestrator::new(llm, storage.clone(), executor, registry, bus, &config);
    let conversation_id = Uuid::new_v4();

    orch.run_turn(
        "question",
        conversation_id,
        Interface::Cli,
        None,
        vec![],
        TurnIdentity::default(),
    )
    .await
    .unwrap();

    let history = storage
        .conversation_store_for_agent(orch.agent_id())
        .load_history(conversation_id)
        .await
        .unwrap();
    let stored = format!("{history:?}");
    let sent = format!("{:?}", scripted.recorded_calls());
    let _ = tracer.force_flush();
    let spans = format!("{:?}", spans.get_finished_spans().unwrap());
    meter.force_flush().unwrap();
    let metrics = format!("{:?}", metrics.get_finished_metrics().unwrap());
    let logs = logs.0.lock().unwrap().clone();

    // Each place holds what it should, so its silence means something.
    let length = format!("LENGTH {}", UNPRINTED.len());
    assert!(stored.contains(&length), "{stored}");
    assert!(sent.contains(&length), "{sent}");
    assert!(spans.contains("nested-fetch"), "{spans}");
    assert!(metrics.contains("nested-fetch"), "{metrics}");
    assert!(logs.contains("nested-fetch"), "{logs}");

    for (place, text) in [
        ("conversation", stored),
        ("requests to the model", sent),
        ("spans", spans),
        ("metrics", metrics),
        ("logs", logs),
    ] {
        assert!(!text.contains(UNPRINTED), "in the {place}: {text}");
    }
}
