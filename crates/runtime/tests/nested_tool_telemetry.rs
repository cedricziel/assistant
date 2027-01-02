//! A nested tool call leaves the audit event, tool metrics and trace span a
//! direct call leaves. A refused call leaves no metrics, and a span says when a
//! call was cancelled.
//!
//! Own test binary: it installs the global tracer, meter and subscriber.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use opentelemetry::global;
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
use serde_json::{Map, Value, json};
use tokio::sync::Notify;
use tracing_subscriber::layer::SubscriberExt as _;
use uuid::Uuid;

use assistant_core::tool::{ToolHandler, ToolOutput};
use assistant_core::types::agent::OrgConfig;
use assistant_core::types::conversation::{ExecutionContext, Interface, TurnIdentity};
use assistant_core::{
    LlmProvider, LlmResponse, LlmResponseMeta, MessageBus, ToolCallItem, ToolCallResponse,
};
use assistant_llm_provider::scripted::ScriptedLlmProvider;
use assistant_runtime::Orchestrator;
use assistant_runtime::interaction::ToolCallScope;
use assistant_storage::{StorageLayer, registry::SkillRegistry};
use assistant_tool_executor::ToolExecutor;

/// Signals that `nested-slow` runs.
static SLOW_STARTED: Notify = Notify::const_new();

/// `probe` calls the three others, and does not wait for `nested-slow`, which
/// never answers.
struct Tool(&'static str);

#[async_trait]
impl ToolHandler for Tool {
    fn name(&self) -> &str {
        self.0
    }

    fn description(&self) -> &str {
        "a test tool"
    }

    fn params_schema(&self) -> Value {
        json!({"type": "object"})
    }

    fn callable_from_code(&self) -> bool {
        self.0 != "probe"
    }

    async fn run(
        &self,
        _params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        if self.0 == "probe" {
            let caller = ToolCallScope::current()
                .and_then(|scope| scope.nested_tools)
                .expect("a caller");
            // From another task, as the sandbox engine calls.
            let calls = caller.clone();
            tokio::spawn(async move {
                for tool in ["nested_echo", "nested_denied"] {
                    let args = Map::from_iter([("q".to_owned(), json!("ARG-SECRET"))]);
                    let _ = calls.call(tool, args).await;
                }
            })
            .await?;
            tokio::spawn(async move { caller.call("nested_slow", Map::new()).await });
            SLOW_STARTED.notified().await;
        }
        if self.0 == "nested-slow" {
            SLOW_STARTED.notify_one();
            std::future::pending::<()>().await;
        }
        Ok(ToolOutput::success("RESULT-SECRET"))
    }
}

/// The fields of each `assistant::permission` event.
#[derive(Clone, Default)]
struct Audit(Arc<Mutex<Vec<HashMap<String, String>>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Audit {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct Fields(HashMap<String, String>);
        impl tracing::field::Visit for Fields {
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                self.0.insert(field.name().into(), value.into());
            }
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.insert(field.name().into(), format!("{value:?}"));
            }
        }
        if event.metadata().target() == "assistant::permission" {
            let mut fields = Fields(HashMap::new());
            event.record(&mut fields);
            self.0.lock().unwrap().push(fields.0);
        }
    }
}

fn attribute(span: &SpanData, key: &str) -> Option<String> {
    span.attributes
        .iter()
        .find(|kv| kv.key.as_str() == key)
        .map(|kv| kv.value.as_str().into_owned())
}

#[tokio::test]
async fn nested_calls_are_audited_measured_and_traced() {
    let audit = Audit::default();
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(audit.clone()))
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
    config.permissions.deny = vec!["nested-denied".parse().unwrap()];
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let registry = Arc::new(SkillRegistry::new(storage.pool.clone()).await.unwrap());
    let llm: Arc<dyn LlmProvider> =
        Arc::new(ScriptedLlmProvider::new().with_canned_responses(vec![
            LlmResponse::ToolCalls(ToolCallResponse {
                items: vec![ToolCallItem {
                    id: None,
                    name: "probe".into(),
                    params: json!({}),
                    via: None,
                }],
                meta: LlmResponseMeta::default(),
                thinking: None,
                provider_state: None,
            }),
            LlmResponse::FinalAnswer("done".into(), LlmResponseMeta::default()),
        ]));
    let executor = Arc::new(ToolExecutor::new(
        storage.clone(),
        llm.clone(),
        registry.clone(),
        Arc::new(config.clone()),
    ));
    for name in ["probe", "nested-echo", "nested-denied", "nested-slow"] {
        executor.register_ambient_tool(Arc::new(Tool(name)));
    }
    let bus: Arc<dyn MessageBus> = Arc::new(storage.message_bus());
    let orch = Orchestrator::new(llm, storage, executor, registry, bus, &config);

    orch.run_turn(
        "question",
        Uuid::new_v4(),
        Interface::Cli,
        None,
        vec![],
        TurnIdentity::default(),
    )
    .await
    .unwrap();

    // The call left running is dropped when its task next runs.
    tokio::time::sleep(Duration::from_millis(100)).await;

    let outcomes: Vec<(String, String)> = audit
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|e| (e["tool"].clone(), e["outcome"].clone()))
        .collect();
    assert_eq!(
        outcomes,
        [
            ("probe".into(), "allow".into()),
            ("nested-echo".into(), "allow".into()),
            ("nested-denied".into(), "deny".into()),
            ("nested-slow".into(), "allow".into()),
        ]
    );

    let _ = tracer.force_flush();
    let spans = spans.get_finished_spans().unwrap();
    let span = |name: &str| {
        spans
            .iter()
            .find(|s| s.name == format!("execute_tool {name}"))
            .unwrap_or_else(|| panic!("no span for {name}: {spans:?}"))
    };
    let outer = span("probe").span_context.span_id();
    for (name, status) in [
        ("nested-echo", "ok"),
        ("nested-denied", "denied"),
        ("nested-slow", "cancelled"),
    ] {
        let nested = span(name);
        assert_eq!(nested.parent_span_id, outer, "{name} is under probe");
        assert_eq!(attribute(nested, "tool_status").as_deref(), Some(status));
        let recorded = format!("{:?}", nested.attributes);
        assert!(!recorded.contains("SECRET"), "{recorded}");
    }

    meter.force_flush().unwrap();
    let mut invoked = Vec::new();
    for resource in metrics.get_finished_metrics().unwrap() {
        for scope in resource.scope_metrics() {
            for metric in scope.metrics() {
                if metric.name() == "assistant.tool.invocations"
                    && let AggregatedMetrics::U64(MetricData::Sum(sum)) = metric.data()
                {
                    for point in sum.data_points() {
                        let of = |key: &str| {
                            point
                                .attributes()
                                .find(|kv| kv.key.as_str() == key)
                                .map(|kv| kv.value.as_str().into_owned())
                        };
                        if let Some(tool) = of("tool.name") {
                            invoked.push((tool, of("tool_status")));
                        }
                    }
                }
            }
        }
    }
    invoked.sort();
    invoked.dedup();
    // A call cancelled while it ran counts too, and says so.
    assert_eq!(
        invoked,
        [
            ("nested-echo".into(), None),
            ("nested-slow".into(), Some("cancelled".into())),
            ("probe".into(), None),
        ]
    );
}
