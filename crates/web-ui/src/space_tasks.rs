//! Background tasks the web server runs for every space.
//!
//! The workflow runner and its schedule and event adapters work against one
//! space's database. [`workflow_spawner`] starts a set per space, and each
//! set's assistant-turn actions run on that space's orchestrator as that
//! space's system caller. Its code steps call that orchestrator's tools for
//! the same space.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tracing::error;
use uuid::Uuid;

use assistant_core::CodeSandbox;
use assistant_core::auth::AuthContext;
use assistant_core::identity::{OrgId, SpaceId};
use assistant_core::nested_tools::NestedSession;
use assistant_core::types::conversation::Interface;
use assistant_runtime::{Orchestrator, SpaceRef, SpaceTaskSpawner, SubmitTurn};
use assistant_workflow::{
    AssistantTurnActionExecutor, AssistantTurnClient, CodeActionExecutor, CodeStepTools,
    WorkflowActionExecutor, spawn_event_trigger_adapter, spawn_schedule_trigger_adapter,
    spawn_workflow_runner,
};
use assistant_workflow_http::{HostPolicy, HttpRequestActionExecutor};

/// Limit for a workflow HTTP request that sets no timeout of its own.
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

/// Submits workflow turns to one space's orchestrator.
struct OrchestratorTurnClient {
    orchestrator: Arc<Orchestrator>,
    auth: AuthContext,
}

#[async_trait::async_trait]
impl AssistantTurnClient for OrchestratorTurnClient {
    async fn submit_turn(&self, prompt: &str, conversation_id: Uuid) -> Result<String> {
        let result = self
            .orchestrator
            .submit(
                SubmitTurn::new(prompt, conversation_id, Interface::Scheduler)
                    .with_auth(&self.auth),
            )
            .await?;
        Ok(result.answer)
    }
}

/// Gives one space's code steps the tools of its orchestrator.
struct OrchestratorStepTools {
    orchestrator: Arc<Orchestrator>,
    org_id: OrgId,
    space_id: SpaceId,
}

#[async_trait::async_trait]
impl CodeStepTools for OrchestratorStepTools {
    async fn open(&self, run_id: Uuid) -> Box<dyn NestedSession> {
        self.orchestrator
            .code_step_session(run_id, self.org_id.clone(), self.space_id.clone())
            .await
    }
}

