//! Tool calls a running tool makes through the turn's [`NestedToolCaller`].
//!
//! `probe` stands in for `run-code`: it calls the caller from a spawned task,
//! as the sandbox engine does, and records what came back.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use assistant_core::identity::UserId;
use assistant_core::nested_tools::{NestedToolCaller, NestedToolError};
use assistant_core::tool::{ToolHandler, ToolOutput, TurnScope, TurnToolSource};
use assistant_core::types::agent::OrgConfig;
use assistant_core::types::conversation::{ExecutionContext, Interface, TurnIdentity};
use assistant_core::{AgentSpawn, SubagentRunner};
use assistant_storage::{InMemoryToolPermissionRuleStore, RuleEffect, ToolPermissionRuleStore};

use crate::interaction::ToolCallScope;
use crate::orchestrator::{
    ConfirmationAnswer, ConfirmationCallback, ConfirmationRequest, Orchestrator,
};
use crate::user_rules::StoredUserRules;

use super::{build_customized, ollama_answer, ollama_tool_calls_with_args};

type CallResult = Result<Value, NestedToolError>;

/// What `probe` saw on one run. `None` when it got no caller.
#[derive(Default)]
struct Seen {
    listed: Vec<String>,
    results: Vec<CallResult>,
    caller: Option<Arc<dyn NestedToolCaller>>,
}

#[derive(Default)]
struct Probe {
    runs: Mutex<Vec<Option<Seen>>>,
}

#[async_trait]
impl ToolHandler for Probe {
    fn name(&self) -> &str {
        "probe"
    }

    fn description(&self) -> &str {
        "calls another tool"
    }

    fn params_schema(&self) -> Value {
        json!({"type": "object"})
    }

    async fn run(
        &self,
        params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        let seen = match ToolCallScope::current().and_then(|s| s.nested_tools) {
            None => None,
            Some(caller) => {
                let tool = params["tool"].as_str().unwrap().to_owned();
                let times = params.get("times").and_then(Value::as_u64).unwrap_or(1);
                let task = tokio::spawn(async move {
                    let listed = caller.tools().into_iter().map(|t| t.code_name).collect();
                    let mut results = Vec::new();
                    for _ in 0..times {
                        results.push(caller.call(&tool, Map::new()).await);
                    }
                    Seen {
                        listed,
                        results,
                        caller: Some(caller),
                    }
                });
                Some(task.await?)
            }
        };
        self.runs.lock().unwrap().push(seen);
        Ok(ToolOutput::success("probed"))
    }
}

/// A tool for `probe` to call.
struct Target {
    name: &'static str,
    callable: bool,
    output: fn() -> ToolOutput,
    runs: AtomicUsize,
    /// Whether each run's scope offered a caller; `None` without a scope.
    saw_caller: Mutex<Vec<Option<bool>>>,
}

impl Target {
    fn new(name: &'static str) -> Arc<Self> {
        Self::with(name, true, || ToolOutput::success("echoed"))
    }

    fn with(name: &'static str, callable: bool, output: fn() -> ToolOutput) -> Arc<Self> {
        Arc::new(Self {
            name,
            callable,
            output,
            runs: AtomicUsize::new(0),
            saw_caller: Mutex::default(),
        })
    }

    fn runs(&self) -> usize {
        self.runs.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ToolHandler for Target {
    fn name(&self) -> &str {
        self.name
    }

    fn description(&self) -> &str {
        "a target"
    }

    fn params_schema(&self) -> Value {
        json!({"type": "object"})
    }

    fn callable_from_code(&self) -> bool {
        self.callable
    }

    async fn run(
        &self,
        _params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let saw = ToolCallScope::current().map(|s| s.nested_tools.is_some());
        self.saw_caller.lock().unwrap().push(saw);
        Ok((self.output)())
    }
}

/// Records which tools it was asked about, and answers allow.
#[derive(Default)]
struct Asked {
    calls: Mutex<Vec<(String, Option<String>)>>,
}

#[async_trait]
impl ConfirmationCallback for Asked {
    async fn confirm(&self, req: ConfirmationRequest<'_>) -> ConfirmationAnswer {
        self.calls.lock().unwrap().push((
            req.tool_name.to_owned(),
            req.tool_call_id.map(str::to_owned),
        ));
        ConfirmationAnswer::AllowOnce
    }
}

#[derive(Debug, Clone, Copy)]
enum Turn {
    Web,
    Messenger,
    SubagentProcess,
}

const EVERY_TURN: [Turn; 3] = [Turn::Web, Turn::Messenger, Turn::SubagentProcess];

struct Setup {
    allow: &'static [&'static str],
    deny: &'static [&'static str],
    max_calls: usize,
    targets: Vec<Arc<Target>>,
    identity_user: Option<&'static str>,
    allowed_tools: Vec<String>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            allow: &["*"],
            deny: &[],
            max_calls: 100,
            targets: Vec::new(),
            identity_user: None,
            allowed_tools: Vec::new(),
        }
    }
}

