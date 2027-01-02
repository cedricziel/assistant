//! Stop reaches a turn that another process runs: two orchestrators over one
//! storage and one bus stand in for the web server and the turn worker.

use std::time::Duration;

use tokio::task::JoinHandle;
use uuid::Uuid;

use assistant_core::auth::AuthContext;
use assistant_core::identity::UserId;
use assistant_core::types::conversation::Interface;
use assistant_storage::{InteractionStatus, InteractionStore as _};

use super::*;
use crate::interaction::{InteractionBroker, InteractionKinds, InteractiveConfirmation};
use crate::orchestrator::{
    CancelOutcome, SubmitTurn, TURN_CANCELLED_BEFORE_START_MARKER, TURN_CANCELLED_MARKER,
};

mod record_failures;

/// Long enough that a turn held by it only ends when it is cancelled.
const NEVER: Duration = Duration::from_secs(600);

/// How long a test waits for something that must happen. Only a hang takes
/// this long, however loaded the host is.
const DEADLINE: Duration = Duration::from_secs(60);

/// How long a delayed LLM answer takes in tests that wait it out.
const ANSWER_DELAY: Duration = Duration::from_secs(1);

fn config() -> OrgConfig {
    let mut config = OrgConfig::default();
    config.memory.enabled = false;
    allow_all_tools(&mut config);
    config
}

/// One process of the installation: its own orchestrator over the shared
/// `storage` and bus.
async fn process(storage: &Arc<StorageLayer>, server: &MockServer) -> Arc<Orchestrator> {
    orchestrator_over(storage, ollama_llm(&server.uri()), config(), |o| o).await
}

/// A submitter that runs no worker, and a worker process.
async fn split(server: &MockServer) -> (Arc<Orchestrator>, Arc<Orchestrator>, Arc<StorageLayer>) {
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let web = process(&storage, server).await;
    let worker = process(&storage, server).await;
    (web, worker, storage)
}

/// The LLM answers with a call to `tool` after `delay`, once.
async fn mount_delayed_call(server: &MockServer, tool: &str, delay: Duration) {
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(delay)
                .set_body_json(ollama_tool_calls(&[tool])),
        )
        .up_to_n_times(1)
        .mount(server)
        .await;
    mount_answer(server, "done").await;
}

fn probe(orch: &Orchestrator) -> Arc<MockExtTool> {
    let tool = Arc::new(MockExtTool::new("probe"));
    orch.executor.register_ambient_tool(tool.clone());
    tool
}

fn submit(orch: &Arc<Orchestrator>, request_id: Uuid) -> JoinHandle<anyhow::Result<()>> {
    let orch = orch.clone();
    tokio::spawn(async move {
        let mut auth = AuthContext::system();
        auth.user_id = UserId::from("alice");
        orch.submit(
            SubmitTurn::new("go", Uuid::new_v4(), Interface::Web)
                .with_auth(&auth)
                .with_request_id(request_id)
                .with_interactive(true),
        )
        .await
        .map(|_| ())
    })
}

/// The message of the error a cancelled `submit` returns.
async fn cancelled(submit: JoinHandle<anyhow::Result<()>>) -> String {
    let message = tokio::time::timeout(DEADLINE, submit)
        .await
        .expect("submit must return after the cancel")
        .expect("join task")
        .expect_err("a cancelled submit returns an error")
        .to_string();
    assert!(message.contains(TURN_CANCELLED_MARKER), "got: {message}");
    message
}

fn spawn_worker(orch: &Arc<Orchestrator>) {
    let worker = orch.clone();
    tokio::spawn(async move { worker.run_worker("test-worker").await });
}

async fn llm_calls(server: &MockServer) -> usize {
    server.received_requests().await.unwrap_or_default().len()
}

async fn wait_for_llm_call(server: &MockServer) {
    wait_until("the turn to reach the LLM", || async {
        llm_calls(server).await == 1
    })
    .await;
}

async fn wait_until<F, Fut>(what: &str, condition: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    wait_within(DEADLINE, what, condition).await;
}