/// Spawner for the workflow runner and trigger adapters of one space. Code
/// steps of every space run in `sandbox`, under their own org's limits and
/// rules.
pub(crate) fn workflow_spawner(
    poll_interval: Duration,
    sandbox: Option<Arc<dyn CodeSandbox>>,
) -> SpaceTaskSpawner {
    Arc::new(move |space: SpaceRef| {
        let storage = space.runtime.storage.clone();
        let turn_client = Arc::new(OrchestratorTurnClient {
            orchestrator: space.runtime.orchestrator.clone(),
            auth: AuthContext::system_in(space.org_id.clone(), space.space_id.clone()),
        });
        let step_tools = Arc::new(OrchestratorStepTools {
            orchestrator: space.runtime.orchestrator.clone(),
            org_id: space.org_id.clone(),
            space_id: space.space_id.clone(),
        });
        let mut action_executors: Vec<Arc<dyn WorkflowActionExecutor>> = vec![
            Arc::new(AssistantTurnActionExecutor::new(turn_client)),
            Arc::new(
                CodeActionExecutor::new(
                    sandbox.clone(),
                    &space.runtime.config.permissions.limits,
                    space.runtime.orchestrator.permission_policy().clone(),
                    space.runtime.config.agent.id.clone(),
                )
                .with_tools(step_tools),
            ),
        ];
        let workflows = &space.runtime.config.workflows;
        let hosts = HostPolicy::new(&workflows.http_allowed_hosts, &workflows.http_blocked_hosts);
        match HttpRequestActionExecutor::with_host_policy(hosts, HTTP_TIMEOUT) {
            Ok(executor) => action_executors.push(Arc::new(executor)),
            Err(error) => error!(%error, "workflow HTTP requests are unavailable"),
        }
        vec![
            spawn_workflow_runner(storage.clone(), poll_interval, action_executors),
            spawn_schedule_trigger_adapter(storage.clone(), poll_interval),
            spawn_event_trigger_adapter(storage, space.runtime.bus.clone(), poll_interval),
        ]
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use anyhow::Context as _;
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use tokio::task::JoinHandle;

    use assistant_core::identity::{OrgId, SpaceId};
    use assistant_core::nested_tools::{NestedToolCaller, NestedToolError};
    use assistant_core::store::{OrgStore as _, Organization, Space, SpaceStore as _};
    use assistant_core::types::agent::OrgConfig;
    use assistant_core::types::conversation::ExecutionContext;
    use assistant_core::{
        CodeLimit, CodeOutcome, CodeRequest, CodeStatus, ScriptResult, ToolHandler, ToolOutput,
    };
    use assistant_llm_provider::scripted::ScriptedLlmProvider;
    use assistant_runtime::{OrgContexts, SpaceRuntimes, SpaceSupervisor};
    use assistant_storage::{
        ConversationStore as _, OrgPoolFactory, OrgStorageLayer, SqliteConversationStore,
        StorageLayer, WorkflowGraph, WorkflowStore as _, WorkflowTriggerKind,
    };
    use assistant_test_support::ScriptedCodeSandbox;

    use super::*;

    fn scheduled_turn_graph() -> WorkflowGraph {
        serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "t1", "kind": "trigger",
                  "config": { "type": "schedule", "cron": "* * * * * *" } },
                { "id": "a1", "kind": "action",
                  "config": { "type": "assistant_turn", "prompt": "run the report" } },
            ],
            "edges": [{ "from": "t1", "to": "a1" }],
            "execution": { "max_steps": 10, "max_visits_per_node": 2 }
        }))
        .unwrap()
    }

    async fn run_count(storage: &StorageLayer) -> usize {
        let store = storage.workflow_store();
        let mut runs = 0;
        for workflow in store.list().await.unwrap() {
            runs += store.list_runs(workflow.id, 50).await.unwrap().len();
        }
        runs
    }

    async fn conversation_count(storage: &StorageLayer) -> usize {
        SqliteConversationStore::for_agent(storage.pool.clone(), "default")
            .list_conversations()
            .await
            .unwrap()
            .len()
    }

    /// Spaces `alpha` and `beta` of org `acme`, configured with `config`.
    async fn acme_spaces(
        root: &std::path::Path,
        mut config: OrgConfig,
    ) -> (Arc<OrgStorageLayer>, Arc<SpaceRuntimes>) {
        let pools = Arc::new(OrgPoolFactory::new(root));
        let org_storage = Arc::new(pools.org_storage().await.unwrap());
        let now = chrono::DateTime::UNIX_EPOCH;
        org_storage
            .org_store()
            .create_org(&Organization {
                id: OrgId::from("org_acme"),
                name: "acme".into(),
                slug: "acme".into(),
                auth_mode: "password".into(),
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
        for slug in ["alpha", "beta"] {
            org_storage
                .space_store()
                .create_space(&Space {
                    id: SpaceId::from(format!("spc_{slug}")),
                    org_id: OrgId::from("org_acme"),
                    name: slug.into(),
                    slug: slug.into(),
                    created_at: now,
                    updated_at: now,
                })
                .await
                .unwrap();
        }
        config.memory.enabled = false;
        let runtimes = Arc::new(
            SpaceRuntimes::new(
                pools.clone(),
                Arc::new(OrgContexts::fixed(
                    config,
                    Arc::new(ScriptedLlmProvider::new()),
                )),
                None,
                None,
            )
            .with_submit_timeout(20),
        );
        (org_storage, runtimes)
    }

    #[tokio::test]
    async fn a_scheduled_workflow_in_space_b_runs_on_b_and_never_touches_a() {
        let tmp = tempfile::tempdir().unwrap();
        let (org_storage, runtimes) = acme_spaces(tmp.path(), OrgConfig::default()).await;
        let alpha = runtimes.get("acme", "alpha").await.unwrap();
        let beta = runtimes.get("acme", "beta").await.unwrap();
        let worker = beta.orchestrator.clone();
        tokio::spawn(async move { worker.run_worker("beta-worker").await });
        beta.storage
            .workflow_store()
            .create("report", "", &scheduled_turn_graph(), true)
            .await
            .unwrap();

        let supervisor = Arc::new(SpaceSupervisor::new(
            org_storage,
            runtimes,
            workflow_spawner(Duration::from_millis(20), None),
        ));
        supervisor.reconcile().await.unwrap();

        tokio::time::timeout(Duration::from_secs(15), async {
            while conversation_count(&beta.storage).await == 0 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("the scheduled turn ran on beta's runtime");

        assert!(run_count(&beta.storage).await >= 1);
        assert_eq!(run_count(&alpha.storage).await, 0, "alpha has no runs");
        assert_eq!(
            conversation_count(&alpha.storage).await,
            0,
            "alpha's database is untouched"
        );
    }
    #[tokio::test]
    async fn workflow_http_requests_obey_the_orgs_blocked_hosts() {
        let tmp = tempfile::tempdir().unwrap();
        let mut config = OrgConfig::default();
        config.workflows.http_blocked_hosts = vec!["blocked.example".into()];
        let (org_storage, runtimes) = acme_spaces(tmp.path(), config).await;
        let alpha = runtimes.get("acme", "alpha").await.unwrap();
        let graph: WorkflowGraph = serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "t1", "kind": "trigger",
                  "config": { "type": "schedule", "cron": "* * * * * *" } },
                { "id": "a1", "kind": "action",
                  "config": { "type": "http_request", "url": "http://blocked.example/" } },
            ],
            "edges": [{ "from": "t1", "to": "a1" }],
            "execution": { "max_steps": 10, "max_visits_per_node": 2 }
        }))
        .unwrap();
        let store = alpha.storage.workflow_store();
        let workflow = store.create("fetch", "", &graph, true).await.unwrap();

        let supervisor = Arc::new(SpaceSupervisor::new(
            org_storage,
            runtimes,
            workflow_spawner(Duration::from_millis(20), None),
        ));
        supervisor.reconcile().await.unwrap();

        let run = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let runs = store.list_runs(workflow, 50).await.unwrap();
                if let Some(run) = runs.into_iter().find(|run| run.finished_at.is_some()) {
                    break run.id;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("a run finished");
        let steps = store.list_run_steps(run, 50).await.unwrap();
        let notes: Vec<_> = steps.into_iter().filter_map(|step| step.note).collect();
        assert!(
            notes
                .iter()
                .any(|n| n.contains("blocked by workflow policy")),
            "{notes:?}"
        );
    }

    /// The `[trigger, steps]` data bound by the first line of a code step's
    /// script.
    fn script_data(script: &str) -> serde_json::Value {
        let encoded = script.split('"').nth(1).unwrap();
        serde_json::from_slice(&STANDARD.decode(encoded).unwrap()).unwrap()
    }

    #[tokio::test]
    async fn code_steps_of_a_space_run_in_the_sandbox_and_chain_their_results() {
        let tmp = tempfile::tempdir().unwrap();
        let (org_storage, runtimes) = acme_spaces(tmp.path(), OrgConfig::default()).await;
        let beta = runtimes.get("acme", "beta").await.unwrap();
        let returning = |value: serde_json::Value| CodeOutcome {
            result: ScriptResult::Json(value),
            ..CodeOutcome::default()
        };
        let sandbox = Arc::new(
            ScriptedCodeSandbox::new()
                .with_outcome(returning(serde_json::json!({ "n": 1 })))
                .with_outcome(returning(serde_json::json!(2))),
        );
        let graph: WorkflowGraph = serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "t1", "kind": "trigger", "config": { "type": "manual" } },
                { "id": "a", "kind": "action",
                  "config": { "type": "code", "code": "result = {'n': 1}" } },
                { "id": "b", "kind": "action",
                  "config": { "type": "code", "code": "result = steps['a']['n'] + 1" } },
            ],
            "edges": [{ "from": "t1", "to": "a" }, { "from": "a", "to": "b", "on": "success" }],
            "execution": { "max_steps": 10, "max_visits_per_node": 2 }
        }))
        .unwrap();
        let store = beta.storage.workflow_store();
        let workflow = store.create("chain", "", &graph, true).await.unwrap();
        store
            .create_run(
                workflow,
                WorkflowTriggerKind::Manual,
                &serde_json::json!({}),
            )
            .await
            .unwrap();

        let supervisor = Arc::new(SpaceSupervisor::new(
            org_storage,
            runtimes,
            workflow_spawner(Duration::from_millis(20), Some(sandbox.clone())),
        ));
        supervisor.reconcile().await.unwrap();

        tokio::time::timeout(Duration::from_secs(15), async {
            while store.list_runs(workflow, 1).await.unwrap()[0].status != "completed" {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the run finished");

        let requests = sandbox.requests();
        assert_eq!(requests.len(), 2, "both code steps reached the sandbox");
        assert_eq!(
            script_data(&requests[1].code),
            serde_json::json!([{}, { "a": { "n": 1 } }]),
            "the second step reads the first one's result"
        );
    }

    #[tokio::test]
    async fn an_org_that_denies_run_code_runs_no_code_step() {
        let tmp = tempfile::tempdir().unwrap();
        let mut config = OrgConfig::default();
        config.permissions.deny = vec!["run-code".parse().unwrap()];
        let (org_storage, runtimes) = acme_spaces(tmp.path(), config).await;
        let beta = runtimes.get("acme", "beta").await.unwrap();
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default()));
        let graph: WorkflowGraph = serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "t1", "kind": "trigger", "config": { "type": "manual" } },
                { "id": "a", "kind": "action",
                  "config": { "type": "code", "code": "result = 1" } },
            ],
            "edges": [{ "from": "t1", "to": "a" }],
            "execution": { "max_steps": 10, "max_visits_per_node": 2 }
        }))
        .unwrap();
        let store = beta.storage.workflow_store();
        let workflow = store.create("denied", "", &graph, true).await.unwrap();
        let run = store
            .create_run(
                workflow,
                WorkflowTriggerKind::Manual,
                &serde_json::json!({}),
            )
            .await
            .unwrap();

        let supervisor = Arc::new(SpaceSupervisor::new(
            org_storage,
            runtimes,
            workflow_spawner(Duration::from_millis(20), Some(sandbox.clone())),
        ));
        supervisor.reconcile().await.unwrap();

        tokio::time::timeout(Duration::from_secs(15), async {
            while store.list_runs(workflow, 1).await.unwrap()[0]
                .finished_at
                .is_none()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the run finished");

        assert!(sandbox.requests().is_empty(), "no code reached the sandbox");
        let steps = store.list_run_steps(run, 10).await.unwrap();
        let notes: Vec<&str> = steps
            .iter()
            .filter(|step| step.node_id == "a")
            .filter_map(|step| step.note.as_deref())
            .collect();
        assert!(
            notes
                .iter()
                .any(|note| note.contains("forbid running code")),
            "{notes:?}"
        );
    }

    type CallResult = Result<serde_json::Value, NestedToolError>;

    /// A sandbox whose code makes `calls`, one after another. With `abandoned`
    /// set, it leaves that call running and stops on its time limit.
    #[derive(Default)]
    struct CallingSandbox {
        calls: Vec<(&'static str, serde_json::Value)>,
        answers: Mutex<Vec<CallResult>>,
        abandoned: Option<(&'static str, serde_json::Value)>,
        left_running: Mutex<Option<JoinHandle<CallResult>>>,
    }

    #[async_trait::async_trait]
    impl CodeSandbox for CallingSandbox {
        async fn run(
            &self,
            _request: CodeRequest,
            tools: Option<Arc<dyn NestedToolCaller>>,
        ) -> Result<CodeOutcome> {
            let tools = tools.context("the step has no tools")?;
            for (name, params) in &self.calls {
                let params = params.as_object().cloned().unwrap_or_default();
                let answer = tools.call(name, params).await;
                self.answers.lock().unwrap().push(answer);
            }
            let Some((name, params)) = self.abandoned.clone() else {
                return Ok(CodeOutcome::default());
            };
            let params = params.as_object().cloned().unwrap_or_default();
            let call = tokio::spawn(async move { tools.call(name, params).await });
            tokio::time::sleep(Duration::from_millis(300)).await;
            *self.left_running.lock().unwrap() = Some(call);
            Ok(CodeOutcome {
                status: CodeStatus::LimitExceeded(CodeLimit::ActiveTime),
                ..CodeOutcome::default()
            })
        }
    }

    /// Replies with the org and space its caller acts for.
    struct WhoAmI;

    #[async_trait::async_trait]
    impl ToolHandler for WhoAmI {
        fn name(&self) -> &str {
            "whoami"
        }

        fn description(&self) -> &str {
            "Where am I?"
        }

        fn params_schema(&self) -> serde_json::Value {
            serde_json::json!({ "type": "object", "properties": {} })
        }

        fn callable_from_code(&self) -> bool {
            true
        }

        async fn run(
            &self,
            _params: HashMap<String, serde_json::Value>,
            ctx: &ExecutionContext,
        ) -> Result<ToolOutput> {
            let id = |id: Option<String>| id.unwrap_or_default();
            Ok(ToolOutput::success(format!(
                "{} {}",
                id(ctx.org_id.as_ref().map(ToString::to_string)),
                id(ctx.space_id.as_ref().map(ToString::to_string)),
            )))
        }
    }

    /// Run one code step in `beta`, whose organization allows `bash` to echo
    /// and sleep, and return the step's notes.
    async fn run_a_code_step(sandbox: Arc<CallingSandbox>) -> String {
        let tmp = tempfile::tempdir().unwrap();
        let mut config = OrgConfig::default();
        config.permissions.allow = vec![
            "bash(echo *)".parse().unwrap(),
            "bash(sleep *)".parse().unwrap(),
            "whoami".parse().unwrap(),
        ];
        let (org_storage, runtimes) = acme_spaces(tmp.path(), config).await;
        let beta = runtimes.get("acme", "beta").await.unwrap();
        beta.executor.register_ambient_tool(Arc::new(WhoAmI));
        let graph: WorkflowGraph = serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "t1", "kind": "trigger", "config": { "type": "manual" } },
                { "id": "a", "kind": "action", "config": { "type": "code", "code": "x" } },
            ],
            "edges": [{ "from": "t1", "to": "a" }],
            "execution": { "max_steps": 10, "max_visits_per_node": 2 }
        }))
        .unwrap();
        let store = beta.storage.workflow_store();
        let workflow = store.create("calls", "", &graph, true).await.unwrap();
        let run = store
            .create_run(
                workflow,
                WorkflowTriggerKind::Manual,
                &serde_json::json!({}),
            )
            .await
            .unwrap();

        let supervisor = Arc::new(SpaceSupervisor::new(
            org_storage,
            runtimes,
            workflow_spawner(Duration::from_millis(20), Some(sandbox)),
        ));
        supervisor.reconcile().await.unwrap();

        tokio::time::timeout(Duration::from_secs(15), async {
            while store.list_runs(workflow, 1).await.unwrap()[0]
                .finished_at
                .is_none()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the run finished");

        assert_eq!(
            conversation_count(&beta.storage).await,
            0,
            "a code step writes no conversation"
        );
        let steps = store.list_run_steps(run, 10).await.unwrap();
        let notes: Vec<String> = steps
            .into_iter()
            .filter(|step| step.node_id == "a")
            .filter_map(|step| step.note)
            .collect();
        notes.join("\n")
    }

    #[tokio::test]
    async fn a_code_step_calls_its_spaces_tools_under_the_organizations_rules() {
        let sandbox = Arc::new(CallingSandbox {
            calls: vec![
                (
                    "bash",
                    serde_json::json!({ "command": "echo from-the-step" }),
                ),
                ("bash", serde_json::json!({ "command": "uname -a" })),
            ],
            ..CallingSandbox::default()
        });

        let note = run_a_code_step(sandbox.clone()).await;

        let answers = sandbox.answers.lock().unwrap();
        let echoed = answers[0].as_ref().expect("bash is allowed");
        assert!(echoed.to_string().contains("from-the-step"), "{echoed}");
        assert!(
            matches!(answers[1], Err(NestedToolError::Denied(_))),
            "nobody can approve what no rule allows: {:?}",
            answers[1]
        );
        assert!(note.contains("- bash: ok ("), "{note}");
        assert!(note.contains("- bash: denied ("), "{note}");
        assert!(
            !note.contains("from-the-step") && !note.contains("uname"),
            "no arguments or results: {note}"
        );
    }

    #[tokio::test]
    async fn a_code_step_acts_for_the_space_of_its_workflow() {
        let sandbox = Arc::new(CallingSandbox {
            calls: vec![("whoami", serde_json::json!({}))],
            ..CallingSandbox::default()
        });

        run_a_code_step(sandbox.clone()).await;

        let answers = sandbox.answers.lock().unwrap();
        let answer = answers[0].as_ref().expect("whoami is allowed");
        assert!(answer.to_string().contains("org_acme spc_beta"), "{answer}");
    }

    #[tokio::test]
    async fn a_step_that_hits_its_time_limit_ends_its_calls_in_flight() {
        let sandbox = Arc::new(CallingSandbox {
            abandoned: Some(("bash", serde_json::json!({ "command": "sleep 60" }))),
            ..CallingSandbox::default()
        });

        let note = run_a_code_step(sandbox.clone()).await;

        let call = sandbox.left_running.lock().unwrap().take().expect("a call");
        let answer = tokio::time::timeout(Duration::from_secs(5), call)
            .await
            .expect("the call ended with the step")
            .unwrap();
        assert!(answer.is_err(), "{answer:?}");
        assert!(note.contains("- bash: cancelled ("), "{note}");
    }
}
