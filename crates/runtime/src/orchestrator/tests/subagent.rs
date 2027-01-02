//! Subagent orchestrator integration tests:
//! `run_subagent`, conversation delegation, depth limit, tool filtering,
//! cancellation, LLM-error reporting.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use assistant_storage::{AgentStore, ConversationStore, PersonaStore as _};
use async_trait::async_trait;
use serde_json::{Value, json};
use uuid::Uuid;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use assistant_core::auth::AuthContext;
use assistant_core::types::agent::OrgConfig;
use assistant_core::types::conversation::{
    DEFAULT_MAX_AGENT_DEPTH, ExecutionContext, Interface, TurnIdentity,
};
use assistant_core::{AgentReportStatus, AgentSpawn, SubagentRunner, ToolHandler, ToolOutput};

use super::super::{OrchestratorEvent, SubmitTurn};
use super::{
    build, build_with_config, mount_answer, ollama_answer, ollama_thinking, ollama_tool_calls,
    ollama_tool_calls_with_args,
};

#[tokio::test]
async fn subagent_spawn_complete_round_trip() {
    let server = MockServer::start().await;

    // The subagent's LLM will return a final answer directly.
    mount_answer(&server, "subagent result").await;

    let (orch, storage) = build(&server.uri()).await;

    let spawn = AgentSpawn {
        agent_id: "test-agent-1".into(),
        task: "What is 2+2?".into(),
        system_prompt: None,
        model: None,
        allowed_tools: vec![],
        persona_bound: false,
        parent_conversation_id: None,
        parent_agent_id: None,
    };

    let report = orch.run_subagent(spawn, 0).await.unwrap();

    assert_eq!(report.status, AgentReportStatus::Completed);
    assert_eq!(report.content, "subagent result");

    // Verify lifecycle was recorded in the DB.
    let agent_store = storage.agent_store();
    let record = agent_store
        .get("test-agent-1")
        .await
        .unwrap()
        .expect("agent record should exist");
    assert_eq!(record.status, assistant_storage::AgentStatus::Completed);
    assert!(record.completed_at.is_some());
    assert_eq!(record.task, "What is 2+2?");
}

#[tokio::test]
async fn conversation_can_delegate_to_anonymous_subagent() {
    let server = MockServer::start().await;

    let task = "Search the web for rust async testing tips";

    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains("delegate anonymously"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ollama_tool_calls_with_args(&[(
                "agent",
                json!({"operations": [{
                    "action": "spawn",
                    "task": task,
                    "allowed_tools": ["web-search"]
                }]}),
            )])),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains(task))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer("research-result")))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains("research-result"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(ollama_answer("parent acknowledged anonymous result")),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let (orch, storage) = build(&server.uri()).await;
    let conv_id = Uuid::new_v4();

    let turn = orch
        .run_turn(
            "please delegate anonymously",
            conv_id,
            Interface::Cli,
            None,
            vec![],
            TurnIdentity::default(),
        )
        .await
        .unwrap();
    assert_eq!(turn.answer, "parent acknowledged anonymous result");

    let records = storage
        .agent_store()
        .list_by_parent_conversation(&conv_id.to_string())
        .await
        .unwrap();
    assert_eq!(records.len(), 1, "expected one delegated subagent record");
    assert_eq!(records[0].parent_conversation_id, conv_id.to_string());
    assert_eq!(records[0].parent_agent_id.as_deref(), Some("default"));

    let child_conv_id = Uuid::parse_str(&records[0].conversation_id).unwrap();
    let anonymous_scope = format!("anonymous::{}", records[0].id);
    let child_conv = storage
        .conversation_store_for_agent(&anonymous_scope)
        .get_conversation(child_conv_id)
        .await
        .unwrap()
        .expect("anonymous subagent conversation should be scoped to isolated persona");
    assert_eq!(child_conv.agent_id, anonymous_scope);

    let reqs = server.received_requests().await.unwrap();
    assert_eq!(
        reqs.len(),
        3,
        "expected parent->subagent->parent LLM call sequence"
    );
}

