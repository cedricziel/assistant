//! Contract tests for the [`SandboxRunStore`] trait.

use std::sync::Arc;
use std::time::Duration;

use assistant_core::clock::FakeClock;
use assistant_storage::{
    Appended, ConversationStore, InMemorySandboxRunStore, RUN_JOURNAL_MAX_BYTES, RunCall, RunOwner,
    SandboxRunStore, SqliteSandboxRunStore, StorageLayer,
};
use serde_json::{Value, json};
use uuid::Uuid;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

enum Backend {
    Sqlite(StorageLayer),
    Memory(Arc<InMemorySandboxRunStore>),
}

struct Harness {
    store: Arc<dyn SandboxRunStore>,
    clock: Arc<FakeClock>,
    owner: RunOwner,
    backend: Backend,
}

impl Harness {
    async fn delete_conversation(&self) {
        let id = self.owner.conversation_id;
        match &self.backend {
            Backend::Sqlite(storage) => storage
                .conversation_store()
                .delete_conversation(id)
                .await
                .unwrap(),
            Backend::Memory(store) => store.delete_conversation(id),
        }
    }
}

fn owner(conversation_id: Uuid) -> RunOwner {
    RunOwner {
        conversation_id,
        agent_id: "default".to_string(),
        user_id: "user-1".to_string(),
    }
}

/// SQLite enforces the `conversations(id)` foreign key, so runs need a real
/// conversation.
async fn sqlite_harness() -> Harness {
    let clock = Arc::new(FakeClock::new_at_seed());
    let storage = StorageLayer::new_in_memory().await.unwrap();
    let conversation = storage
        .conversation_store()
        .create_conversation(None)
        .await
        .unwrap();
    let store = SqliteSandboxRunStore::new(storage.pool.clone()).with_clock(clock.clone());
    Harness {
        store: Arc::new(store),
        clock,
        owner: owner(conversation.id),
        backend: Backend::Sqlite(storage),
    }
}

async fn memory_harness() -> Harness {
    let clock = Arc::new(FakeClock::new_at_seed());
    let store = Arc::new(InMemorySandboxRunStore::new().with_clock(clock.clone()));
    Harness {
        store: store.clone(),
        clock,
        owner: owner(Uuid::new_v4()),
        backend: Backend::Memory(store),
    }
}

fn call(tool: &str, result: Value) -> RunCall {
    RunCall {
        tool: tool.to_string(),
        arguments: json!({ "path": "notes.md", "limit": 10 }),
        result,
    }
}

/// A call whose encoded arguments and result take exactly `bytes`.
fn call_of_size(bytes: usize) -> RunCall {
    // `{}` is 2 bytes and the quotes of the result string are 2 more.
    RunCall {
        tool: "file-read".to_string(),
        arguments: json!({}),
        result: Value::String("x".repeat(bytes - 4)),
    }
}

async fn record(h: &Harness, run: &str, call: &RunCall) -> Appended {
    h.store.append(run, &h.owner, call).await.unwrap()
}

async fn read(h: &Harness, run: &str) -> Option<Vec<RunCall>> {
    h.store.calls(run, &h.owner).await.unwrap()
}

async fn returns_calls_in_the_order_they_were_appended(h: Harness) {
    let first = call("file-read", json!("a"));
    let second = call("web-fetch", json!({ "status": 200 }));
    assert_eq!(record(&h, "r1", &first).await, Appended::Recorded);
    assert_eq!(record(&h, "r1", &second).await, Appended::Recorded);
    assert_eq!(record(&h, "r1", &first).await, Appended::Recorded);
    record(&h, "r2", &second).await;

    assert_eq!(
        read(&h, "r1").await,
        Some(vec![first.clone(), second.clone(), first])
    );
    assert_eq!(read(&h, "r2").await, Some(vec![second]));
    assert_eq!(read(&h, "unknown").await, None);
}

async fn hides_a_run_from_another_conversation_persona_or_user(h: Harness) {
    record(&h, "r1", &call("file-read", json!("a"))).await;

    let others = [
        owner(Uuid::new_v4()),
        RunOwner {
            agent_id: "other".to_string(),
            ..h.owner.clone()
        },
        RunOwner {
            user_id: "user-2".to_string(),
            ..h.owner.clone()
        },
    ];
    for other in others {
        assert_eq!(
            h.store.calls("r1", &other).await.unwrap(),
            None,
            "{other:?}"
        );
    }
}

