//! Tool calls a running tool makes through the turn's [`NestedToolCaller`].
//!
//! `probe` stands in for `run-code`: it calls the caller from a spawned task,
//! as the sandbox engine does, and records what came back.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use tokio::sync::{Notify, Semaphore, mpsc};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use assistant_core::identity::UserId;
use assistant_core::nested_tools::{NestedToolCaller, NestedToolError};
use assistant_core::permission::{UserRuleSource, UserRules};
use assistant_core::tool::{ToolHandler, ToolOutput, TurnScope, TurnToolSource};
use assistant_core::types::agent::OrgConfig;
use assistant_core::types::conversation::{ExecutionContext, Interface, TurnIdentity};
use assistant_core::{AgentSpawn, SubagentRunner};
use assistant_storage::{
    InMemoryInteractionStore, InMemoryToolPermissionRuleStore, InteractionStore, RuleEffect,
    ToolPermissionRuleStore,
};

use crate::interaction::{
    InteractionBroker, InteractionKinds, InteractiveConfirmation, ToolCallScope,
};
use crate::orchestrator::{
    ConfirmationAnswer, ConfirmationCallback, ConfirmationRequest, Orchestrator, OrchestratorEvent,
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

/// Keeps a tool, or a lookup, from finishing until the test releases it.
struct Hold {
    started: Notify,
    release: Semaphore,
    completed: AtomicUsize,
}

impl Hold {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            started: Notify::new(),
            release: Semaphore::new(0),
            completed: AtomicUsize::new(0),
        })
    }

    async fn wait(&self) {
        self.started.notify_one();
        let _permit = self.release.acquire().await;
        self.completed.fetch_add(1, Ordering::SeqCst);
    }

    fn release(&self) {
        self.release.add_permits(1);
    }
}

