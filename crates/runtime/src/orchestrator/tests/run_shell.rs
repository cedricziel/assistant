//! `run-shell` is registered only with a sandbox that has a shell, and has
//! permission rules apart from those of `bash` and `run-code`.

use std::sync::Arc;

use serde_json::json;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use assistant_core::types::agent::OrgConfig;
use assistant_core::types::conversation::{Interface, TurnIdentity};
use assistant_core::{CodeOutcome, CodeSandbox};
use assistant_test_support::ScriptedCodeSandbox;

use crate::register_run_shell;

use super::super::OrchestratorEvent;
use super::{build_customized, ollama_answer, ollama_tool_calls_with_args};

fn config() -> OrgConfig {
    let mut config = OrgConfig::default();
    config.memory.enabled = false;
    config
}

/// Run a scheduled turn whose LLM calls `tool` once. Returns the tool result
/// events and how often the sandbox ran.
async fn scheduled_turn(config: OrgConfig, tool: &str) -> (Vec<(String, String)>, usize) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ollama_tool_calls_with_args(&[(
                tool,
                json!({ "command": "echo 45" }),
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

    let sandbox = Arc::new(
        ScriptedCodeSandbox::new()
            .with_shell()
            .with_outcome(CodeOutcome {
                stdout: "45\n".into(),
                ..CodeOutcome::default()
            }),
    );
    let seam: Arc<dyn CodeSandbox> = sandbox.clone();
    let limits = config.permissions.limits.clone();
    let (orch, _) = build_customized(&server.uri(), config, |o| {
        register_run_shell(&o.executor, Some(seam), &limits);
        o
    })
    .await;

    let (tx, mut rx) = tokio::sync::mpsc::channel::<OrchestratorEvent>(64);
    orch.run_turn_with_tools_streaming(
        "count",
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
async fn a_scheduled_turn_with_no_configured_rules_runs_the_script() {
    let (results, runs) = scheduled_turn(config(), "run-shell").await;

    assert_eq!(runs, 1, "{results:?}");
    let (_, output) = results.first().expect("a tool result event");
    assert!(output.contains("45"), "{output}");
}

#[tokio::test]
async fn a_configured_deny_or_ask_rule_stops_it() {
    for rule_list in ["deny", "ask"] {
        let mut config = config();
        let rules = vec!["run-shell".parse().unwrap()];
        match rule_list {
            "deny" => config.permissions.deny = rules,
            _ => config.permissions.ask = rules,
        }

        let (results, runs) = scheduled_turn(config, "run-shell").await;

        assert_eq!(runs, 0, "{rule_list}: the script must not run");
        let (status, _) = results.first().expect("a tool result event");
        assert_eq!(status, "denied", "{rule_list}");
    }
}

#[tokio::test]
async fn rules_for_bash_and_run_code_do_not_apply() {
    let mut config = config();
    config.permissions.deny = vec!["bash".parse().unwrap(), "run-code".parse().unwrap()];

    let (results, runs) = scheduled_turn(config, "run-shell").await;

    assert_eq!(runs, 1, "{results:?}");
}

#[tokio::test]
async fn a_sandbox_without_a_shell_does_not_offer_the_tool() {
    let sandboxes: [Option<Arc<dyn CodeSandbox>>; 2] =
        [None, Some(Arc::new(ScriptedCodeSandbox::new()))];
    for sandbox in sandboxes {
        let (orch, _) = build_customized("http://127.0.0.1:1", config(), |o| {
            register_run_shell(&o.executor, sandbox, &Default::default());
            o
        })
        .await;

        assert!(
            orch.executor
                .list_tools()
                .iter()
                .all(|tool| tool.name() != "run-shell")
        );
    }
}