#[tokio::test]
async fn conversation_can_delegate_to_existing_agent_context() {
    let server = MockServer::start().await;

    let task = "Draft a launch blurb for next week";

    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains("use marketing"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ollama_tool_calls_with_args(&[(
                "agent",
                json!({"operations": [{
                    "action": "spawn",
                    "agent_id": "marketing",
                    "task": task
                }]}),
            )])),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains(task))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer("marketing-result")))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains("marketing-result"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(ollama_answer("parent acknowledged marketing result")),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let (orch, storage) = build(&server.uri()).await;
    storage
        .persona_store()
        .ensure_exists("default")
        .await
        .unwrap();
    storage
        .persona_store()
        .ensure_exists("marketing")
        .await
        .unwrap();

    let conv_id = Uuid::new_v4();
    let turn = orch
        .run_turn(
            "please use marketing",
            conv_id,
            Interface::Cli,
            None,
            vec![],
            TurnIdentity::default(),
        )
        .await
        .unwrap();
    assert_eq!(turn.answer, "parent acknowledged marketing result");

    let delegated = storage
        .agent_store()
        .list_by_parent_conversation(&conv_id.to_string())
        .await
        .unwrap();
    assert_eq!(delegated.len(), 1, "expected one delegated subagent record");
    assert_eq!(delegated[0].parent_conversation_id, conv_id.to_string());
    assert_eq!(delegated[0].parent_agent_id.as_deref(), Some("default"));

    let child_conv_id = Uuid::parse_str(&delegated[0].conversation_id).unwrap();
    let child_conv = storage
        .conversation_store_for_agent("marketing")
        .get_conversation(child_conv_id)
        .await
        .unwrap()
        .expect("persona-bound subagent conversation should be scoped to target persona");
    assert_eq!(child_conv.agent_id, "marketing");

    let marketing = storage
        .agent_store()
        .get("marketing")
        .await
        .unwrap()
        .expect("marketing subagent record should exist");
    assert_eq!(marketing.status, assistant_storage::AgentStatus::Completed);
    assert_eq!(marketing.task, task);
}

#[tokio::test]
async fn subagent_nesting_depth_limit_enforced() {
    let server = MockServer::start().await;
    mount_answer(&server, "should not reach here").await;

    let (orch, _) = build(&server.uri()).await;

    // Spawn at max depth — should be rejected.
    let spawn = AgentSpawn {
        agent_id: "deep-agent".into(),
        task: "too deep".into(),
        system_prompt: None,
        model: None,
        allowed_tools: vec![],
        persona_bound: false,
        parent_conversation_id: None,
        parent_agent_id: None,
    };

    let report = orch
        .run_subagent(spawn, DEFAULT_MAX_AGENT_DEPTH)
        .await
        .unwrap();

    assert_eq!(report.status, AgentReportStatus::Failed);
    assert!(
        report.content.contains("depth"),
        "error should mention depth: {}",
        report.content
    );

    // No LLM call should have been made.
    let reqs = server.received_requests().await.unwrap();
    assert!(
        reqs.is_empty(),
        "no LLM calls should be made when depth limit is exceeded"
    );
}

#[tokio::test]
async fn subagent_tool_filtering_restricts_tools() {
    let server = MockServer::start().await;

    // Subagent LLM tries to call "bash" which is NOT in the allowed list.
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_tool_calls(&["bash"])))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    // Second call returns final answer.
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer("done")))
        .mount(&server)
        .await;

    let (orch, _) = build(&server.uri()).await;

    let spawn = AgentSpawn {
        agent_id: "restricted-agent".into(),
        task: "try to use bash".into(),
        system_prompt: None,
        model: None,
        // Only allow file-read — bash should be rejected.
        allowed_tools: vec!["file-read".into()],
        persona_bound: false,
        parent_conversation_id: None,
        parent_agent_id: None,
    };

    let report = orch.run_subagent(spawn, 0).await.unwrap();

    // The subagent should still complete (the LLM got a rejection
    // observation and then returned a final answer).
    assert_eq!(report.status, AgentReportStatus::Completed);
    assert_eq!(report.content, "done");

    // Verify the first LLM call had the restricted tool set —
    // the request should only contain "file-read", not "bash".
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 2);
    let body: Value = serde_json::from_slice(&reqs[0].body).unwrap();
    let tool_names: Vec<String> = body["tools"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|t| t["function"]["name"].as_str().map(String::from))
        .collect();
    assert!(
        tool_names.contains(&"file-read".to_string()),
        "file-read should be in tool specs: {tool_names:?}"
    );
    assert!(
        !tool_names.contains(&"bash".to_string()),
        "bash should NOT be in tool specs: {tool_names:?}"
    );
}