fn config(setup: &Setup) -> OrgConfig {
    let mut config = OrgConfig::default();
    config.memory.enabled = false;
    let rules = |list: &[&str]| list.iter().map(|r| r.parse().unwrap()).collect();
    config.permissions.allow = rules(setup.allow);
    config.permissions.deny = rules(setup.deny);
    config.permissions.limits.code_max_tool_calls = setup.max_calls;
    config
}

/// Run one turn whose only tool call is `probe` with `args`.
async fn run_probe(
    turn: Turn,
    setup: &Setup,
    args: Value,
    customize: impl FnOnce(Orchestrator) -> Orchestrator,
) -> Seen {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(ollama_tool_calls_with_args(&[("probe", args)])),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer("done")))
        .mount(&server)
        .await;

    let (orch, _) = build_customized(&server.uri(), config(setup), customize).await;
    let probe = Arc::new(Probe::default());
    orch.executor.register_ambient_tool(probe.clone());
    for target in &setup.targets {
        orch.executor.register_ambient_tool(target.clone());
    }

    let mut identity = TurnIdentity {
        user_id: setup.identity_user.map(|u| UserId(u.into())),
        ..Default::default()
    };
    match turn {
        Turn::Web => {
            identity.interactive = true;
            let (tx, _rx) = tokio::sync::mpsc::channel(64);
            orch.run_turn_streaming(
                "do it",
                Uuid::new_v4(),
                Interface::Web,
                tx,
                None,
                vec![],
                identity,
            )
            .await
            .unwrap();
        }
        Turn::Messenger => {
            orch.run_turn_with_tools(
                "do it",
                Uuid::new_v4(),
                Interface::Slack,
                vec![],
                None,
                vec![],
                vec![],
                identity,
            )
            .await
            .unwrap();
        }
        Turn::SubagentProcess => {
            let spawn = AgentSpawn {
                agent_id: "nested-probe".into(),
                task: "do it".into(),
                system_prompt: None,
                model: None,
                allowed_tools: setup.allowed_tools.clone(),
                persona_bound: false,
                parent_conversation_id: None,
                parent_agent_id: None,
            };
            orch.run_subagent(spawn, 0).await.unwrap();
        }
    }

    let seen = probe.runs.lock().unwrap().pop().expect("probe ran");
    seen.expect("probe was given a caller")
}

fn call(tool: &str) -> Value {
    json!({ "tool": tool })
}

fn denial(result: &CallResult) -> &str {
    match result {
        Err(NestedToolError::Denied(reason)) => reason,
        other => panic!("expected a denial, got {other:?}"),
    }
}

#[tokio::test]
async fn an_allowed_nested_call_runs_on_every_turn() {
    for turn in EVERY_TURN {
        let target = Target::new("nested-echo");
        let setup = Setup {
            targets: vec![target.clone()],
            ..Default::default()
        };
        let seen = run_probe(turn, &setup, call("nested_echo"), |o| o).await;

        assert_eq!(seen.results, [Ok(json!("echoed"))], "{turn:?}");
        assert_eq!(target.runs(), 1, "{turn:?}");
        assert_eq!(
            *target.saw_caller.lock().unwrap(),
            [Some(false)],
            "a nested tool gets no caller of its own: {turn:?}"
        );
    }
}

#[tokio::test]
async fn a_deny_rule_stops_a_nested_call_on_every_turn() {
    for turn in EVERY_TURN {
        let target = Target::new("nested-echo");
        let setup = Setup {
            deny: &["nested-echo"],
            targets: vec![target.clone()],
            ..Default::default()
        };
        let seen = run_probe(turn, &setup, call("nested_echo"), |o| o).await;

        let reason = denial(&seen.results[0]);
        assert!(reason.contains("Permission denied"), "{turn:?}: {reason}");
        assert_eq!(target.runs(), 0, "{turn:?}");
    }
}

