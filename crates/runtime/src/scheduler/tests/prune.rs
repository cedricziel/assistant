//! Coverage for `scheduler::prune`.

use std::sync::Arc;

use serde_json::json;

use assistant_core::clock::FakeClock;
use assistant_storage::{
    ConversationEventStore as _, ConversationStore as _, RunCall, RunOwner, SandboxRunStore as _,
    SqliteConversationEventStore, StorageLayer,
};

use crate::scheduler::{prune_conversation_events, sweep_sandbox_runs};

#[tokio::test]
async fn prune_removes_only_expired_events() {
    let storage = StorageLayer::new_in_memory().await.unwrap();
    let expired =
        SqliteConversationEventStore::with_ttl(storage.pool.clone(), chrono::Duration::seconds(-1));
    expired
        .append_event("old-run", "conv", 0, "token", &json!({}))
        .await
        .unwrap();
    let store = storage.conversation_event_store();
    store
        .append_event("new-run", "conv", 0, "token", &json!({}))
        .await
        .unwrap();

    prune_conversation_events(&storage).await;

    assert_eq!(
        store.prune_expired().await.unwrap(),
        0,
        "the expired event is already gone"
    );
    let kept = store.list_events_since("new-run", 0).await.unwrap();
    assert_eq!(kept.len(), 1, "the live event stays");
}

#[tokio::test]
async fn sweep_removes_expired_sandbox_runs() {
    let storage = StorageLayer::new_in_memory().await.unwrap();
    let conversation = storage
        .conversation_store()
        .create_conversation(None)
        .await
        .unwrap();
    let owner = RunOwner {
        conversation_id: conversation.id,
        agent_id: "default".to_string(),
        user_id: "user-1".to_string(),
    };
    let call = RunCall {
        tool: "file-read".to_string(),
        arguments: serde_json::json!({}),
        result: serde_json::json!("a"),
    };
    // Recorded at the fake clock's seed, which is long past for the system clock.
    let past = storage
        .sandbox_run_store()
        .with_clock(Arc::new(FakeClock::new_at_seed()));
    past.append("r1", &owner, &call).await.unwrap();

    sweep_sandbox_runs(&storage).await;

    assert_eq!(past.calls("r1", &owner).await.unwrap(), None);
}