async fn wait_within<F, Fut>(limit: Duration, what: &str, mut condition: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + limit;
    while !condition().await {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn acked_requests(orch: &Orchestrator) -> usize {
    orch.bus()
        .list(
            topic::TURN_REQUEST,
            Some(assistant_core::MessageStatus::Done),
            100,
        )
        .await
        .unwrap()
        .len()
}

/// Hand the worker the one queued request again, as a bus redelivery does.
async fn redeliver(worker: &Orchestrator, request_id: Uuid) {
    let original = worker
        .bus()
        .list(topic::TURN_REQUEST, None, 1)
        .await
        .unwrap()
        .remove(0);
    worker
        .bus()
        .publish(
            assistant_core::PublishRequest::new(topic::TURN_REQUEST, original.payload)
                .with_agent_id(original.agent_id.unwrap())
                .with_conversation_id(original.conversation_id.unwrap())
                .with_batch_id(request_id),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn cancel_in_the_submitter_stops_the_turn_the_worker_runs() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "probe", ANSWER_DELAY).await;
    let (web, worker, _storage) = split(&server).await;
    let tool = probe(&worker);
    spawn_worker(&worker);
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    wait_for_llm_call(&server).await;

    assert_eq!(web.cancel_turn(request_id).await, CancelOutcome::Cancelled);

    let message = cancelled(turn).await;
    assert!(
        !message.contains(TURN_CANCELLED_BEFORE_START_MARKER),
        "the worker had started the turn; got: {message}"
    );
    assert_eq!(
        acked_requests(&worker).await,
        1,
        "the worker must have dropped the turn when submit returns"
    );
    tokio::time::sleep(ANSWER_DELAY * 2).await;
    assert_eq!(tool.calls(), 0, "a stopped turn must run no tool");
    assert_eq!(llm_calls(&server).await, 1);
}

#[tokio::test]
async fn cancel_in_a_third_process_stops_the_turn_and_its_waiter() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "probe", NEVER).await;
    let (web, worker, storage) = split(&server).await;
    let other = process(&storage, &server).await;
    spawn_worker(&worker);
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    wait_for_llm_call(&server).await;

    assert_eq!(
        other.cancel_turn(request_id).await,
        CancelOutcome::Cancelled
    );

    cancelled(turn).await;
    wait_until("the worker to drop the turn", || async {
        acked_requests(&worker).await == 1
    })
    .await;
}

#[tokio::test]
async fn a_turn_cancelled_before_the_claim_never_starts() {
    let server = MockServer::start().await;
    mount_answer(&server, "never").await;
    let (web, worker, storage) = split(&server).await;
    let other = process(&storage, &server).await;
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    wait_until("the request to be queued", || async {
        web.is_turn_in_flight(request_id).await
    })
    .await;

    // Nothing has claimed it and this process does not wait on it.
    assert_eq!(other.cancel_turn(request_id).await, CancelOutcome::NotFound);

    let message = cancelled(turn).await;
    assert!(
        message.contains(TURN_CANCELLED_BEFORE_START_MARKER),
        "got: {message}"
    );
    spawn_worker(&worker);
    wait_until("the stale request to be acked", || async {
        acked_requests(&worker).await == 1
    })
    .await;
    assert_eq!(llm_calls(&server).await, 0);
}

#[tokio::test]
async fn a_redelivered_cancelled_request_is_skipped() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "probe", NEVER).await;
    let (web, worker, _storage) = split(&server).await;
    spawn_worker(&worker);
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    wait_for_llm_call(&server).await;
    web.cancel_turn(request_id).await;
    cancelled(turn).await;

    redeliver(&worker, request_id).await;

    wait_until("the redelivery to be acked", || async {
        acked_requests(&worker).await == 2
    })
    .await;
    assert_eq!(llm_calls(&server).await, 1);
}

#[tokio::test]
async fn a_request_that_timed_out_never_starts() {
    let server = MockServer::start().await;
    mount_answer(&server, "never").await;
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let web = orchestrator_over(&storage, ollama_llm(&server.uri()), config(), |o| {
        o.with_submit_timeout(1)
    })
    .await;
    let worker = process(&storage, &server).await;

    let error = tokio::time::timeout(DEADLINE, submit(&web, Uuid::new_v4()))
        .await
        .unwrap()
        .unwrap()
        .expect_err("no worker answers in time");
    assert!(error.to_string().contains("timed out"), "got: {error}");

    spawn_worker(&worker);
    wait_until("the stale request to be acked", || async {
        acked_requests(&worker).await == 1
    })
    .await;
    assert_eq!(llm_calls(&server).await, 0);
}

