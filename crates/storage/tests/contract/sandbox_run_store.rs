//! Contract tests for the [`SandboxRunStore`] trait.

use std::sync::Arc;
use std::time::Duration;

use assistant_core::clock::FakeClock;
use assistant_storage::{
    ConversationStore, InMemorySandboxRunStore, RUN_JOURNAL_MAX_BYTES, Recording, RunCall,
    RunOwner, SandboxRunStore, SqliteSandboxRunStore, StorageLayer,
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

fn arguments() -> Value {
    json!({ "path": "notes.md", "limit": 10 })
}

/// A call as the store returns it.
fn call(seq: i64, tool: &str, result: Option<Value>) -> RunCall {
    RunCall {
        seq,
        tool: tool.to_string(),
        arguments: arguments(),
        result,
    }
}

async fn start(h: &Harness, run: &str, tool: &str) -> Option<i64> {
    h.store
        .start(run, &h.owner, tool, &arguments())
        .await
        .unwrap()
}

async fn finish(h: &Harness, run: &str, seq: i64, result: Value) -> Recording {
    h.store.finish(run, seq, &result).await.unwrap()
}

/// Start and finish one call.
async fn record(h: &Harness, run: &str) -> Recording {
    match start(h, run, "file-read").await {
        Some(seq) => finish(h, run, seq, json!("a")).await,
        None => Recording::OverLimit,
    }
}

/// Record a call whose encoded arguments and result take exactly `bytes`.
async fn record_of_size(h: &Harness, run: &str, bytes: usize) -> Recording {
    // `{}` is 2 bytes and the quotes of the result string are 2 more.
    let seq = h
        .store
        .start(run, &h.owner, "file-read", &json!({}))
        .await
        .unwrap();
    match seq {
        Some(seq) => finish(h, run, seq, Value::String("x".repeat(bytes - 4))).await,
        None => Recording::OverLimit,
    }
}

async fn read(h: &Harness, run: &str) -> Option<Vec<RunCall>> {
    h.store.calls(run, &h.owner).await.unwrap()
}

async fn returns_calls_in_the_order_they_started(h: Harness) {
    let first = start(&h, "r1", "file-read").await.unwrap();
    let second = start(&h, "r1", "web-fetch").await.unwrap();
    start(&h, "r2", "bash").await.unwrap();

    assert_eq!(
        finish(&h, "r1", second, json!({ "status": 200 })).await,
        Recording::Kept
    );
    assert_eq!(finish(&h, "r1", first, json!("a")).await, Recording::Kept);

    assert_eq!(
        read(&h, "r1").await,
        Some(vec![
            call(first, "file-read", Some(json!("a"))),
            call(second, "web-fetch", Some(json!({ "status": 200 }))),
        ])
    );
    assert_eq!(read(&h, "unknown").await, None);
}

async fn keeps_a_started_call_without_a_result(h: Harness) {
    let seq = start(&h, "r1", "bash").await.unwrap();

    assert_eq!(read(&h, "r1").await, Some(vec![call(seq, "bash", None)]));
}

async fn forgets_a_discarded_call(h: Harness) {
    let first = start(&h, "r1", "file-read").await.unwrap();
    let failed = start(&h, "r1", "bash").await.unwrap();
    finish(&h, "r1", first, json!("a")).await;

    h.store.discard("r1", failed).await.unwrap();
    h.store.discard("unknown", 1).await.unwrap();
    let last = start(&h, "r1", "web-fetch").await.unwrap();

    assert!(last > first, "{first} {last}");
    assert_eq!(
        read(&h, "r1").await,
        Some(vec![
            call(first, "file-read", Some(json!("a"))),
            call(last, "web-fetch", None),
        ])
    );
}

async fn hides_a_run_from_another_conversation_persona_or_user(h: Harness) {
    record(&h, "r1").await;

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

async fn refuses_to_start_a_call_in_another_owners_run(h: Harness) {
    record(&h, "r1").await;

    let other = RunOwner {
        user_id: "user-2".to_string(),
        ..h.owner.clone()
    };
    assert!(
        h.store
            .start("r1", &other, "bash", &arguments())
            .await
            .is_err()
    );
    assert_eq!(read(&h, "r1").await.map(|c| c.len()), Some(1));
}

async fn delete_run_removes_only_that_run(h: Harness) {
    record(&h, "r1").await;
    record(&h, "r2").await;

    h.store.delete_run("r1").await.unwrap();
    h.store.delete_run("unknown").await.unwrap();

    assert_eq!(read(&h, "r1").await, None);
    assert_eq!(read(&h, "r2").await.map(|c| c.len()), Some(1));
}

async fn goes_with_its_conversation(h: Harness) {
    record(&h, "r1").await;

    h.delete_conversation().await;

    assert_eq!(read(&h, "r1").await, None);
}

async fn expires_24_hours_after_its_first_call(h: Harness) {
    record(&h, "old").await;
    h.clock.advance(Duration::from_secs(60 * 60));
    record(&h, "old").await;
    record(&h, "young").await;

    h.clock.advance(DAY - Duration::from_secs(60 * 60 + 1));
    assert_eq!(h.store.sweep_expired().await.unwrap(), 0);
    assert_eq!(read(&h, "old").await.map(|c| c.len()), Some(2));

    h.clock.advance(Duration::from_secs(1));
    assert_eq!(read(&h, "old").await, None, "expired before any sweep");
    assert_eq!(h.store.sweep_expired().await.unwrap(), 1, "runs swept");
    assert_eq!(h.store.sweep_expired().await.unwrap(), 0);
    assert_eq!(read(&h, "young").await.map(|c| c.len()), Some(1));
}

async fn keeps_a_run_of_exactly_the_limit(h: Harness) {
    let half = RUN_JOURNAL_MAX_BYTES / 2;
    assert_eq!(record_of_size(&h, "r1", half).await, Recording::Kept);
    assert_eq!(record_of_size(&h, "r1", half).await, Recording::Kept);
    assert_eq!(read(&h, "r1").await.map(|c| c.len()), Some(2));
}

async fn a_run_over_the_limit_is_not_resumable(h: Harness) {
    let half = RUN_JOURNAL_MAX_BYTES / 2;
    record_of_size(&h, "r1", half).await;
    record_of_size(&h, "r1", half).await;

    // The arguments of one more call pass it.
    assert_eq!(start(&h, "r1", "file-read").await, None);
    assert_eq!(read(&h, "r1").await, None);
    assert_eq!(
        start(&h, "r1", "file-read").await,
        None,
        "a later call must not start a partial journal"
    );
    assert_eq!(read(&h, "r1").await, None);

    assert_eq!(
        record_of_size(&h, "r2", RUN_JOURNAL_MAX_BYTES + 1).await,
        Recording::OverLimit,
        "one result over the limit"
    );
    assert_eq!(read(&h, "r2").await, None);
}

async fn a_call_finished_after_its_run_passed_the_limit_is_not_kept(h: Harness) {
    let waiting = start(&h, "r1", "bash").await.unwrap();
    record_of_size(&h, "r1", RUN_JOURNAL_MAX_BYTES + 1).await;

    assert_eq!(
        finish(&h, "r1", waiting, json!("late")).await,
        Recording::OverLimit
    );
    assert_eq!(read(&h, "r1").await, None);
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
    returns_calls_in_the_order_they_started,
    keeps_a_started_call_without_a_result,
    forgets_a_discarded_call,
    hides_a_run_from_another_conversation_persona_or_user,
    refuses_to_start_a_call_in_another_owners_run,
    delete_run_removes_only_that_run,
    goes_with_its_conversation,
    expires_24_hours_after_its_first_call,
    keeps_a_run_of_exactly_the_limit,
    a_run_over_the_limit_is_not_resumable,
    a_call_finished_after_its_run_passed_the_limit_is_not_kept,
);