async fn refuses_to_append_to_another_owners_run(h: Harness) {
    let first = call("file-read", json!("a"));
    record(&h, "r1", &first).await;

    let other = RunOwner {
        user_id: "user-2".to_string(),
        ..h.owner.clone()
    };
    assert!(h.store.append("r1", &other, &first).await.is_err());
    assert_eq!(read(&h, "r1").await, Some(vec![first]));
}

async fn delete_run_removes_only_that_run(h: Harness) {
    let first = call("file-read", json!("a"));
    record(&h, "r1", &first).await;
    record(&h, "r2", &first).await;

    h.store.delete_run("r1").await.unwrap();
    h.store.delete_run("unknown").await.unwrap();

    assert_eq!(read(&h, "r1").await, None);
    assert_eq!(read(&h, "r2").await, Some(vec![first]));
}

async fn goes_with_its_conversation(h: Harness) {
    record(&h, "r1", &call("file-read", json!("a"))).await;

    h.delete_conversation().await;

    assert_eq!(read(&h, "r1").await, None);
}

async fn expires_24_hours_after_its_first_call(h: Harness) {
    let first = call("file-read", json!("a"));
    record(&h, "old", &first).await;
    h.clock.advance(Duration::from_secs(60 * 60));
    record(&h, "old", &first).await;
    record(&h, "young", &first).await;

    h.clock.advance(DAY - Duration::from_secs(60 * 60 + 1));
    assert_eq!(h.store.sweep_expired().await.unwrap(), 0);
    assert_eq!(read(&h, "old").await.map(|c| c.len()), Some(2));

    h.clock.advance(Duration::from_secs(1));
    assert_eq!(read(&h, "old").await, None, "expired before any sweep");
    assert_eq!(h.store.sweep_expired().await.unwrap(), 1, "runs swept");
    assert_eq!(h.store.sweep_expired().await.unwrap(), 0);
    assert_eq!(read(&h, "young").await, Some(vec![first]));
}

async fn keeps_a_run_of_exactly_the_limit(h: Harness) {
    let half = call_of_size(RUN_JOURNAL_MAX_BYTES / 2);
    assert_eq!(record(&h, "r1", &half).await, Appended::Recorded);
    assert_eq!(record(&h, "r1", &half).await, Appended::Recorded);
    assert_eq!(read(&h, "r1").await.map(|c| c.len()), Some(2));
}

async fn a_run_over_the_limit_is_not_resumable(h: Harness) {
    let half = call_of_size(RUN_JOURNAL_MAX_BYTES / 2);
    record(&h, "r1", &half).await;
    record(&h, "r1", &half).await;
    let small = call("file-read", json!("a"));

    assert_eq!(record(&h, "r1", &small).await, Appended::OverLimit);
    assert_eq!(read(&h, "r1").await, None);
    assert_eq!(
        record(&h, "r1", &small).await,
        Appended::OverLimit,
        "a later call must not start a partial journal"
    );
    assert_eq!(read(&h, "r1").await, None);

    assert_eq!(
        record(&h, "r2", &call_of_size(RUN_JOURNAL_MAX_BYTES + 1)).await,
        Appended::OverLimit,
        "one call over the limit"
    );
    assert_eq!(read(&h, "r2").await, None);
}

macro_rules! contract {
    ($($scenario:ident),+ $(,)?) => {
        mod sqlite {
            $(#[tokio::test]
            async fn $scenario() {
                super::$scenario(super::sqlite_harness().await).await;
            })+
        }
        mod memory {
            $(#[tokio::test]
            async fn $scenario() {
                super::$scenario(super::memory_harness().await).await;
            })+
        }
    };
}

contract!(
    returns_calls_in_the_order_they_were_appended,
    hides_a_run_from_another_conversation_persona_or_user,
    refuses_to_append_to_another_owners_run,
    delete_run_removes_only_that_run,
    goes_with_its_conversation,
    expires_24_hours_after_its_first_call,
    keeps_a_run_of_exactly_the_limit,
    a_run_over_the_limit_is_not_resumable,
);
