//! Runner loop that drains runnable runs through the graph traversal.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use assistant_storage::{StorageLayer, WorkflowStore};
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::action::WorkflowActionExecutor;
use crate::traverse::{RunOutcome, traverse_graph};

/// Spawn the workflow runner loop.
pub fn spawn_workflow_runner(
    storage: Arc<StorageLayer>,
    poll_interval: Duration,
    action_executors: Vec<Arc<dyn WorkflowActionExecutor>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        info!(?poll_interval, "Workflow runner started");
        loop {
            tokio::time::sleep(poll_interval).await;
            let processed = process_pending_runs(&storage, &action_executors, poll_interval);
            if let Err(err) = processed.await {
                error!(error = %err, "Workflow runner iteration failed");
            }
        }
    })
}

async fn process_pending_runs(
    storage: &StorageLayer,
    action_executors: &[Arc<dyn WorkflowActionExecutor>],
    poll_interval: Duration,
) -> Result<()> {
    let store = storage.workflow_store();
    let runs = store.list_runnable_runs(25).await?;
    if runs.is_empty() {
        return Ok(());
    }

    for run in runs {
        // The runs before this one may have taken long enough for somebody to
        // end it.
        if is_over(&store, run.id).await? {
            continue;
        }

        let workflow = match store.workflow_for_run(run.id).await? {
            Some(workflow) => workflow,
            None => {
                warn!(run_id = %run.id, "Run references missing workflow; failing run");
                let _ = store
                    .finish_run(run.id, "failed", Some("workflow missing for run"))
                    .await;
                continue;
            }
        };

        // Dropping the traversal drops the step it is in, and with it the
        // step's calls.
        let outcome = tokio::select! {
            outcome = traverse_graph(&run, &workflow.graph, &store, action_executors) => outcome?,
            () = ended_elsewhere(&store, run.id, poll_interval) => {
                info!(run_id = %run.id, "Workflow run stopped; abandoning its step");
                continue;
            }
        };
        let (status, error_message) = match outcome {
            RunOutcome::Completed => ("completed", None),
            RunOutcome::MaxStepsExceeded { max_steps } => (
                "max_steps_exceeded",
                Some(format!("execution exceeded max_steps={max_steps}")),
            ),
            RunOutcome::MaxVisitsExceeded {
                node_id,
                max_visits,
            } => (
                "max_visits_exceeded",
                Some(format!(
                    "node '{node_id}' exceeded max_visits_per_node={max_visits}"
                )),
            ),
        };

        let finished = store
            .finish_run(run.id, status, error_message.as_deref())
            .await?;
        if finished {
            info!(run_id = %run.id, workflow_id = %workflow.id, status, "Workflow run finished");
        }
    }

    Ok(())
}

/// Whether the run is finished or gone, which deleting its workflow makes it.
async fn is_over(store: &dyn WorkflowStore, run_id: Uuid) -> Result<bool> {
    let run = store.find_run(run_id).await?;
    Ok(run.is_none_or(|run| run.finished_at.is_some()))
}

