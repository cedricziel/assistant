//! Stop while the database that carries it is locked, slow or failing.

use std::sync::atomic::AtomicBool;

use futures::FutureExt as _;
use sqlx::Sqlite;
use sqlx::pool::PoolConnection;

use assistant_core::MAX_TURN_REDELIVERIES;
use assistant_storage::InMemoryMessageBus;

use super::*;

/// A tool that works until it is stopped.
#[derive(Default)]
struct EndlessTool {
    started: AtomicBool,
    stopped: Arc<AtomicBool>,
}

/// Raises its flag when the tool's run is dropped.
struct Stopped(Arc<AtomicBool>);

impl Drop for Stopped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl ToolHandler for EndlessTool {
    fn name(&self) -> &str {
        "slow"
    }

    fn description(&self) -> &str {
        "never finishes"
    }

    fn params_schema(&self) -> Value {
        json!({"type": "object", "properties": {}})
    }

    async fn run(
        &self,
        _params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        let _stopped = Stopped(self.stopped.clone());
        self.started.store(true, Ordering::SeqCst);
        std::future::pending().await
    }
}

/// A turn that `worker` runs and `web` waits on, inside [`EndlessTool`].
async fn turn_in_a_tool(
    web: &Arc<Orchestrator>,
    worker: &Arc<Orchestrator>,
) -> (Arc<EndlessTool>, Uuid, JoinHandle<anyhow::Result<()>>) {
    let tool = Arc::new(EndlessTool::default());
    worker.executor.register_ambient_tool(tool.clone());
    spawn_worker(worker);
    let request_id = Uuid::new_v4();
    let turn = submit(web, request_id);
    wait_until("the tool to start", || async {
        tool.started.load(Ordering::SeqCst)
    })
    .await;
    (tool, request_id, turn)
}

/// Make the first `failures` writes that record a cancel fail. `RAISE(FAIL)`
/// keeps the row that counts them.
async fn refuse_stops(storage: &StorageLayer, failures: i64) {
    let trigger = format!(
        "CREATE TRIGGER refuse_stops BEFORE INSERT ON turn_cancellations \
         WHEN NEW.cancelled = 1 AND (SELECT COUNT(*) FROM refused_stops) < {failures} \
         BEGIN INSERT INTO refused_stops VALUES (1); SELECT RAISE(FAIL, 'injected'); END"
    );
    for statement in ["CREATE TABLE refused_stops (n INTEGER)", trigger.as_str()] {
        sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
            .execute(&storage.pool)
            .await
            .unwrap();
    }
}

/// More writes than [`refuse_stops`] will ever see.
const EVERY_TIME: i64 = i64::MAX;

async fn recorded(storage: &StorageLayer, request_id: Uuid) -> bool {
    storage
        .turn_cancellation_store()
        .is_cancelled(request_id)
        .await
        .unwrap()
}

#[tokio::test]
async fn stop_takes_effect_while_the_database_is_write_locked() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "slow", Duration::ZERO).await;
    let dir = tempfile::tempdir().unwrap();
    let storage = file_storage(&dir).await;
    let orch = process(&storage, &server).await;
    let (tool, request_id, turn) = turn_in_a_tool(&orch, &orch).await;
    wait_for_locks_without_limit(&storage).await;
    let mut other = storage.pool.acquire().await.unwrap();
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *other)
        .await
        .unwrap();

    let (token, _) = orch
        .turn_cancellations
        .read()
        .await
        .get(request_id)
        .unwrap();
    let mut stop = std::pin::pin!(orch.cancel_turn(request_id));
    assert!(
        stop.as_mut().now_or_never().is_none(),
        "the write must wait"
    );
    assert!(token.is_cancelled(), "the Stop waited before it fired");
    wait_until("the tool to be stopped", || async {
        tool.stopped.load(Ordering::SeqCst)
    })
    .await;

    sqlx::query("ROLLBACK").execute(&mut *other).await.unwrap();
    assert_eq!(stop.await, CancelOutcome::Cancelled);
    cancelled(turn).await;
}