#[tokio::test]
async fn subagent_cancellation_stops_loop() {
    let server = MockServer::start().await;

    // The subagent LLM returns tool calls indefinitely, so the subagent
    // would loop forever if not cancelled.
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(ollama_tool_calls(&["unknown-tool"]))
                // Add a small delay so the cancel has time to trigger
                .set_body_json(ollama_tool_calls(&["unknown-tool"])),
        )
        .mount(&server)
        .await;

    let (orch, storage) = build(&server.uri()).await;

    let spawn = AgentSpawn {
        agent_id: "cancel-me".into(),
        task: "infinite loop task".into(),
        system_prompt: None,
        model: None,
        allowed_tools: vec![],
        persona_bound: false,
        parent_conversation_id: None,
        parent_agent_id: None,
    };

    // Cancel the agent before it starts by pre-cancelling.
    // We can't easily cancel mid-loop in a unit test, but we can
    // test that the cancel_agent mechanism works by:
    // 1. Registering the token manually would require access to internals.
    // Instead, test cancel_agent returns false for unknown agents.
    let cancelled = orch.cancel_agent("nonexistent").await.unwrap();
    assert!(
        !cancelled,
        "cancelling nonexistent agent should return false"
    );

    // Test the actual cancellation flow: spawn in a task, cancel shortly after.
    let orch2 = orch.clone();
    let handle = tokio::spawn(async move { orch2.run_subagent(spawn, 0).await.unwrap() });

    // Give the subagent a moment to start and register the token.
    tokio::time::sleep(Duration::from_millis(50)).await;

    let cancelled = orch.cancel_agent("cancel-me").await.unwrap();
    assert!(cancelled, "should find and cancel the running agent");

    // Wait for the subagent to finish.
    let report = handle.await.unwrap();
    assert_eq!(
        report.status,
        AgentReportStatus::Cancelled,
        "subagent should report Cancelled status, got: {:?}",
        report.status
    );

    // Verify lifecycle recorded as cancelled.
    let agent_store = storage.agent_store();
    let record = agent_store
        .get("cancel-me")
        .await
        .unwrap()
        .expect("agent record should exist");
    assert_eq!(record.status, assistant_storage::AgentStatus::Cancelled);
}

#[tokio::test]
async fn subagent_llm_error_records_failed_status() {
    let server = MockServer::start().await;

    // LLM returns a 500 error.
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let (orch, storage) = build(&server.uri()).await;

    let spawn = AgentSpawn {
        agent_id: "error-agent".into(),
        task: "this will fail".into(),
        system_prompt: None,
        model: None,
        allowed_tools: vec![],
        persona_bound: false,
        parent_conversation_id: None,
        parent_agent_id: None,
    };

    let report = orch.run_subagent(spawn, 0).await.unwrap();

    assert_eq!(report.status, AgentReportStatus::Failed);
    assert!(report.content.contains("LLM error"));

    let agent_store = storage.agent_store();
    let record = agent_store
        .get("error-agent")
        .await
        .unwrap()
        .expect("agent record should exist");
    assert_eq!(record.status, assistant_storage::AgentStatus::Failed);
}
#[tokio::test]
async fn subagent_thinking_step_persisted_to_db() {
    let server = MockServer::start().await;

    // First call: LLM returns a thinking step (empty content + thinking field).
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_thinking("deep thought")))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    // Second call: LLM returns a normal final answer.
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer("done")))
        .mount(&server)
        .await;

    let (orch, storage) = build(&server.uri()).await;

    let spawn = AgentSpawn {
        agent_id: "thinking-agent".into(),
        task: "think about it".into(),
        system_prompt: None,
        model: None,
        allowed_tools: vec![],
        persona_bound: false,
        parent_conversation_id: None,
        parent_agent_id: None,
    };
    let anon_scope = format!("anonymous::{}", spawn.agent_id);

    let report = orch.run_subagent(spawn, 0).await.unwrap();
    assert_eq!(report.status, AgentReportStatus::Completed);

    // Retrieve the subagent's conversation_id from the agent record.
    let agent_store = storage.agent_store();
    let record = agent_store
        .get("thinking-agent")
        .await
        .unwrap()
        .expect("agent record should exist");
    let conv_id =
        Uuid::parse_str(&record.conversation_id).expect("conversation_id should be a valid UUID");

    // Load persisted messages and verify the thinking step is present.
    // Anonymous subagents (persona_bound: false) scope their conversation under
    // "anonymous::<agent_id>", so we must use the matching store to find messages.
    let conv_store = storage.conversation_store_for_agent(&anon_scope);
    let messages = conv_store.load_history(conv_id).await.unwrap();
    let thinking_msg = messages.iter().find(|m| m.content.contains("<think>"));
    assert!(
        thinking_msg.is_some(),
        "thinking step should be persisted to DB; messages: {:?}",
        messages.iter().map(|m| &m.content).collect::<Vec<_>>()
    );
    assert!(
        thinking_msg.unwrap().content.contains("deep thought"),
        "persisted thinking message should contain the thought text"
    );
}