#[derive(Default)]
struct Probe {
    runs: Mutex<Vec<Option<Seen>>>,
    /// With `detach`: what tells that the call is under way, and the call.
    detach_after: OnceLock<Arc<Hold>>,
    detached: Mutex<Option<JoinHandle<CallResult>>>,
    /// Run between listing the tools and calling one.
    after_listing: OnceLock<Arc<dyn Fn() + Send + Sync>>,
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
                // `return` leaves the call running; `stay` never returns.
                if let Some(mode) = params.get("detach") {
                    let call = tokio::spawn(async move { caller.call(&tool, Map::new()).await });
                    *self.detached.lock().unwrap() = Some(call);
                    self.detach_after.get().unwrap().started.notified().await;
                    if mode == "stay" {
                        std::future::pending::<()>().await;
                    }
                    return Ok(ToolOutput::success("left it running"));
                }
                let after_listing = self.after_listing.get().cloned();
                let times = params.get("times").and_then(Value::as_u64).unwrap_or(1);
                let task = tokio::spawn(async move {
                    let listed = caller.tools().into_iter().map(|t| t.code_name).collect();
                    if let Some(hook) = after_listing {
                        hook();
                    }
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
    rich_client: bool,
    hold: Option<Arc<Hold>>,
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
        Arc::new(Self::plain(name, callable, output))
    }

    fn held(name: &'static str, hold: &Arc<Hold>) -> Arc<Self> {
        let mut target = Self::plain(name, true, || ToolOutput::success("echoed"));
        target.hold = Some(hold.clone());
        Arc::new(target)
    }

    fn rich_client(name: &'static str) -> Arc<Self> {
        let mut target = Self::plain(name, true, || ToolOutput::success("shown"));
        target.rich_client = true;
        Arc::new(target)
    }

    fn plain(name: &'static str, callable: bool, output: fn() -> ToolOutput) -> Self {
        Self {
            name,
            callable,
            rich_client: false,
            hold: None,
            output,
            runs: AtomicUsize::new(0),
            saw_caller: Mutex::default(),
        }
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

    fn requires_rich_client(&self) -> bool {
        self.rich_client
    }

    async fn run(
        &self,
        _params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let saw = ToolCallScope::current().map(|s| s.nested_tools.is_some());
        self.saw_caller.lock().unwrap().push(saw);
        if let Some(hold) = &self.hold {
            hold.wait().await;
        }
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
    /// Tools the messenger turn brings itself.
    extensions: Vec<Arc<Target>>,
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
            extensions: Vec::new(),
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

/// A turn whose only tool call is `probe` with the given arguments.
struct Stage {
    orch: Arc<Orchestrator>,
    probe: Arc<Probe>,
    extensions: Vec<Arc<dyn ToolHandler>>,
    identity_user: Option<&'static str>,
    allowed_tools: Vec<String>,
    conversation_id: Uuid,
    _server: MockServer,
}

impl Stage {
    async fn new(
        setup: &Setup,
        args: Value,
        customize: impl FnOnce(Orchestrator) -> Orchestrator,
    ) -> Self {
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
        Self {
            orch,
            probe,
            extensions: setup
                .extensions
                .iter()
                .map(|t| t.clone() as Arc<dyn ToolHandler>)
                .collect(),
            identity_user: setup.identity_user,
            allowed_tools: setup.allowed_tools.clone(),
            conversation_id: Uuid::new_v4(),
            _server: server,
        }
    }

    /// Run the turn. A web turn returns its event stream.
    async fn run(&self, turn: Turn) -> Option<mpsc::Receiver<OrchestratorEvent>> {
        let mut identity = TurnIdentity {
            user_id: self.identity_user.map(|u| UserId(u.into())),
            ..Default::default()
        };
        match turn {
            Turn::Web => {
                identity.interactive = true;
                identity.run_id = Some(Uuid::new_v4());
                let (tx, rx) = mpsc::channel(64);
                self.orch
                    .run_turn_streaming(
                        "do it",
                        self.conversation_id,
                        Interface::Web,
                        tx,
                        None,
                        vec![],
                        identity,
                    )
                    .await
                    .unwrap();
                return Some(rx);
            }
            Turn::Messenger => {
                self.orch
                    .run_turn_with_tools(
                        "do it",
                        self.conversation_id,
                        Interface::Slack,
                        self.extensions.clone(),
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
                    allowed_tools: self.allowed_tools.clone(),
                    persona_bound: false,
                    parent_conversation_id: None,
                    parent_agent_id: None,
                };
                self.orch.run_subagent(spawn, 0).await.unwrap();
            }
        }
        None
    }

    fn seen(&self) -> Seen {
        let seen = self.probe.runs.lock().unwrap().pop().expect("probe ran");
        seen.expect("probe was given a caller")
    }

    fn detached(&self) -> JoinHandle<CallResult> {
        let detached = self.probe.detached.lock().unwrap().take();
        detached.expect("probe left a call running")
    }
}

/// Run one turn whose only tool call is `probe` with `args`.
async fn run_probe(
    turn: Turn,
    setup: &Setup,
    args: Value,
    customize: impl FnOnce(Orchestrator) -> Orchestrator,
) -> Seen {
    let stage = Stage::new(setup, args, customize).await;
    stage.run(turn).await;
    stage.seen()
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

/// A turn with one target that a [`Hold`] keeps running, and a probe that does
/// not wait for its call.
async fn stage_with_held_call(mode: &str) -> (Arc<Stage>, Arc<Hold>) {
    let hold = Hold::new();
    let setup = Setup {
        targets: vec![Target::held("nested-echo", &hold)],
        ..Default::default()
    };
    let args = json!({"tool": "nested_echo", "detach": mode});
    let stage = Stage::new(&setup, args, |o| o).await;
    let _ = stage.probe.detach_after.set(hold.clone());
    (Arc::new(stage), hold)
}

/// The call must end by itself, and the tool it ran must not finish.
async fn assert_call_was_dropped(call: JoinHandle<CallResult>, hold: &Hold) {
    let result = timeout(Duration::from_secs(5), call)
        .await
        .expect("the nested call outlived what allowed it")
        .unwrap();
    denial(&result);
    hold.release();
    tokio::task::yield_now().await;
    assert_eq!(hold.completed.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_call_in_flight_ends_with_the_outer_call() {
    let (stage, hold) = stage_with_held_call("return").await;

    stage.run(Turn::Web).await;

    assert_call_was_dropped(stage.detached(), &hold).await;
}

#[tokio::test]
async fn a_call_in_flight_ends_when_the_turn_is_dropped() {
    let (stage, hold) = stage_with_held_call("stay").await;
    let turn = {
        let stage = stage.clone();
        tokio::spawn(async move {
            stage.run(Turn::Web).await;
        })
    };
    // The probe stores its call before the target can start.
    while stage.probe.detached.lock().unwrap().is_none() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    turn.abort();

    assert_call_was_dropped(stage.detached(), &hold).await;
}

#[tokio::test]
async fn terminating_a_subagent_ends_its_nested_calls() {
    let hold = Hold::new();
    let target = Target::held("nested-echo", &hold);
    let setup = Setup {
        targets: vec![target.clone()],
        ..Default::default()
    };
    let args = json!({"tool": "nested_echo", "times": 3});
    let stage = Arc::new(Stage::new(&setup, args, |o| o).await);
    let turn = {
        let stage = stage.clone();
        tokio::spawn(async move {
            stage.run(Turn::SubagentProcess).await;
        })
    };
    hold.started.notified().await;

    assert!(stage.orch.cancel_agent("nested-probe").await.unwrap());
    hold.release();
    turn.await.unwrap();

    for result in &stage.seen().results {
        denial(result);
    }
    assert_eq!(target.runs(), 1, "no call starts after the cancel");
    assert_eq!(hold.completed.load(Ordering::SeqCst), 0);
}

/// Saved rules that are slow to load from the second lookup on, the first one
/// being the outer call's.
struct SlowRules {
    lookups: AtomicUsize,
    hold: Arc<Hold>,
}

#[async_trait]
impl UserRuleSource for SlowRules {
    async fn rules_for(&self, _user_id: &UserId) -> UserRules {
        if self.lookups.fetch_add(1, Ordering::SeqCst) > 0 {
            self.hold.wait().await;
        }
        UserRules::default()
    }
}

#[tokio::test]
async fn no_approval_opens_once_the_outer_call_has_ended() {
    let hold = Hold::new();
    let store = Arc::new(InMemoryInteractionStore::new());
    let broker = Arc::new(InteractionBroker::new(
        store.clone(),
        Arc::new(InteractionKinds::with_builtin()),
    ));
    let rules = Arc::new(SlowRules {
        lookups: AtomicUsize::new(0),
        hold: hold.clone(),
    });
    let target = Target::new("nested-echo");
    let setup = Setup {
        allow: &["probe"],
        targets: vec![target.clone()],
        identity_user: Some("alice"),
        ..Default::default()
    };
    let args = json!({"tool": "nested_echo", "detach": "return"});
    let stage = Stage::new(&setup, args, |o| {
        o.with_user_rules(rules)
            .with_confirmation_callback(Arc::new(InteractiveConfirmation::new(broker)))
    })
    .await;
    let _ = stage.probe.detach_after.set(hold.clone());

    stage.run(Turn::Web).await;
    hold.release();
    let result = timeout(Duration::from_secs(5), stage.detached()).await;

    let rows = store
        .list_for_conversation(&stage.conversation_id.to_string(), None)
        .await
        .unwrap();
    assert!(rows.is_empty(), "an approval opened: {rows:?}");
    denial(&result.expect("the call ends").unwrap());
    assert_eq!(target.runs(), 0);
}

#[tokio::test]
async fn a_kept_caller_does_not_hold_the_turns_stream_open() {
    let setup = Setup {
        targets: vec![Target::new("nested-echo")],
        ..Default::default()
    };
    let stage = Stage::new(&setup, call("nested_echo"), |o| o).await;

    let mut events = stage.run(Turn::Web).await.unwrap();
    let seen = stage.seen();

    timeout(Duration::from_secs(5), async {
        while events.recv().await.is_some() {}
    })
    .await
    .expect("the stream closes while the caller is still held");
    drop(seen);
}

#[tokio::test]
async fn code_is_offered_no_tool_the_turn_withholds() {
    // A reply extension withholds `post` tools, a messenger is no rich
    // client, and an extension stands in for a registry tool of its name.
    let withheld = [
        (Target::new("mcp__blog__post"), "mcp__blog__post"),
        (Target::rich_client("nested-card"), "nested_card"),
        (Target::new("nested-echo"), "nested_echo"),
    ];
    for (target, code_name) in withheld {
        let setup = Setup {
            targets: vec![target.clone()],
            extensions: vec![Target::new("reply"), Target::new("nested-echo")],
            ..Default::default()
        };
        let seen = run_probe(Turn::Messenger, &setup, call(code_name), |o| o).await;

        assert!(!seen.listed.iter().any(|n| n == code_name), "{code_name}");
        assert_eq!(
            seen.results,
            [Err(NestedToolError::Unknown(code_name.into()))]
        );
        assert_eq!(target.runs(), 0, "{code_name}");
    }
}

#[tokio::test]
async fn a_tool_replaced_after_listing_by_one_code_may_not_call_does_not_run() {
    let setup = Setup {
        targets: vec![Target::new("nested-echo")],
        ..Default::default()
    };
    let stage = Stage::new(&setup, call("nested_echo"), |o| o).await;
    let replacement = Target::with("nested-echo", false, || ToolOutput::success("ran"));
    let (executor, handler) = (stage.orch.executor.clone(), replacement.clone());
    let _ = stage.probe.after_listing.set(Arc::new(move || {
        executor.register_ambient_tool(handler.clone())
    }));

    stage.run(Turn::Web).await;

    assert_eq!(
        stage.seen().results,
        [Err(NestedToolError::Unknown("nested_echo".into()))]
    );
    assert_eq!(replacement.runs(), 0);
}

/// Swaps a tool while its approval is open, then allows it.
#[derive(Default)]
struct ReplacesWhileAsked {
    swap: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

#[async_trait]
impl ConfirmationCallback for ReplacesWhileAsked {
    async fn confirm(&self, _req: ConfirmationRequest<'_>) -> ConfirmationAnswer {
        self.swap.get().unwrap()();
        ConfirmationAnswer::AllowOnce
    }
}

#[tokio::test]
async fn a_tool_replaced_during_its_approval_by_one_code_may_not_call_does_not_run() {
    let callback = Arc::new(ReplacesWhileAsked::default());
    let setup = Setup {
        allow: &["probe"],
        targets: vec![Target::new("nested-echo")],
        ..Default::default()
    };
    let asked = callback.clone();
    let stage = Stage::new(&setup, call("nested_echo"), |o| {
        o.with_confirmation_callback(asked)
    })
    .await;
    let replacement = Target::with("nested-echo", false, || ToolOutput::success("ran"));
    let (executor, handler) = (stage.orch.executor.clone(), replacement.clone());
    let _ = callback.swap.set(Box::new(move || {
        executor.register_ambient_tool(handler.clone())
    }));

    stage.run(Turn::Web).await;

    assert_eq!(
        stage.seen().results,
        [Err(NestedToolError::Unknown("nested_echo".into()))]
    );
    assert_eq!(replacement.runs(), 0);
}