#[tokio::test]
async fn an_undecided_nested_call_asks_on_a_web_turn_and_is_denied_unattended() {
    for turn in EVERY_TURN {
        let target = Target::new("nested-echo");
        let asked = Arc::new(Asked::default());
        let setup = Setup {
            allow: &["probe"],
            targets: vec![target.clone()],
            ..Default::default()
        };
        let callback = asked.clone();
        let seen = run_probe(turn, &setup, call("nested_echo"), |o| {
            o.with_confirmation_callback(callback)
        })
        .await;

        let calls = asked.calls.lock().unwrap();
        match turn {
            Turn::Web => {
                assert_eq!(seen.results, [Ok(json!("echoed"))]);
                assert_eq!(calls.len(), 1, "only the nested call is undecided");
                assert_eq!(calls[0].0, "nested-echo");
                assert!(calls[0].1.is_some(), "keyed to the outer call");
            }
            Turn::Messenger | Turn::SubagentProcess => {
                let reason = denial(&seen.results[0]);
                assert!(reason.contains("cannot prompt"), "{turn:?}: {reason}");
                assert!(calls.is_empty(), "{turn:?}");
                assert_eq!(target.runs(), 0, "{turn:?}");
            }
        }
    }
}

#[tokio::test]
async fn the_turns_allowed_tools_limit_what_code_may_call() {
    let target = Target::new("nested-echo");
    let setup = Setup {
        targets: vec![target.clone()],
        allowed_tools: vec!["probe".into(), "file-read".into()],
        ..Default::default()
    };
    let seen = run_probe(Turn::SubagentProcess, &setup, call("nested_echo"), |o| o).await;

    assert_eq!(seen.listed, ["file_read"]);
    assert_eq!(
        seen.results,
        [Err(NestedToolError::Unknown("nested_echo".into()))]
    );
    assert_eq!(target.runs(), 0);
}

#[tokio::test]
async fn only_opted_in_tools_are_callable_and_run_code_never_is() {
    for (name, code_name, callable) in [
        ("plain-tool", "plain_tool", false),
        ("run-code", "run_code", true),
        ("run-shell", "run_shell", true),
    ] {
        let target = Target::with(name, callable, || ToolOutput::success("ran"));
        let setup = Setup {
            targets: vec![target.clone()],
            ..Default::default()
        };
        let seen = run_probe(Turn::Web, &setup, call(code_name), |o| o).await;

        assert!(!seen.listed.iter().any(|n| n == code_name), "{name}");
        assert_eq!(
            seen.results,
            [Err(NestedToolError::Unknown(code_name.into()))],
            "{name}"
        );
        assert_eq!(target.runs(), 0, "{name}");
    }
}

/// Gives every turn one tool that is in no registry.
struct OverlaySource(Arc<Target>);

#[async_trait]
impl TurnToolSource for OverlaySource {
    async fn tools_for_turn(&self, _scope: &TurnScope<'_>) -> Vec<Arc<dyn ToolHandler>> {
        vec![self.0.clone()]
    }
}

#[tokio::test]
async fn a_tool_of_this_turn_only_is_callable() {
    let target = Target::new("mine-only");
    let source = Arc::new(OverlaySource(target.clone()));
    let seen = run_probe(Turn::Web, &Setup::default(), call("mine_only"), |o| {
        o.with_turn_tool_source(source, "org", "space")
    })
    .await;

    assert!(seen.listed.iter().any(|n| n == "mine_only"));
    assert_eq!(seen.results, [Ok(json!("echoed"))]);
    assert_eq!(target.runs(), 1);
}

#[tokio::test]
async fn nested_calls_use_the_turns_own_identity() {
    let store = Arc::new(InMemoryToolPermissionRuleStore::new());
    for (user, rule) in [
        ("alice", "probe"),
        ("alice", "nested-echo"),
        ("bob", "probe"),
    ] {
        store
            .upsert(user, RuleEffect::Allow, rule, None)
            .await
            .unwrap();
    }
    for (user, allowed) in [("alice", true), ("bob", false)] {
        let target = Target::new("nested-echo");
        let setup = Setup {
            allow: &[],
            targets: vec![target.clone()],
            identity_user: Some(user),
            ..Default::default()
        };
        let rules = Arc::new(StoredUserRules::new(store.clone()));
        let seen = run_probe(Turn::Messenger, &setup, call("nested_echo"), |o| {
            o.with_user_rules(rules)
        })
        .await;

        assert_eq!(seen.results[0].is_ok(), allowed, "{user}");
        assert_eq!(target.runs(), usize::from(allowed), "{user}");
    }
}