#[tokio::test]
async fn subagent_max_iterations_returns_failed_status() {
    let server = MockServer::start().await;

    // LLM always returns tool calls, never a final answer.
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ollama_tool_calls(&["unknown-tool"])),
        )
        .mount(&server)
        .await;

    let mut config = OrgConfig::default();
    config.memory.enabled = false;
    config.llm.max_iterations = 2;
    let (orch, _) = build_with_config(&server.uri(), config).await;

    let spawn = AgentSpawn {
        agent_id: "loop-agent".into(),
        task: "infinite loop".into(),
        system_prompt: None,
        model: None,
        allowed_tools: vec![],
        persona_bound: false,
        parent_conversation_id: None,
        parent_agent_id: None,
    };

    let report = orch.run_subagent(spawn, 0).await.unwrap();

    assert_eq!(
        report.status,
        AgentReportStatus::Failed,
        "subagent should report Failed when max iterations reached"
    );
    assert!(
        report.content.contains("max iterations"),
        "error should mention max iterations: {}",
        report.content
    );
}

#[tokio::test]
async fn subagent_forwards_inner_events_to_parent_sink() {
    let server = MockServer::start().await;

    // The subagent's LLM returns a final answer directly.
    mount_answer(&server, "subagent done").await;

    let (orch, _storage) = build(&server.uri()).await;

    // Register a parent event sink keyed by a fake parent conversation_id.
    let parent_conv_id = Uuid::new_v4();
    let (parent_tx, mut parent_rx) =
        tokio::sync::mpsc::channel::<super::super::OrchestratorEvent>(128);
    orch.track_running_sink(parent_conv_id, &parent_tx).await;

    let spawn = AgentSpawn {
        agent_id: "streaming-sub".into(),
        task: "Say hello".into(),
        system_prompt: None,
        model: None,
        allowed_tools: vec![],
        persona_bound: false,
        parent_conversation_id: Some(parent_conv_id),
        parent_agent_id: None,
    };

    let report = orch.run_subagent(spawn, 0).await.unwrap();
    assert_eq!(report.status, AgentReportStatus::Completed);

    // Collect all events from the parent sink.
    let mut events = Vec::new();
    while let Ok(event) = parent_rx.try_recv() {
        events.push(event);
    }

    // Must contain SubagentStarted.
    assert!(
        events.iter().any(|e| matches!(
            e,
            super::super::OrchestratorEvent::SubagentStarted { agent_id, .. }
            if agent_id == "streaming-sub"
        )),
        "Expected SubagentStarted event, got: {:?}",
        events
    );

    // Must contain SubagentCompleted.
    assert!(
        events.iter().any(|e| matches!(
            e,
            super::super::OrchestratorEvent::SubagentCompleted { agent_id, status, .. }
            if agent_id == "streaming-sub" && status == "ok"
        )),
        "Expected SubagentCompleted event, got: {:?}",
        events
    );
}

