//! Contract tests for [`AgentStore`].

use assistant_storage::{AgentRecord, AgentStatus, AgentStore, SqliteAgentStore, StorageLayer};

async fn sqlite() -> Box<dyn AgentStore> {
    let storage = StorageLayer::new_in_memory().await.unwrap();
    Box::new(SqliteAgentStore::new(storage.pool))
}

async fn create_and_get(store: Box<dyn AgentStore>) {
    store
        .create(
            "a1",
            Some("parent"),
            "parent-conv",
            "child-conv",
            "do thing",
            1,
        )
        .await
        .unwrap();
    let got: AgentRecord = store.get("a1").await.unwrap().unwrap();
    assert_eq!(got.id, "a1");
    assert_eq!(got.status, AgentStatus::Running);
    assert_eq!(got.depth, 1);
    assert_eq!(got.task, "do thing");
    assert_eq!(got.parent_agent_id.as_deref(), Some("parent"));
    assert!(got.completed_at.is_none());
}

async fn complete_sets_status(store: Box<dyn AgentStore>) {
    store
        .create("a1", None, "parent-conv", "child-conv", "task", 0)
        .await
        .unwrap();
    store
        .complete("a1", AgentStatus::Completed, Some("done"))
        .await
        .unwrap();
    let got = store.get("a1").await.unwrap().unwrap();
    assert_eq!(got.status, AgentStatus::Completed);
    assert_eq!(got.result_summary.as_deref(), Some("done"));
    assert!(got.completed_at.is_some());

    store
        .create("a2", None, "parent-conv", "child-conv", "task", 0)
        .await
        .unwrap();
    store
        .complete("a2", AgentStatus::Failed, Some("timeout"))
        .await
        .unwrap();
    let failed = store.get("a2").await.unwrap().unwrap();
    assert_eq!(failed.status, AgentStatus::Failed);
}

async fn list_by_parent_conversation(store: Box<dyn AgentStore>) {
    store
        .create("a1", None, "conv-A", "c1", "t", 0)
        .await
        .unwrap();
    store
        .create("a2", None, "conv-A", "c2", "t", 0)
        .await
        .unwrap();
    store
        .create("a3", None, "conv-B", "c3", "t", 0)
        .await
        .unwrap();
    let list = store.list_by_parent_conversation("conv-A").await.unwrap();
    let ids: Vec<&str> = list.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["a1", "a2"], "only conv-A, oldest first");
}

async fn cancel_running_touches_only_that_run(store: Box<dyn AgentStore>) {
    for (id, conversation) in [("a1", "c1"), ("a2", "c2"), ("a3", "c3")] {
        store
            .create(id, None, "parent-conv", conversation, "t", 0)
            .await
            .unwrap();
    }
    store
        .complete("a2", AgentStatus::Completed, Some("done"))
        .await
        .unwrap();

    store
        .cancel_running("a1", Some("c1"), "stopped")
        .await
        .unwrap();
    store.cancel_running("a2", None, "stopped").await.unwrap();
    store
        .cancel_running("a3", Some("another-run"), "stopped")
        .await
        .unwrap();

    let cancelled = store.get("a1").await.unwrap().unwrap();
    assert_eq!(cancelled.status, AgentStatus::Cancelled);
    assert_eq!(cancelled.result_summary.as_deref(), Some("stopped"));
    assert!(cancelled.completed_at.is_some());
    let finished = store.get("a2").await.unwrap().unwrap();
    assert_eq!(finished.status, AgentStatus::Completed);
    assert_eq!(finished.result_summary.as_deref(), Some("done"));
    let other = store.get("a3").await.unwrap().unwrap();
    assert_eq!(other.status, AgentStatus::Running);

    store.cancel_running("a3", None, "stopped").await.unwrap();
    let any_run = store.get("a3").await.unwrap().unwrap();
    assert_eq!(any_run.status, AgentStatus::Cancelled);
}

async fn get_missing_returns_none(store: Box<dyn AgentStore>) {
    assert!(store.get("nope").await.unwrap().is_none());
}

macro_rules! contract_tests {
    ($name:ident, $ctor:expr) => {
        mod $name {
            use super::*;

            #[tokio::test]
            async fn t_create_and_get() {
                create_and_get($ctor).await;
            }

            #[tokio::test]
            async fn t_complete_sets_status() {
                complete_sets_status($ctor).await;
            }

            #[tokio::test]
            async fn t_list_by_parent_conversation() {
                list_by_parent_conversation($ctor).await;
            }

            #[tokio::test]
            async fn t_cancel_running_touches_only_that_run() {
                cancel_running_touches_only_that_run($ctor).await;
            }

            #[tokio::test]
            async fn t_get_missing_returns_none() {
                get_missing_returns_none($ctor).await;
            }
        }
    };
}

contract_tests!(sqlite_impl, sqlite().await);