#[tokio::test]
async fn cancelling_an_unknown_or_finished_turn_changes_nothing() {
    let server = MockServer::start().await;
    mount_answer(&server, "done").await;
    let (web, worker, _storage) = split(&server).await;
    spawn_worker(&worker);

    let unknown = Uuid::new_v4();
    assert_eq!(web.cancel_turn(unknown).await, CancelOutcome::NotFound);
    assert_eq!(web.cancel_turn(unknown).await, CancelOutcome::NotFound);

    let request_id = Uuid::new_v4();
    submit(&web, request_id).await.unwrap().unwrap();
    wait_until("the worker to finish the turn", || async {
        !worker.is_turn_in_flight(request_id).await
    })
    .await;
    assert_eq!(web.cancel_turn(request_id).await, CancelOutcome::NotFound);
    assert!(!web.is_turn_in_flight(request_id).await);
}

/// Each space keeps its cancellations in its own database.
#[tokio::test]
async fn a_cancel_in_one_space_does_not_stop_another_spaces_turn() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "probe", ANSWER_DELAY).await;
    let (web, worker, _storage) = split(&server).await;
    let (other_space, _other_storage) = build(&server.uri()).await;
    let tool = probe(&worker);
    spawn_worker(&worker);
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    wait_for_llm_call(&server).await;

    assert_eq!(
        other_space.cancel_turn(request_id).await,
        CancelOutcome::NotFound
    );

    tokio::time::timeout(DEADLINE, turn)
        .await
        .unwrap()
        .unwrap()
        .expect("the turn runs to its end");
    assert_eq!(tool.calls(), 1);
}

#[tokio::test]
async fn cancel_withdraws_the_pending_approval_of_a_remote_turn() {
    let server = MockServer::start().await;
    mount_delayed_call(&server, "probe", Duration::ZERO).await;
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let web = process(&storage, &server).await;
    let approvals = Arc::new(storage.interaction_store());
    let broker = Arc::new(InteractionBroker::new(
        approvals.clone(),
        Arc::new(InteractionKinds::with_builtin()),
    ));
    let mut asking = OrgConfig::default();
    asking.memory.enabled = false;
    let worker = orchestrator_over(&storage, ollama_llm(&server.uri()), asking, |o| {
        o.with_confirmation_callback(Arc::new(InteractiveConfirmation::new(broker)))
    })
    .await;
    let tool = probe(&worker);
    spawn_worker(&worker);
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    let run = request_id.to_string();
    wait_until("the approval to open", || async {
        !approvals
            .list_unemitted_for_run(&run)
            .await
            .unwrap()
            .is_empty()
    })
    .await;

    web.cancel_turn(request_id).await;
    cancelled(turn).await;

    let rows = approvals.list_unemitted_for_run(&run).await.unwrap();
    assert_eq!(
        rows.iter().map(|r| r.status).collect::<Vec<_>>(),
        [InteractionStatus::Cancelled],
        "the worker itself must withdraw the approval"
    );
    assert_eq!(tool.calls(), 0);
}

#[tokio::test]
async fn cancel_stops_the_subagent_process_of_a_remote_turn() {
    let server = MockServer::start().await;
    let task = "count the probes";
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ollama_tool_calls_with_args(&[(
                "agent",
                json!({"operations": [{"action": "spawn", "task": task}]}),
            )])),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    // The Subagent Process is next: it would call the tool after a delay.
    mount_delayed_call(&server, "probe", ANSWER_DELAY).await;
    let (web, worker, _storage) = split(&server).await;
    let tool = probe(&worker);
    spawn_worker(&worker);
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    wait_until("the Subagent Process to call the LLM", || async {
        llm_calls(&server).await == 2
    })
    .await;

    web.cancel_turn(request_id).await;
    cancelled(turn).await;

    tokio::time::sleep(ANSWER_DELAY * 2).await;
    assert_eq!(tool.calls(), 0, "the Subagent Process must stop too");
    assert_eq!(llm_calls(&server).await, 2);
}

/// With the shared record unreadable, a worker cannot tell whether a turn was
/// stopped, and a Stop cannot claim to have reached another process.
#[tokio::test]
async fn without_the_shared_record_nothing_runs_and_no_stop_is_claimed() {
    let server = MockServer::start().await;
    mount_answer(&server, "never").await;
    let (web, worker, storage) = split(&server).await;
    let request_id = Uuid::new_v4();
    let turn = submit(&web, request_id);
    wait_until("the request to be queued", || async {
        web.is_turn_in_flight(request_id).await
    })
    .await;
    sqlx::query("DROP TABLE turn_cancellations")
        .execute(&storage.pool)
        .await
        .unwrap();

    assert_eq!(web.cancel_turn(request_id).await, CancelOutcome::Failed);
    spawn_worker(&worker);
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert_eq!(llm_calls(&server).await, 0);
    assert!(
        !turn.is_finished(),
        "the submitter must not report a cancel"
    );
    turn.abort();
}