/// A parent turn that spawns one subagent, which runs one tool and answers
/// after `child_delay`.
async fn mount_parent_and_child(server: &MockServer, child_tool: &str, child_delay: Duration) {
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains("PARENT-PROMPT"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ollama_tool_calls_with_args(&[(
                "agent",
                json!({"operations": [{"action": "spawn", "task": "CHILD-TASK"}]}),
            )])),
        )
        .up_to_n_times(1)
        .with_priority(1)
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains("PARENT-PROMPT"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer("parent done")))
        .with_priority(2)
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains("CHILD-TASK"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_tool_calls(&[child_tool])))
        .up_to_n_times(1)
        .with_priority(3)
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_string_contains("CHILD-TASK"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(child_delay)
                .set_body_json(ollama_answer("child answer")),
        )
        .with_priority(4)
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_worker_turn_streams_its_subagents_events_in_order() {
    let server = MockServer::start().await;
    mount_parent_and_child(&server, "list-skills", Duration::ZERO).await;
    let (orch, _storage) = build(&server.uri()).await;
    let worker = orch.clone();
    tokio::spawn(async move { worker.run_worker("test-worker").await });
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);

    tokio::time::timeout(
        Duration::from_secs(20),
        orch.submit_streaming(
            SubmitTurn::new("PARENT-PROMPT", Uuid::new_v4(), Interface::Web)
                .with_auth(&AuthContext::system()),
            tx,
        ),
    )
    .await
    .expect("the turn must finish")
    .expect("the turn must succeed");

    let mut seen = Vec::new();
    let mut ids = std::collections::HashSet::new();
    while let Some(event) = rx.recv().await {
        let (agent_id, label) = match event {
            OrchestratorEvent::SubagentStarted { agent_id, task } => {
                (agent_id, format!("started {task}"))
            }
            OrchestratorEvent::SubagentEvent { agent_id, inner } => match *inner {
                OrchestratorEvent::Token(text) => (agent_id, format!("token {text}")),
                OrchestratorEvent::ToolResult { tool_name, .. } => {
                    (agent_id, format!("tool {tool_name}"))
                }
                _ => continue,
            },
            OrchestratorEvent::SubagentCompleted {
                agent_id, status, ..
            } => (agent_id, format!("completed {status}")),
            _ => continue,
        };
        ids.insert(agent_id);
        seen.push(label);
    }
    assert_eq!(
        seen,
        [
            "started CHILD-TASK",
            "tool list-skills",
            "token child answer",
            "completed ok"
        ]
    );
    assert_eq!(ids.len(), 1, "one subagent, one id: {ids:?}");
}