/// Resolves once somebody else ends the run, looking every `poll_interval`.
async fn ended_elsewhere(store: &dyn WorkflowStore, run_id: Uuid, poll_interval: Duration) {
    loop {
        tokio::time::sleep(poll_interval).await;
        match is_over(store, run_id).await {
            Ok(true) => return,
            Ok(false) => {}
            Err(err) => warn!(run_id = %run_id, error = %err, "Could not look up the run"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use assistant_storage::{
        SqliteWorkflowStore, WorkflowEdge, WorkflowExecutionLimits, WorkflowGraph, WorkflowNode,
        WorkflowNodeKind, WorkflowTriggerKind,
    };

    fn looping_graph() -> WorkflowGraph {
        WorkflowGraph {
            version: 1,
            nodes: vec![
                WorkflowNode {
                    id: "t1".to_string(),
                    kind: WorkflowNodeKind::Trigger,
                    config: serde_json::json!({"type": "manual"}),
                },
                WorkflowNode {
                    id: "a1".to_string(),
                    kind: WorkflowNodeKind::Action,
                    config: serde_json::json!({"type": "assistant_turn", "prompt": "Loop"}),
                },
            ],
            edges: vec![
                WorkflowEdge {
                    from: "t1".to_string(),
                    to: "a1".to_string(),
                    on: None,
                    condition: None,
                },
                WorkflowEdge {
                    from: "a1".to_string(),
                    to: "a1".to_string(),
                    on: None,
                    condition: None,
                },
            ],
            execution: WorkflowExecutionLimits {
                max_steps: 20,
                max_visits_per_node: 4,
            },
        }
    }

    #[tokio::test]
    async fn runner_marks_loop_exceeded_run() {
        let storage = assistant_storage::StorageLayer::new_in_memory()
            .await
            .expect("in-memory storage");
        let store = storage.workflow_store();
        let workflow_id = store
            .create("loop", "loop", &looping_graph(), true)
            .await
            .expect("create workflow");
        let run_id = store
            .create_run(
                workflow_id,
                WorkflowTriggerKind::Manual,
                &serde_json::json!({}),
            )
            .await
            .expect("create run");

        process_pending_runs(&storage, &[], Duration::from_millis(10))
            .await
            .expect("runner process");

        let runs = store.list_runs(workflow_id, 5).await.expect("list runs");
        let run = runs
            .into_iter()
            .find(|r| r.id == run_id)
            .expect("run present");
        assert_eq!(run.status, "max_visits_exceeded");
        let steps = store.list_run_steps(run_id, 100).await.expect("steps");
        assert!(!steps.is_empty());
    }

    /// A disabled action node should be skipped (recorded as "skipped") and
    /// still route downstream via its primary outcome ("success").
    #[tokio::test]
    async fn disabled_node_is_skipped_during_execution() {
        let graph = WorkflowGraph {
            version: 1,
            nodes: vec![
                WorkflowNode {
                    id: "t1".to_string(),
                    kind: WorkflowNodeKind::Trigger,
                    config: serde_json::json!({"type": "manual"}),
                },
                WorkflowNode {
                    id: "a1".to_string(),
                    kind: WorkflowNodeKind::Action,
                    config: serde_json::json!({"type": "http_request", "url": "https://example.com", "disabled": true}),
                },
                WorkflowNode {
                    id: "c1".to_string(),
                    kind: WorkflowNodeKind::Condition,
                    config: serde_json::json!({"type": "always_true"}),
                },
            ],
            edges: vec![
                WorkflowEdge {
                    from: "t1".to_string(),
                    to: "a1".to_string(),
                    on: Some("trigger".to_string()),
                    condition: None,
                },
                WorkflowEdge {
                    from: "a1".to_string(),
                    to: "c1".to_string(),
                    on: Some("success".to_string()),
                    condition: None,
                },
            ],
            execution: WorkflowExecutionLimits {
                max_steps: 50,
                max_visits_per_node: 3,
            },
        };

        let storage = assistant_storage::StorageLayer::new_in_memory()
            .await
            .expect("in-memory storage");
        let store = storage.workflow_store();
        let workflow_id = store
            .create("disabled-test", "", &graph, true)
            .await
            .expect("create workflow");
        let run_id = store
            .create_run(
                workflow_id,
                WorkflowTriggerKind::Manual,
                &serde_json::json!({}),
            )
            .await
            .expect("create run");

        process_pending_runs(&storage, &[], Duration::from_millis(10))
            .await
            .expect("runner process");

        let runs = store.list_runs(workflow_id, 5).await.expect("list runs");
        let run = runs
            .into_iter()
            .find(|r| r.id == run_id)
            .expect("run present");
        assert_eq!(
            run.status, "completed",
            "run should complete even with a disabled node"
        );

        let steps = store.list_run_steps(run_id, 100).await.expect("steps");

        // Disabled action node should have a "skipped" step.
        let skipped = steps
            .iter()
            .find(|s| s.node_id == "a1" && s.node_kind == "skipped");
        assert!(
            skipped.is_some(),
            "disabled action node should produce a skipped step"
        );
        assert_eq!(
            skipped.unwrap().note.as_deref(),
            Some("node disabled"),
            "skipped step note should explain why"
        );

        // Downstream condition node should still have been reached.
        let condition_step = steps.iter().find(|s| s.node_id == "c1");
        assert!(
            condition_step.is_some(),
            "downstream condition should execute after disabled node"
        );
    }

    /// A disabled condition node should return "true" as its primary outcome.
    #[tokio::test]
    async fn disabled_condition_routes_via_true_branch() {
        let graph = WorkflowGraph {
            version: 1,
            nodes: vec![
                WorkflowNode {
                    id: "t1".to_string(),
                    kind: WorkflowNodeKind::Trigger,
                    config: serde_json::json!({"type": "manual"}),
                },
                WorkflowNode {
                    id: "c1".to_string(),
                    kind: WorkflowNodeKind::Condition,
                    config: serde_json::json!({"type": "always_false", "disabled": true}),
                },
                WorkflowNode {
                    id: "a_true".to_string(),
                    kind: WorkflowNodeKind::Action,
                    config: serde_json::json!({"type": "http_request", "url": "https://true.example.com"}),
                },
                WorkflowNode {
                    id: "a_false".to_string(),
                    kind: WorkflowNodeKind::Action,
                    config: serde_json::json!({"type": "http_request", "url": "https://false.example.com"}),
                },
            ],
            edges: vec![
                WorkflowEdge {
                    from: "t1".to_string(),
                    to: "c1".to_string(),
                    on: Some("trigger".to_string()),
                    condition: None,
                },
                WorkflowEdge {
                    from: "c1".to_string(),
                    to: "a_true".to_string(),
                    on: Some("true".to_string()),
                    condition: None,
                },
                WorkflowEdge {
                    from: "c1".to_string(),
                    to: "a_false".to_string(),
                    on: Some("false".to_string()),
                    condition: None,
                },
            ],
            execution: WorkflowExecutionLimits {
                max_steps: 50,
                max_visits_per_node: 3,
            },
        };

        let storage = assistant_storage::StorageLayer::new_in_memory()
            .await
            .expect("in-memory storage");
        let store = storage.workflow_store();
        let workflow_id = store
            .create("disabled-condition", "", &graph, true)
            .await
            .expect("create workflow");
        let run_id = store
            .create_run(
                workflow_id,
                WorkflowTriggerKind::Manual,
                &serde_json::json!({}),
            )
            .await
            .expect("create run");

        process_pending_runs(&storage, &[], Duration::from_millis(10))
            .await
            .expect("runner process");

        let runs = store.list_runs(workflow_id, 5).await.expect("list runs");
        let run = runs
            .into_iter()
            .find(|r| r.id == run_id)
            .expect("run present");
        assert_eq!(run.status, "completed");

        let steps = store.list_run_steps(run_id, 100).await.expect("steps");

        // The condition was disabled (always_false) but should route via "true"
        // because disabled nodes use the primary outcome.
        let true_branch = steps.iter().any(|s| s.node_id == "a_true");
        let false_branch = steps.iter().any(|s| s.node_id == "a_false");
        assert!(
            true_branch,
            "disabled always_false condition should route via true branch"
        );
        assert!(
            !false_branch,
            "false branch should NOT be reached when condition is disabled"
        );
    }

    fn code_graph() -> WorkflowGraph {
        serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "t1", "kind": "trigger", "config": { "type": "manual" } },
                { "id": "a1", "kind": "action", "config": { "type": "code", "code": "x" } },
            ],
            "edges": [{ "from": "t1", "to": "a1" }],
            "execution": { "max_steps": 10, "max_visits_per_node": 2 }
        }))
        .expect("graph")
    }

    /// A code step that never ends, and tells when it is dropped.
    struct Hangs {
        started: tokio::sync::Notify,
        dropped: Arc<std::sync::atomic::AtomicBool>,
    }

    struct SetOnDrop(Arc<std::sync::atomic::AtomicBool>);

    impl Drop for SetOnDrop {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[async_trait::async_trait]
    impl WorkflowActionExecutor for Hangs {
        fn action_type(&self) -> &'static str {
            "code"
        }

        async fn execute(
            &self,
            _input: crate::action::WorkflowActionInput,
        ) -> Result<crate::action::WorkflowActionResult> {
            let _dropped = SetOnDrop(self.dropped.clone());
            self.started.notify_one();
            std::future::pending().await
        }
    }

    /// The workflows of `persona`, which the server stores them under.
    fn store_of(storage: &StorageLayer, persona: &str) -> SqliteWorkflowStore {
        SqliteWorkflowStore::for_agent(storage.pool.clone(), persona)
    }

    /// Start a run of `persona` whose step hangs, `stop` it, and wait for the
    /// runner to leave the step.
    async fn stop_a_running_step<F: Future<Output = ()>>(
        persona: &str,
        stop: impl FnOnce(SqliteWorkflowStore, uuid::Uuid, uuid::Uuid) -> F,
    ) {
        let storage = Arc::new(StorageLayer::new_in_memory().await.expect("storage"));
        let store = store_of(&storage, persona);
        let workflow = store
            .create("hang", "", &code_graph(), true)
            .await
            .expect("create workflow");
        let run = store
            .create_run(
                workflow,
                WorkflowTriggerKind::Manual,
                &serde_json::json!({}),
            )
            .await
            .expect("create run");
        let step = Arc::new(Hangs {
            started: tokio::sync::Notify::new(),
            dropped: Arc::default(),
        });
        let runner = tokio::spawn({
            let storage = storage.clone();
            let executors: Vec<Arc<dyn WorkflowActionExecutor>> = vec![step.clone()];
            async move { process_pending_runs(&storage, &executors, Duration::from_millis(10)).await }
        });
        tokio::time::timeout(Duration::from_secs(5), step.started.notified())
            .await
            .expect("the step started");
        // The runner looks the run up while the step hangs, and stays in it.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!step.dropped.load(std::sync::atomic::Ordering::SeqCst));

        stop(store_of(&storage, persona), workflow, run).await;

        tokio::time::timeout(Duration::from_secs(5), runner)
            .await
            .expect("the runner left the stopped step")
            .expect("no panic")
            .expect("no error");
        assert!(step.dropped.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[tokio::test]
    async fn a_cancelled_run_drops_its_step() {
        for persona in ["default", "ops"] {
            stop_a_running_step(persona, async |store, _, run| {
                store
                    .finish_run(run, "cancelled", None)
                    .await
                    .expect("cancel");
            })
            .await;
        }
    }

    #[tokio::test]
    async fn deleting_the_workflow_drops_the_step_of_its_run() {
        for persona in ["default", "ops"] {
            stop_a_running_step(persona, async |store, workflow, _| {
                assert!(store.delete(workflow).await.expect("delete"));
            })
            .await;
        }
    }

    /// A code step that cancels `cancels` and counts the steps that ran.
    struct CancelsTheOther {
        storage: Arc<StorageLayer>,
        cancels: std::sync::OnceLock<uuid::Uuid>,
        ran: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl WorkflowActionExecutor for CancelsTheOther {
        fn action_type(&self) -> &'static str {
            "code"
        }

        async fn execute(
            &self,
            input: crate::action::WorkflowActionInput,
        ) -> Result<crate::action::WorkflowActionResult> {
            self.ran.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Some(&other) = self.cancels.get()
                && other != input.run_id
            {
                let store = self.storage.workflow_store();
                store.finish_run(other, "cancelled", None).await?;
            }
            Ok(crate::action::WorkflowActionResult::success("done"))
        }
    }

    #[tokio::test]
    async fn a_run_cancelled_while_it_waits_its_turn_runs_no_step() {
        let storage = Arc::new(StorageLayer::new_in_memory().await.expect("storage"));
        let store = storage.workflow_store();
        let workflow = store
            .create("two", "", &code_graph(), true)
            .await
            .expect("create workflow");
        for _ in 0..2 {
            store
                .create_run(
                    workflow,
                    WorkflowTriggerKind::Manual,
                    &serde_json::json!({}),
                )
                .await
                .expect("create run");
        }
        // The runner takes them in this order.
        let queued = store.list_runnable_runs(2).await.expect("runs");
        let step = Arc::new(CancelsTheOther {
            storage: storage.clone(),
            cancels: queued[1].id.into(),
            ran: Default::default(),
        });
        let executors: Vec<Arc<dyn WorkflowActionExecutor>> = vec![step.clone()];

        process_pending_runs(&storage, &executors, Duration::from_secs(60))
            .await
            .expect("runner");

        assert_eq!(step.ran.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