#[tokio::test]
async fn a_stop_is_noticed_while_the_poll_waits_for_the_database() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "slow", Duration::ZERO).await;
    let (web, worker, storage) = split(&server).await;
    let (tool, request_id, turn) = turn_in_a_tool(&web, &worker).await;
    let mut held = Vec::new();
    for _ in 0..storage.pool.options().get_max_connections() {
        held.push(storage.pool.acquire().await.unwrap());
    }
    // The worker's next poll is now waiting for a connection.
    tokio::time::sleep(Duration::from_millis(400)).await;

    let stop = tokio::spawn({
        let worker = worker.clone();
        async move { worker.cancel_turn(request_id).await }
    });
    // Shorter than the 30 s after which the poll gives up on a connection and
    // would notice the token anyway.
    wait_within(
        Duration::from_secs(20),
        "the tool to be stopped",
        || async { tool.stopped.load(Ordering::SeqCst) },
    )
    .await;

    drop(held);
    assert_eq!(stop.await.unwrap(), CancelOutcome::Cancelled);
    cancelled(turn).await;
}

#[tokio::test]
async fn a_stop_is_recorded_again_after_a_short_failure() {
    let server = MockServer::start().await;
    let (web, _worker, storage) = split(&server).await;
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    wait_until("the request to be queued", || async {
        web.is_turn_in_flight(request_id).await
    })
    .await;
    refuse_stops(&storage, 2).await;

    assert_eq!(web.cancel_turn(request_id).await, CancelOutcome::Cancelled);

    assert!(recorded(&storage, request_id).await);
    cancelled(turn).await;
}

#[tokio::test]
async fn a_cancelled_turn_is_not_acked_before_its_stop_is_recorded() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "slow", Duration::ZERO).await;
    let (web, worker, storage) = split(&server).await;
    let (_tool, request_id, turn) = turn_in_a_tool(&web, &worker).await;
    // More than `cancel_turn` tries, so the worker must go on trying.
    refuse_stops(&storage, 6).await;
    for statement in [
        "CREATE TABLE early_acks (n INTEGER)",
        "CREATE TRIGGER watch_acks AFTER UPDATE OF status ON bus_messages \
         WHEN NEW.topic = 'turn.request' AND NEW.status = 'done' \
         AND NOT EXISTS (SELECT 1 FROM turn_cancellations WHERE cancelled = 1) \
         BEGIN INSERT INTO early_acks VALUES (1); END",
    ] {
        sqlx::query(statement).execute(&storage.pool).await.unwrap();
    }

    assert_eq!(
        worker.cancel_turn(request_id).await,
        CancelOutcome::Cancelled
    );

    wait_until("the worker to ack the turn", || async {
        acked_requests(&worker).await == 1
    })
    .await;
    let early: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM early_acks")
        .fetch_one(&storage.pool)
        .await
        .unwrap();
    assert_eq!(early, 0, "acked without a record");
    assert!(recorded(&storage, request_id).await);
    cancelled(turn).await;
}

#[tokio::test]
async fn a_stop_that_was_never_recorded_is_honoured_on_redelivery() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "slow", Duration::ZERO).await;
    let (web, worker, storage) = split(&server).await;
    let (_tool, request_id, turn) = turn_in_a_tool(&web, &worker).await;
    refuse_stops(&storage, EVERY_TIME).await;
    worker.cancel_turn(request_id).await;
    wait_until("the retries to be used up", || async {
        acked_requests(&worker).await == 1
    })
    .await;

    redeliver(&worker, request_id).await;

    wait_until("the redelivery to be acked", || async {
        acked_requests(&worker).await == 2
    })
    .await;
    assert_eq!(llm_calls(&server).await, 1, "the stopped turn ran again");
    turn.abort();
}

#[tokio::test]
async fn a_timed_out_turn_is_recorded_once_the_database_recovers() {
    let server = MockServer::start().await;
    mount_answer(&server, "never").await;
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let web = orchestrator_over(&storage, ollama_llm(&server.uri()), config(), |o| {
        o.with_submit_timeout(1)
    })
    .await;
    let worker = process(&storage, &server).await;
    // More than the first, short, attempt to record the stop tries.
    refuse_stops(&storage, 6).await;
    let request_id = Uuid::new_v4();

    submit(&web, request_id)
        .await
        .unwrap()
        .expect_err("no worker answers in time");

    assert!(recorded(&storage, request_id).await);
    spawn_worker(&worker);
    wait_until("the stale request to be acked", || async {
        acked_requests(&worker).await == 1
    })
    .await;
    assert_eq!(llm_calls(&server).await, 0);
}