#[tokio::test]
async fn cancelling_a_turn_cancels_its_running_subagent() {
    let server = MockServer::start().await;
    mount_parent_and_child(&server, "list-skills", Duration::from_secs(9)).await;
    let (orch, storage) = build(&server.uri()).await;
    let worker = orch.clone();
    tokio::spawn(async move { worker.run_worker("test-worker").await });
    let conversation_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    let submitter = orch.clone();
    tokio::spawn(async move {
        let turn = SubmitTurn::new("PARENT-PROMPT", conversation_id, Interface::Web)
            .with_auth(&AuthContext::system())
            .with_request_id(run_id);
        let _ = submitter.submit_streaming(turn, tx).await;
    });
    let agents = storage.agent_store();
    let children = || async {
        agents
            .list_by_parent_conversation(&conversation_id.to_string())
            .await
            .unwrap()
    };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    while children().await.is_empty() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "no subagent started"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    orch.cancel_turn(run_id).await;

    while children().await[0].status != assistant_storage::AgentStatus::Cancelled {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the subagent still shows as {:?}",
            children().await[0].status
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(children().await[0].completed_at.is_some());
    assert!(
        orch.agent_cancellations.read().await.is_empty(),
        "a cancelled subagent must not stay registered"
    );
    while rx.recv().await.is_some() {}
}

#[tokio::test]
async fn terminating_a_finished_subagent_leaves_its_result_alone() {
    let server = MockServer::start().await;
    let (orch, storage) = build(&server.uri()).await;
    let agents = storage.agent_store();
    agents
        .create("late", None, "parent", "child", "task", 1)
        .await
        .unwrap();
    agents
        .complete(
            "late",
            assistant_storage::AgentStatus::Completed,
            Some("the answer"),
        )
        .await
        .unwrap();
    let token = tokio_util::sync::CancellationToken::new();
    orch.agent_cancellations
        .write()
        .await
        .insert("late".into(), token.clone());

    // Finished, its clean-up still to come.
    orch.cancel_agent("late").await.unwrap();
    let agent = agents.get("late").await.unwrap().unwrap();
    assert_eq!(agent.status, assistant_storage::AgentStatus::Completed);
    assert_eq!(agent.result_summary.as_deref(), Some("the answer"));

    token.cancel();
    assert!(
        !orch.cancel_agent("late").await.unwrap(),
        "a run that is over cannot be cancelled"
    );
}

#[tokio::test]
async fn a_subagents_own_subagents_report_to_the_turn() {
    let server = MockServer::start().await;
    let spawn_leaf = json!({"operations": [{"action": "spawn", "task": "LEAF-TASK"}]});
    for (priority, text, reply, times) in [
        (
            1,
            "MIDDLE-TASK",
            ollama_tool_calls_with_args(&[("agent", spawn_leaf)]),
            1,
        ),
        (2, "MIDDLE-TASK", ollama_answer("middle answer"), 9),
        (3, "LEAF-TASK", ollama_answer("leaf answer"), 9),
    ] {
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .and(body_string_contains(text))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .up_to_n_times(times)
            .with_priority(priority)
            .mount(&server)
            .await;
    }
    let (orch, _storage) = build(&server.uri()).await;
    let conversation_id = Uuid::new_v4();
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    orch.track_running_sink(conversation_id, &tx).await;

    let spawn = AgentSpawn {
        agent_id: "middle".into(),
        task: "MIDDLE-TASK".into(),
        system_prompt: None,
        model: None,
        allowed_tools: vec![],
        persona_bound: false,
        parent_conversation_id: Some(conversation_id),
        parent_agent_id: None,
    };
    orch.run_subagent(spawn, 0).await.unwrap();

    let mut started = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let OrchestratorEvent::SubagentStarted { task, .. } = event {
            started.push(task);
        }
    }
    assert_eq!(started, ["MIDDLE-TASK", "LEAF-TASK"]);
}

/// A tool that keeps something open per conversation, as `browser` does.
#[derive(Default)]
struct KeepsOpen {
    /// Never finish a call.
    hangs: bool,
    used: Mutex<Vec<Uuid>>,
    ended: Mutex<Vec<Uuid>>,
}

impl KeepsOpen {
    fn used(&self) -> Vec<Uuid> {
        self.used.lock().unwrap().clone()
    }

    fn ended(&self) -> Vec<Uuid> {
        self.ended.lock().unwrap().clone()
    }

    /// The conversation of the first call, once there is one.
    async fn first_used(&self) -> Uuid {
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                if let Some(id) = self.used().first() {
                    return *id;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the tool must be called")
    }
}

#[async_trait]
impl ToolHandler for KeepsOpen {
    fn name(&self) -> &str {
        "keeps-open"
    }

    fn description(&self) -> &str {
        "keeps something open"
    }

    fn params_schema(&self) -> Value {
        json!({"type": "object", "properties": {}})
    }

    async fn run(
        &self,
        _params: HashMap<String, Value>,
        ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        self.used.lock().unwrap().push(ctx.conversation_id);
        if self.hangs {
            std::future::pending::<()>().await;
        }
        Ok(ToolOutput::success("open"))
    }

