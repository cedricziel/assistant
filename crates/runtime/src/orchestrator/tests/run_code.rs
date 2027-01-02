//! `run-code` is registered only with a sandbox, and the permission pipeline
//! allows it unless a configured rule says otherwise.

use std::sync::Arc;

use serde_json::json;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use assistant_core::types::agent::OrgConfig;
use assistant_core::types::conversation::{Interface, TurnIdentity};
use assistant_core::{CodeOutcome, CodeSandbox};
use assistant_test_support::ScriptedCodeSandbox;

use crate::register_run_code;

use super::super::OrchestratorEvent;
use super::{build_customized, ollama_answer, ollama_tool_calls_with_args};

fn config() -> OrgConfig {
    let mut config = OrgConfig::default();
    config.memory.enabled = false;
    config
}

/// Run a scheduled turn whose LLM calls `run-code` once. Returns the tool
/// result events and how often the sandbox ran.
async fn scheduled_turn(config: OrgConfig) -> (Vec<(String, String)>, usize) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ollama_tool_calls_with_args(&[(
                "run-code",
                json!({ "code": "print(45)" }),
            )])),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer("done")))
        .mount(&server)
        .await;

    let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome {
        stdout: "45\n".into(),
        ..CodeOutcome::default()
    }));
    let seam: Arc<dyn CodeSandbox> = sandbox.clone();
    let limits = config.permissions.limits.clone();
    let (orch, _) = build_customized(&server.uri(), config, |o| {
        register_run_code(&o.executor, Some(seam), &limits, &Default::default());
        o
    })
    .await;

    let (tx, mut rx) = tokio::sync::mpsc::channel::<OrchestratorEvent>(64);
    orch.run_turn_with_tools_streaming(
        "compute",
        Uuid::new_v4(),
        Interface::Scheduler,
        vec![],
        None,
        vec![],
        tx,
        vec![],
        TurnIdentity::default(),
    )
    .await
    .unwrap();
    let mut results = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let OrchestratorEvent::ToolResult { status, result, .. } = event {
            results.push((status, result.unwrap_or_default()));
        }
    }
    (results, sandbox.requests().len())
}

#[tokio::test]
async fn a_scheduled_turn_with_no_configured_rules_runs_code() {
    let (results, runs) = scheduled_turn(config()).await;

    assert_eq!(runs, 1, "{results:?}");
    let (_, output) = results.first().expect("a tool result event");
    assert!(output.contains("45"), "{output}");
}

#[tokio::test]
async fn a_configured_deny_or_ask_rule_stops_it() {
    for rule_list in ["deny", "ask"] {
        let mut config = config();
        let rules = vec!["run-code".parse().unwrap()];
        match rule_list {
            "deny" => config.permissions.deny = rules,
            _ => config.permissions.ask = rules,
        }

        let (results, runs) = scheduled_turn(config).await;

        assert_eq!(runs, 0, "{rule_list}: the code must not run");
        let (status, _) = results.first().expect("a tool result event");
        assert_eq!(status, "denied", "{rule_list}");
    }
}

#[tokio::test]
async fn without_a_sandbox_the_tool_is_absent() {
    let (orch, _) = build_customized("http://127.0.0.1:1", config(), |o| {
        register_run_code(&o.executor, None, &Default::default(), &Default::default());
        o
    })
    .await;

    assert!(
        orch.executor
            .list_tools()
            .iter()
            .all(|tool| tool.name() != "run-code")
    );
}