#[tokio::test]
async fn a_turn_that_cannot_be_claimed_fails_on_its_last_delivery() {
    let server = MockServer::start().await;
    mount_answer(&server, "never").await;
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let web = process(&storage, &server).await;
    let worker = orchestrator_over(&storage, ollama_llm(&server.uri()), config(), |o| {
        o.with_turn_defer_delay(Duration::from_millis(10))
    })
    .await;
    sqlx::query("DROP TABLE turn_cancellations")
        .execute(&storage.pool)
        .await
        .unwrap();
    spawn_worker(&worker);

    let error = tokio::time::timeout(DEADLINE, submit(&web, Uuid::new_v4()))
        .await
        .expect("the submitter must hear about the failure")
        .unwrap()
        .expect_err("the turn cannot run");

    assert!(error.to_string().contains("stopped"), "got: {error}");
    assert_eq!(llm_calls(&server).await, 0);
    let request = worker
        .bus()
        .list(topic::TURN_REQUEST, None, 1)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(request.delivery_count, MAX_TURN_REDELIVERIES);
}

#[tokio::test]
async fn a_cancelled_submit_records_its_cancel_once() {
    let server = MockServer::start().await;
    let (web, _worker, storage) = split(&server).await;
    let request_id = Uuid::new_v4();
    // A worker elsewhere holds the turn and does not let go.
    storage
        .turn_cancellation_store()
        .claim(request_id)
        .await
        .unwrap();
    for statement in [
        "CREATE TABLE stop_writes (n INTEGER)",
        "CREATE TRIGGER count_stops AFTER UPDATE OF cancelled ON turn_cancellations \
         BEGIN INSERT INTO stop_writes VALUES (1); END",
    ] {
        sqlx::query(statement).execute(&storage.pool).await.unwrap();
    }

    assert!(web.await_turn_stop(request_id).await, "it had started");

    let writes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stop_writes")
        .fetch_one(&storage.pool)
        .await
        .unwrap();
    assert_eq!(writes, 1);
}

/// A space database in a file, where another connection can hold the write
/// lock while this pool's statements wait out their `busy_timeout` of 5 s.
async fn file_storage(dir: &tempfile::TempDir) -> Arc<StorageLayer> {
    Arc::new(
        StorageLayer::new(&dir.path().join("space.db"))
            .await
            .unwrap(),
    )
}

/// Hold the write lock of `storage` for `duration`.
async fn lock_for(storage: &StorageLayer, duration: Duration) -> JoinHandle<()> {
    let mut other: PoolConnection<Sqlite> = storage.pool.acquire().await.unwrap();
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *other)
        .await
        .unwrap();
    tokio::spawn(async move {
        tokio::time::sleep(duration).await;
        sqlx::query("ROLLBACK").execute(&mut *other).await.unwrap();
    })
}

/// Let every statement of `storage` wait for a lock as long as a test runs, so
/// that nothing can go on by giving up on a write.
async fn wait_for_locks_without_limit(storage: &StorageLayer) {
    let mut all = Vec::new();
    for _ in 0..storage.pool.options().get_max_connections() {
        let mut connection = storage.pool.acquire().await.unwrap();
        sqlx::query("PRAGMA busy_timeout = 600000;")
            .execute(&mut *connection)
            .await
            .unwrap();
        all.push(connection);
    }
}

/// A worker in this process has taken `request_id` and not let go of it.
async fn runs_here(orch: &Orchestrator, request_id: Uuid) -> bool {
    let entry = orch.turn_cancellations.read().await.get(request_id);
    entry.is_some_and(|(_, running)| running)
}