    fn conversation_ended(&self, conversation_id: Uuid) {
        self.ended.lock().unwrap().push(conversation_id);
    }
}

#[tokio::test]
async fn tools_learn_that_a_subagents_conversation_ended_however_it_ended() {
    let answer = || ResponseTemplate::new(200).set_body_json(ollama_answer("done"));
    let more_calls =
        || ResponseTemplate::new(200).set_body_json(ollama_tool_calls(&["keeps-open"]));
    let slow = more_calls().set_delay(Duration::from_millis(500));
    for (ending, persona_bound, reply, status) in [
        ("answer", false, answer(), AgentReportStatus::Completed),
        (
            "persona answer",
            true,
            answer(),
            AgentReportStatus::Completed,
        ),
        (
            "LLM failure",
            false,
            ResponseTemplate::new(500),
            AgentReportStatus::Failed,
        ),
        (
            "iteration limit",
            false,
            more_calls(),
            AgentReportStatus::Failed,
        ),
        ("terminate", false, slow, AgentReportStatus::Cancelled),
    ] {
        let server = MockServer::start().await;
        Mock::given(path("/api/chat"))
            .respond_with(more_calls())
            .up_to_n_times(1)
            .with_priority(1)
            .mount(&server)
            .await;
        Mock::given(path("/api/chat"))
            .respond_with(reply)
            .with_priority(2)
            .mount(&server)
            .await;
        let mut config = OrgConfig::default();
        config.memory.enabled = false;
        config.llm.max_iterations = 3;
        super::allow_all_tools(&mut config);
        let (orch, _storage) = build_with_config(&server.uri(), config).await;
        let tool = Arc::new(KeepsOpen::default());
        orch.executor.register_ambient_tool(tool.clone());

        let spawn = AgentSpawn {
            agent_id: "child".into(),
            task: "task".into(),
            system_prompt: None,
            model: None,
            allowed_tools: vec![],
            persona_bound,
            parent_conversation_id: None,
            parent_agent_id: None,
        };
        let runner = orch.clone();
        let run = tokio::spawn(async move { runner.run_subagent(spawn, 0).await.unwrap() });
        let conversation_id = tool.first_used().await;
        if ending == "terminate" {
            assert!(tool.ended().is_empty(), "the run is still going");
            assert!(orch.cancel_agent("child").await.unwrap());
        }

        assert_eq!(run.await.unwrap().status, status, "{ending}");
        assert_eq!(tool.ended(), [conversation_id], "{ending}");
    }
}

#[tokio::test]
async fn cancelling_a_turn_ends_its_subagents_conversation_but_not_its_own() {
    let server = MockServer::start().await;
    mount_parent_and_child(&server, "keeps-open", Duration::ZERO).await;
    let (orch, _storage) = build(&server.uri()).await;
    let tool = Arc::new(KeepsOpen {
        hangs: true,
        ..Default::default()
    });
    orch.executor.register_ambient_tool(tool.clone());
    let worker = orch.clone();
    tokio::spawn(async move { worker.run_worker("test-worker").await });
    let run_id = Uuid::new_v4();
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    let submitter = orch.clone();
    tokio::spawn(async move {
        let turn = SubmitTurn::new("PARENT-PROMPT", Uuid::new_v4(), Interface::Web)
            .with_auth(&AuthContext::system())
            .with_request_id(run_id);
        let _ = submitter.submit_streaming(turn, tx).await;
    });
    let child = tool.first_used().await;
    assert!(tool.ended().is_empty(), "the subagent is still running");

    orch.cancel_turn(run_id).await;

    while rx.recv().await.is_some() {}
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    while tool.ended().is_empty() {
        assert!(tokio::time::Instant::now() < deadline, "nothing ended");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(tool.ended(), [child]);
}

#[tokio::test]
async fn a_finished_turn_does_not_end_its_conversation() {
    let server = MockServer::start().await;
    Mock::given(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_tool_calls(&["keeps-open"])))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    mount_answer(&server, "done").await;
    let (orch, _storage) = build(&server.uri()).await;
    let tool = Arc::new(KeepsOpen::default());
    orch.executor.register_ambient_tool(tool.clone());
    let conversation_id = Uuid::new_v4();

    orch.run_turn(
        "hi",
        conversation_id,
        Interface::Cli,
        None,
        vec![],
        TurnIdentity::default(),
    )
    .await
    .unwrap();

    assert_eq!(tool.used(), [conversation_id]);
    assert!(tool.ended().is_empty());
}