#[tokio::test]
async fn calls_above_the_limit_do_not_run() {
    let target = Target::new("nested-echo");
    let setup = Setup {
        max_calls: 2,
        targets: vec![target.clone()],
        ..Default::default()
    };
    let args = json!({"tool": "nested_echo", "times": 3});
    let seen = run_probe(Turn::Web, &setup, args, |o| o).await;

    assert_eq!(seen.results[2], Err(NestedToolError::CallLimit(2)));
    assert_eq!(target.runs(), 2);
}

#[tokio::test]
async fn a_tool_error_carries_the_tools_text() {
    let target = Target::with("nested-echo", true, || ToolOutput::error("disk on fire"));
    let setup = Setup {
        targets: vec![target],
        ..Default::default()
    };
    let seen = run_probe(Turn::Web, &setup, call("nested_echo"), |o| o).await;

    assert_eq!(
        seen.results,
        [Err(NestedToolError::Failed("disk on fire".into()))]
    );
}

#[tokio::test]
async fn only_mcp_tools_return_their_structured_data() {
    let output = || ToolOutput::success("as text").with_data(json!({"celsius": 21}));
    for (name, code_name, expected) in [
        ("mcp__w__get", "mcp__w__get", json!({"celsius": 21})),
        ("nested-echo", "nested_echo", json!("as text")),
    ] {
        let setup = Setup {
            targets: vec![Target::with(name, true, output)],
            ..Default::default()
        };
        let seen = run_probe(Turn::Web, &setup, call(code_name), |o| o).await;

        assert_eq!(seen.results, [Ok(expected)], "{name}");
    }
}

#[tokio::test]
async fn a_caller_kept_past_its_tool_call_runs_nothing() {
    let target = Target::new("nested-echo");
    let setup = Setup {
        targets: vec![target.clone()],
        ..Default::default()
    };
    let seen = run_probe(Turn::Web, &setup, call("nested_echo"), |o| o).await;

    let caller = seen.caller.expect("probe kept the caller");
    let late = caller.call("nested_echo", Map::new()).await;

    denial(&late);
    assert_eq!(target.runs(), 1);
}

#[tokio::test]
async fn a_tool_run_outside_a_turn_gets_no_caller() {
    let (orch, _) = build_customized("http://127.0.0.1:1", config(&Setup::default()), |o| o).await;
    let probe = Arc::new(Probe::default());
    orch.executor.register_ambient_tool(probe.clone());
    let ctx = ExecutionContext {
        conversation_id: Uuid::new_v4(),
        agent_id: "direct".into(),
        turn: 0,
        interface: Interface::Mcp,
        interactive: false,
        run_id: None,
        allowed_tools: None,
        depth: 0,
        user_id: None,
        org_id: None,
        space_id: None,
    };

    orch.executor
        .execute("probe", HashMap::new(), &ctx)
        .await
        .unwrap();

    assert!(matches!(probe.runs.lock().unwrap().as_slice(), [None]));
}

#[tokio::test]
async fn a_subagent_process_does_not_inherit_the_spawning_calls_caller() {
    let server = MockServer::start().await;
    for response in [
        ollama_tool_calls_with_args(&[("agent-spawn", json!({"task": "probe it"}))]),
        ollama_tool_calls_with_args(&[("probe", call("nested_echo"))]),
    ] {
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(ResponseTemplate::new(200).set_body_json(response))
            .up_to_n_times(1)
            .mount(&server)
            .await;
    }
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ollama_answer("done")))
        .mount(&server)
        .await;

    // The web turn could ask about the nested call; its subagent cannot.
    let setup = Setup {
        allow: &["agent-spawn", "probe"],
        ..Default::default()
    };
    let asked = Arc::new(Asked::default());
    let callback = asked.clone();
    let (orch, _) = build_customized(&server.uri(), config(&setup), |o| {
        o.with_confirmation_callback(callback)
    })
    .await;
    let probe = Arc::new(Probe::default());
    let target = Target::new("nested-echo");
    orch.executor.register_ambient_tool(probe.clone());
    orch.executor.register_ambient_tool(target.clone());

    let identity = TurnIdentity {
        interactive: true,
        ..Default::default()
    };
    orch.run_turn(
        "do it",
        Uuid::new_v4(),
        Interface::Web,
        None,
        vec![],
        identity,
    )
    .await
    .unwrap();

    let seen = probe.runs.lock().unwrap().pop().flatten().expect("caller");
    let reason = denial(&seen.results[0]);
    assert!(reason.contains("cannot prompt"), "{reason}");
    assert!(asked.calls.lock().unwrap().is_empty());
    assert_eq!(target.runs(), 0);
}