#[tokio::test]
async fn a_stop_during_a_failing_claim_keeps_the_turn_from_running() {
    let server = MockServer::start().await;
    mount_answer(&server, "never").await;
    let dir = tempfile::tempdir().unwrap();
    let storage = file_storage(&dir).await;
    // The bus is not in the locked database, so the request gets delivered.
    let bus: Arc<dyn MessageBus> = Arc::new(InMemoryMessageBus::new());
    let orch = orchestrator_on_bus(&storage, bus, ollama_llm(&server.uri()), config(), |o| {
        o.with_turn_defer_delay(Duration::from_millis(100))
    })
    .await;
    let request_id = Uuid::new_v4();
    let turn = submit(&orch, request_id);
    wait_until("the request to be queued", || async {
        let queued = orch.bus().list(topic::TURN_REQUEST, None, 1).await;
        !queued.unwrap().is_empty()
    })
    .await;
    // Longer than the claim waits, so the first claim fails.
    let lock = lock_for(&storage, Duration::from_secs(7)).await;
    spawn_worker(&orch);
    wait_until("the worker to take the turn", || async {
        runs_here(&orch, request_id).await
    })
    .await;

    assert_eq!(orch.cancel_turn(request_id).await, CancelOutcome::Cancelled);

    lock.await.unwrap();
    wait_until("the request to be acked", || async {
        acked_requests(&orch).await == 1
    })
    .await;
    assert_eq!(llm_calls(&server).await, 0, "the stopped turn ran");
    turn.abort();
}

#[tokio::test]
async fn a_stop_that_fires_a_token_but_is_not_recorded_is_remembered() {
    let server = MockServer::start().await;
    let (_web, worker, storage) = split(&server).await;
    let unrecorded = Uuid::new_v4();
    let recorded = Uuid::new_v4();
    for id in [unrecorded, recorded] {
        worker.turn_cancellations.write().await.start(id);
    }

    assert_eq!(worker.cancel_turn(recorded).await, CancelOutcome::Cancelled);
    refuse_stops(&storage, EVERY_TIME).await;
    assert_eq!(
        worker.cancel_turn(unrecorded).await,
        CancelOutcome::Cancelled
    );

    let remembered = worker.turn_cancellations.read().await;
    assert!(remembered.is_unrecorded(unrecorded));
    assert!(!remembered.is_unrecorded(recorded));
}

#[tokio::test]
async fn recording_a_cancel_gives_up_after_its_time_limit() {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let storage = file_storage(&dir).await;
    let orch = process(&storage, &server).await;
    let _lock = lock_for(&storage, NEVER).await;

    // Six attempts that each waited out `busy_timeout` would take 30 s.
    tokio::time::timeout(Duration::from_secs(20), orch.persist_cancel(Uuid::new_v4()))
        .await
        .expect("one limit covers every attempt");
}

/// A process whose bus can be told to fail the reads of turn results.
async fn process_with_spy_bus(
    storage: &Arc<StorageLayer>,
    server: &MockServer,
    result_read_retry: Duration,
) -> (Arc<Orchestrator>, Arc<SpyBus>) {
    let bus = SpyBus::new(Arc::new(storage.message_bus()));
    let orch = orchestrator_on_bus(
        storage,
        bus.clone(),
        ollama_llm(&server.uri()),
        config(),
        |o| o.with_result_read_retry(result_read_retry),
    )
    .await;
    (orch, bus)
}

#[tokio::test]
async fn submit_outlasts_a_database_it_cannot_read_the_result_from() {
    let server = MockServer::start().await;
    mount_answer(&server, "done").await;
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let (orch, bus) = process_with_spy_bus(&storage, &server, NEVER).await;
    bus.results_unreadable.store(true, Ordering::SeqCst);
    spawn_worker(&orch);
    let turn = submit(&orch, Uuid::new_v4());
    wait_until("the turn to end and a read to fail", || async {
        acked_requests(&orch).await == 1 && bus.failed_reads.load(Ordering::SeqCst) > 0
    })
    .await;

    bus.results_unreadable.store(false, Ordering::SeqCst);

    turn.await.unwrap().expect("the result is still delivered");
}

#[tokio::test]
async fn submit_stops_the_turn_when_it_gives_up_reading_the_result() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "slow", Duration::ZERO).await;
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let (orch, bus) = process_with_spy_bus(&storage, &server, Duration::from_millis(100)).await;
    let (tool, _request_id, turn) = turn_in_a_tool(&orch, &orch).await;

    bus.results_unreadable.store(true, Ordering::SeqCst);

    let error = turn.await.unwrap().expect_err("the read kept failing");
    assert!(
        error.to_string().contains("could not read the turn result"),
        "got: {error}"
    );
    wait_until("the stopped turn to be acked", || async {
        acked_requests(&orch).await == 1
    })
    .await;
    assert!(tool.stopped.load(Ordering::SeqCst), "the turn ran on");
}
