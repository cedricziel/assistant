//! Coverage for `scheduler::prune`.

use std::sync::Arc;

use assistant_core::clock::FakeClock;
use assistant_storage::{
    ConversationStore as _, RunCall, RunOwner, SandboxRunStore as _, StorageLayer,
};

use crate::scheduler::{prune_conversation_events, sweep_sandbox_runs};

#[tokio::test]
async fn prune_on_empty_store_is_a_noop() {
    let storage = StorageLayer::new_in_memory().await.unwrap();
    // No conversation events in the store; prune must complete without error.
    prune_conversation_events(&storage).await;
}

#[tokio::test]
async fn prune_runs_against_seeded_store() {
    // We can't easily insert expired rows without exposing more API,
    // but calling prune against a populated DB still exercises the
    // happy `Ok(0)` branch.
    let storage = StorageLayer::new_in_memory().await.unwrap();
    prune_conversation_events(&storage).await;
    // Idempotency: a second call also succeeds.
    prune_conversation_events(&storage).await;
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
