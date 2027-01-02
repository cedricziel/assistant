//! Nested calls that ask a person, over the real [`InteractionBroker`].

use assistant_core::permission::{
    Decision, PermissionPolicy, PermissionRequest, ToolDecider, Verdict,
};
use std::sync::atomic::AtomicBool;

use assistant_storage::InteractionStatus;

use super::*;
use crate::interaction::{InteractionOutcome, RespondError, Responder};

mod sandboxed;

const SOON: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Options {
    /// How long a prompt stays open; the broker's default otherwise.
    expire_after: Option<Duration>,
    model: Option<Arc<dyn ToolDecider>>,
    /// For a `detach` probe: what lets it leave its call behind.
    detach_after: Option<Arc<Hold>>,
    /// Where saved rules come from; the store of "always" answers otherwise.
    saved_rules: Option<Arc<dyn UserRuleSource>>,
}

/// A web turn under way, whose nested calls ask through the broker.
struct Approvals {
    stage: Arc<Stage>,
    store: Arc<InMemoryInteractionStore>,
    rules: Arc<InMemoryToolPermissionRuleStore>,
    broker: Arc<InteractionBroker>,
    events: mpsc::Receiver<OrchestratorEvent>,
    /// The turn's end of `events`, for filling it.
    sink: mpsc::WeakSender<OrchestratorEvent>,
    run_id: Uuid,
    turn: JoinHandle<()>,
}

/// One open prompt.
struct Prompt {
    id: String,
    tool: String,
}

/// A setup that allows only `probe` and `allowed`, so the rest asks.
fn asking(targets: &[&Arc<Target>]) -> Setup {
    Setup {
        allow: &["probe"],
        targets: targets.iter().map(|t| Arc::clone(t)).collect(),
        identity_user: Some("alice"),
        ..Default::default()
    }
}

impl Approvals {
    async fn start(setup: &Setup, args: Value, options: Options) -> Self {
        let store = Arc::new(InMemoryInteractionStore::new());
        let rules = Arc::new(InMemoryToolPermissionRuleStore::new());
        let mut broker =
            InteractionBroker::new(store.clone(), Arc::new(InteractionKinds::with_builtin()))
                .with_rules(rules.clone());
        if let Some(timeout) = options.expire_after {
            broker = broker.with_timeout(timeout);
        }
        let broker = Arc::new(broker);
        let policy = options.model.map(|model| {
            PermissionPolicy::from_config(&config(setup).permissions).with_model(model)
        });
        let callback = Arc::new(InteractiveConfirmation::new(broker.clone()));
        let saved = options
            .saved_rules
            .unwrap_or_else(|| Arc::new(StoredUserRules::new(rules.clone())));
        let stage = Stage::new(setup, args, |orch| {
            let orch = match policy {
                Some(policy) => orch.with_permission_policy(policy),
                None => orch,
            };
            orch.with_confirmation_callback(callback)
                .with_user_rules(saved)
        })
        .await;
        if let Some(hold) = options.detach_after {
            assert!(stage.probe.detach_after.set(hold).is_ok());
        }
        let stage = Arc::new(stage);

        let (events, sink, run_id, turn) = Self::spawn_turn(&stage);
        Self {
            stage,
            store,
            rules,
            broker,
            events,
            sink,
            run_id,
            turn,
        }
    }

    fn spawn_turn(
        stage: &Arc<Stage>,
    ) -> (
        mpsc::Receiver<OrchestratorEvent>,
        mpsc::WeakSender<OrchestratorEvent>,
        Uuid,
        JoinHandle<()>,
    ) {
        let (tx, events) = mpsc::channel(64);
        let sink = tx.downgrade();
        let run_id = Uuid::new_v4();
        let identity = TurnIdentity {
            user_id: Some(UserId("alice".into())),
            interactive: true,
            run_id: Some(run_id),
            ..Default::default()
        };
        let running = stage.clone();
        let turn = tokio::spawn(async move {
            running
                .orch
                .run_turn_streaming(
                    "do it",
                    running.conversation_id,
                    Interface::Web,
                    tx,
                    None,
                    vec![],
                    identity,
                )
                .await
                .unwrap();
        });
        (events, sink, run_id, turn)
    }

    /// Once this turn has ended, start one whose only tool call is `probe`
    /// with `args`.
    async fn next_turn(&mut self, args: Value) {
        let drain = async { while self.events.recv().await.is_some() {} };
        timeout(SOON, drain).await.expect("the turn to end");
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(ollama_tool_calls_with_args(&[("probe", args)])),
            )
            .with_priority(1)
            .up_to_n_times(1)
            .mount(&self.stage.server)
            .await;
        (self.events, self.sink, self.run_id, self.turn) = Self::spawn_turn(&self.stage);
    }

    /// The next prompt the turn puts to its owner.
    async fn prompt(&mut self) -> Prompt {
        let next = async {
            while let Some(event) = self.events.recv().await {
                if let OrchestratorEvent::InteractionRequested {
                    interaction_id,
                    request,
                    ..
                } = event
                {
                    return Prompt {
                        id: interaction_id,
                        tool: request["tool_name"].as_str().unwrap().to_owned(),
                    };
                }
            }
            panic!("the turn ended without asking");
        };
        timeout(SOON, next).await.expect("a prompt")
    }

    /// How the next prompt to close ended.
    async fn closed(&mut self) -> (String, InteractionOutcome) {
        let next = async {
            while let Some(event) = self.events.recv().await {
                if let OrchestratorEvent::InteractionResolved {
                    interaction_id,
                    outcome,
                    ..
                } = event
                {
                    return (interaction_id, outcome);
                }
            }
            panic!("the turn ended with its prompt open");
        };
        timeout(SOON, next).await.expect("the prompt to close")
    }

    /// Leave no room for another event until the test reads one.
    fn fill_stream(&self) {
        let sink = self.sink.upgrade().expect("the turn streams");
        let filler = || OrchestratorEvent::InteractionResolved {
            interaction_id: "filler".into(),
            kind: "filler".into(),
            resolved_at: chrono::Utc::now(),
            outcome: InteractionOutcome::Cancelled,
        };
        while sink.try_send(filler()).is_ok() {}
    }

    async fn answer(&self, prompt: &Prompt, decision: &str) -> Result<(), RespondError> {
        let conversation_id = self.stage.conversation_id.to_string();
        let run_id = self.run_id.to_string();
        let who = Responder {
            user_id: "alice",
            conversation_id: &conversation_id,
            run_id: &run_id,
        };
        self.broker
            .respond(&who, &prompt.id, json!({ "decision": decision }))
            .await
            .map(drop)
    }

    /// The status of every prompt the turn made, oldest first.
    async fn rows(&self) -> Vec<InteractionStatus> {
        self.store
            .list_for_conversation(&self.stage.conversation_id.to_string(), None)
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.status)
            .collect()
    }

    fn caller(&self) -> Arc<dyn NestedToolCaller> {
        let handed = self.stage.probe.handed.lock().unwrap().clone();
        handed.expect("probe was given a caller")
    }

    /// Wait until `count` calls wait for a person.
    async fn waiting(&self, count: usize) {
        let mut waits = self.caller().approval_waits();
        timeout(SOON, waits.wait_for(|waiting| *waiting == count))
            .await
            .unwrap_or_else(|_| panic!("never {count} calls waiting"))
            .unwrap();
    }

    async fn finish(mut self) -> Seen {
        let drain = async { while self.events.recv().await.is_some() {} };
        timeout(SOON, drain).await.expect("the turn to end");
        self.turn.await.unwrap();
        self.stage.seen()
    }
}

#[tokio::test]
async fn parallel_undecided_calls_are_asked_one_at_a_time() {
    let targets = [
        Target::new("nested-a"),
        Target::new("nested-b"),
        Target::new("nested-c"),
    ];
    let setup = asking(&[&targets[0], &targets[1], &targets[2]]);
    let args = json!({"tool": ["nested_a", "nested_b", "nested_c"], "parallel": true});
    let mut turn = Approvals::start(&setup, args, Options::default()).await;

    let mut asked = Vec::new();
    for (left, decision) in [(3, "reject_once"), (2, "allow_once"), (1, "allow_once")] {
        let prompt = turn.prompt().await;
        turn.waiting(left).await;
        assert!(turn.events.try_recv().is_err(), "one prompt at a time");
        assert_eq!(turn.rows().await.len(), 4 - left);
        turn.answer(&prompt, decision).await.unwrap();
        asked.push(prompt.tool);
    }
    let seen = turn.finish().await;

    assert_eq!(seen.results.iter().filter(|r| r.is_ok()).count(), 2);
    for target in &targets {
        // The rejected one did not run; the others had their own answer.
        let expected = usize::from(target.name != asked[0]);
        assert_eq!(target.runs(), expected, "{}", target.name);
    }
}

#[tokio::test]
async fn an_always_answer_settles_the_calls_already_queued() {
    for (decision, runs) in [("allow_always", 3), ("reject_always", 0)] {
        let target = Target::new("nested-echo");
        let args = json!({"tool": "nested_echo", "times": 3, "parallel": true});
        let mut turn = Approvals::start(&asking(&[&target]), args, Options::default()).await;

        let prompt = turn.prompt().await;
        turn.waiting(3).await;
        turn.answer(&prompt, decision).await.unwrap();
        let rows = turn.store.clone();
        let conversation = turn.stage.conversation_id.to_string();
        let seen = turn.finish().await;

        assert_eq!(
            rows.list_for_conversation(&conversation, None)
                .await
                .unwrap()
                .len(),
            1,
            "{decision}"
        );
        assert_eq!(target.runs(), runs, "{decision}");
        for result in &seen.results {
            assert_eq!(result.is_ok(), runs > 0, "{decision}: {result:?}");
        }
    }
}

#[tokio::test]
async fn a_call_that_needs_no_approval_does_not_wait_behind_one_that_does() {
    let hold = Hold::new();
    let ask = Target::new("nested-ask");
    let free = Target::held("nested-free", &hold);
    let mut setup = asking(&[&ask, &free]);
    setup.allow = &["probe", "nested-free"];
    let args = json!({"tool": ["nested_ask", "nested_free"], "parallel": true});
    let mut turn = Approvals::start(&setup, args, Options::default()).await;

    let prompt = turn.prompt().await;
    timeout(SOON, hold.started.notified())
        .await
        .expect("the allowed call runs while the other waits");
    turn.waiting(1).await;
    hold.release();
    turn.answer(&prompt, "allow_once").await.unwrap();
    turn.finish().await;

    assert_eq!((ask.runs(), free.runs()), (1, 1));
}

#[tokio::test]
async fn an_expired_approval_lets_the_next_one_be_asked() {
    let targets = [Target::new("nested-a"), Target::new("nested-b")];
    let args = json!({"tool": ["nested_a", "nested_b"], "parallel": true});
    let options = Options {
        expire_after: Some(Duration::from_millis(200)),
        ..Default::default()
    };
    let setup = asking(&[&targets[0], &targets[1]]);
    let mut turn = Approvals::start(&setup, args, options).await;

    turn.prompt().await;
    let (_, first) = turn.closed().await;
    turn.prompt().await;
    let (_, second) = turn.closed().await;
    let seen = turn.finish().await;

    assert_eq!(
        [first, second],
        [InteractionOutcome::Expired, InteractionOutcome::Expired]
    );
    for result in &seen.results {
        assert!(denial(result).contains("expired"), "{result:?}");
    }
    assert_eq!(targets[0].runs() + targets[1].runs(), 0);
}

/// A decision model that says "ask" once it is let.
struct SlowModel(Arc<Hold>);

#[async_trait]
impl ToolDecider for SlowModel {
    async fn decide(&self, req: &PermissionRequest<'_>) -> Decision {
        if req.tool_name != "probe" {
            self.0.wait().await;
        }
        Decision::new(Verdict::Ask, "decision-model", "unsure")
    }
}

#[tokio::test]
async fn the_decision_models_own_time_is_not_waiting_for_a_person() {
    let hold = Hold::new();
    let target = Target::new("nested-echo");
    let options = Options {
        model: Some(Arc::new(SlowModel(hold.clone()))),
        ..Default::default()
    };
    let mut turn = Approvals::start(&asking(&[&target]), call("nested_echo"), options).await;

    timeout(SOON, hold.started.notified()).await.unwrap();
    assert_eq!(*turn.caller().approval_waits().borrow(), 0);
    hold.release();
    let prompt = turn.prompt().await;
    turn.waiting(1).await;
    turn.answer(&prompt, "allow_once").await.unwrap();
    turn.finish().await;

    assert_eq!(target.runs(), 1);
}

#[tokio::test]
async fn stopping_the_turn_cancels_the_pending_approval() {
    let target = Target::new("nested-echo");
    let args = json!({"tool": "nested_echo", "times": 2, "parallel": true});
    let mut turn = Approvals::start(&asking(&[&target]), args, Options::default()).await;
    let prompt = turn.prompt().await;
    turn.waiting(2).await;
    let mut waits = turn.caller().approval_waits();

    // What `cancel_turn` does to a turn: its future is dropped.
    turn.turn.abort();

    assert_eq!(
        turn.closed().await,
        (prompt.id.clone(), InteractionOutcome::Cancelled)
    );
    let late = turn.answer(&prompt, "allow_always").await;
    assert!(matches!(late, Err(RespondError::Gone)), "{late:?}");
    timeout(SOON, waits.wait_for(|waiting| *waiting == 0))
        .await
        .unwrap()
        .unwrap();
    let drain = async { while turn.events.recv().await.is_some() {} };
    timeout(SOON, drain)
        .await
        .expect("nothing holds the stream");
    assert_eq!(turn.rows().await, [InteractionStatus::Cancelled]);
    assert!(turn.rules.list_for_user("alice").await.unwrap().is_empty());
    assert_eq!(target.runs(), 0);
}

#[tokio::test]
async fn the_end_of_the_outer_call_cancels_the_pending_approval() {
    let hold = Hold::new();
    let target = Target::new("nested-echo");
    let args = json!({"tool": "nested_echo", "detach": "return"});
    let options = Options {
        detach_after: Some(hold.clone()),
        ..Default::default()
    };
    let mut turn = Approvals::start(&asking(&[&target]), args, options).await;
    let prompt = turn.prompt().await;

    // The probe returns and leaves its call behind.
    hold.started.notify_one();

    assert_eq!(
        turn.closed().await,
        (prompt.id.clone(), InteractionOutcome::Cancelled)
    );
    let late = turn.answer(&prompt, "allow_always").await;
    assert!(matches!(late, Err(RespondError::Gone)), "{late:?}");
    denial(&turn.stage.detached().await.unwrap());
    assert!(turn.rules.list_for_user("alice").await.unwrap().is_empty());
    assert_eq!(target.runs(), 0);
}

/// A turn whose probe leaves the calls to the test.
async fn handing(target: &Arc<Target>) -> (Approvals, Arc<Hold>) {
    handing_with(target, Options::default()).await
}

/// [`handing`] with more options.
async fn handing_with(target: &Arc<Target>, options: Options) -> (Approvals, Arc<Hold>) {
    let hold = Hold::new();
    let options = Options {
        detach_after: Some(hold.clone()),
        ..options
    };
    let args = json!({"tool": "nested_echo", "hand": true});
    let turn = Approvals::start(&asking(&[target]), args, options).await;
    timeout(SOON, hold.started.notified()).await.unwrap();
    (turn, hold)
}

#[tokio::test]
async fn a_call_nobody_polls_neither_counts_as_waiting_nor_holds_the_prompt() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let mut first = Box::pin(caller.call("nested_echo", Map::new()));
    let mut second = Box::pin(caller.call("nested_echo", Map::new()));
    // Start both, then leave them alone.
    assert!(futures::poll!(&mut first).is_pending());
    assert!(futures::poll!(&mut second).is_pending());

    let prompt = turn.prompt().await;
    turn.answer(&prompt, "allow_once").await.unwrap();
    turn.waiting(1).await;
    let prompt = turn.prompt().await;
    turn.answer(&prompt, "allow_once").await.unwrap();
    turn.waiting(0).await;

    assert_eq!(first.await, Ok(json!("echoed")));
    assert_eq!(second.await, Ok(json!("echoed")));
    hold.release();
    turn.finish().await;
}

#[tokio::test]
async fn a_call_given_up_closes_its_prompt_while_the_turn_goes_on() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let mut kept = Box::pin(caller.call("nested_echo", Map::new()));
    let mut given_up = Box::pin(caller.call("nested_echo", Map::new()));
    let mut queued = Box::pin(caller.call("nested_echo", Map::new()));
    assert!(futures::poll!(&mut given_up).is_pending());
    let first = turn.prompt().await;
    assert!(futures::poll!(&mut queued).is_pending());
    assert!(futures::poll!(&mut kept).is_pending());
    turn.waiting(3).await;

    // What a timeout around the call does. The queued one first, so that it
    // cannot take the prompt over.
    drop(queued);
    turn.waiting(2).await;
    drop(given_up);

    assert_eq!(
        turn.closed().await,
        (first.id.clone(), InteractionOutcome::Cancelled)
    );
    let late = turn.answer(&first, "allow_always").await;
    assert!(matches!(late, Err(RespondError::Gone)), "{late:?}");
    assert_given_up(&timeout(SOON, kept).await.expect("refused"));
    hold.release();
    assert_eq!(turn.rows().await, [InteractionStatus::Cancelled]);
    assert!(turn.rules.list_for_user("alice").await.unwrap().is_empty());
    turn.finish().await;
    assert_eq!(target.runs(), 0);
}

#[tokio::test]
async fn a_queued_call_under_an_ask_rule_still_gets_its_own_prompt() {
    let target = Target::new("nested-echo");
    let mut setup = asking(&[&target]);
    setup.allow = &["*"];
    setup.ask = &["nested-echo"];
    let args = json!({"tool": "nested_echo", "times": 2, "parallel": true});
    let mut turn = Approvals::start(&setup, args, Options::default()).await;

    for left in [2, 1] {
        let prompt = turn.prompt().await;
        turn.waiting(left).await;
        turn.answer(&prompt, "allow_once").await.unwrap();
    }
    turn.finish().await;

    assert_eq!(target.runs(), 2);
}

#[tokio::test]
async fn a_call_no_approval_could_show_is_refused_without_queueing() {
    let target = Target::declaring_urls("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let mut shown = Box::pin(caller.call("nested_echo", Map::new()));
    assert!(futures::poll!(&mut shown).is_pending());
    let prompt = turn.prompt().await;

    let undeclared = Map::from_iter([("url".to_owned(), json!("docs.python.org"))]);
    let refused = timeout(SOON, caller.call("nested_echo", undeclared))
        .await
        .expect("refused while the other is still open");

    let reason = denial(&refused);
    assert!(reason.contains("does not declare 'url'"), "{reason}");
    turn.answer(&prompt, "allow_once").await.unwrap();
    assert_eq!(shown.await, Ok(json!("echoed")));
    hold.release();
    assert_eq!(turn.rows().await, [InteractionStatus::Resolved]);
    turn.finish().await;
    assert_eq!(target.runs(), 1);
}

#[tokio::test]
async fn an_always_answer_does_not_set_every_queued_call_running_at_once() {
    let hold = Hold::new();
    let target = Target::held("nested-echo", &hold);
    let args = json!({"tool": "nested_echo", "times": 20, "parallel": true});
    let mut turn = Approvals::start(&asking(&[&target]), args, Options::default()).await;

    let prompt = turn.prompt().await;
    turn.waiting(20).await;
    turn.answer(&prompt, "allow_always").await.unwrap();
    turn.waiting(0).await;
    // They stop waiting before their tools start.
    let eight = async {
        while target.runs() < 8 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(SOON, eight).await.expect("eight tools start");
    // Long enough for a ninth to start, were there room for one.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let ran_at_once = target.runs();
    hold.release();
    turn.finish().await;

    assert_eq!(ran_at_once, 8);
    assert_eq!(target.runs(), 20);
}

#[tokio::test]
async fn a_tool_replaced_while_its_call_waits_for_a_place_does_not_run() {
    let running = Hold::new();
    let target = Target::held("nested-echo", &running);
    let mut setup = asking(&[&target]);
    setup.allow = &["probe", "nested-echo"];
    let hold = Hold::new();
    let options = Options {
        detach_after: Some(hold.clone()),
        ..Default::default()
    };
    let args = json!({"tool": "nested_echo", "hand": true});
    let turn = Approvals::start(&setup, args, options).await;
    timeout(SOON, hold.started.notified()).await.unwrap();
    let caller = turn.caller();
    let call = || {
        let caller = caller.clone();
        tokio::spawn(async move { caller.call("nested_echo", Map::new()).await })
    };
    let first: Vec<_> = (0..8).map(|_| call()).collect();
    let all_running = async {
        while target.runs() < 8 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(SOON, all_running).await.expect("eight at work");
    let ninth = call();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!ninth.is_finished());

    let replacement = Target::plain("nested-echo", false, || ToolOutput::success("swapped"));
    let replacement = Arc::new(replacement);
    turn.stage
        .orch
        .executor
        .register_ambient_tool(replacement.clone());
    running.release();

    for call in first {
        assert_eq!(call.await.unwrap(), Ok(json!("echoed")));
    }
    let refused = ninth.await.unwrap();
    assert!(
        matches!(refused, Err(NestedToolError::Unknown(_))),
        "{refused:?}"
    );
    assert_eq!(replacement.runs(), 0);
    hold.release();
    turn.finish().await;
}

/// Whoever runs the code frees the call's place as it drops it. Did the call
/// still count as waiting then, another one at work would seem to wait too.
#[tokio::test]
async fn a_call_given_up_stops_waiting_at_once() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let waits = caller.approval_waits();
    let mut call = Box::pin(caller.call("nested_echo", Map::new()));
    assert!(futures::poll!(&mut call).is_pending());
    turn.prompt().await;
    assert_eq!(*waits.borrow(), 1);

    // No other task has run since.
    drop(call);
    assert_eq!(*waits.borrow(), 0);

    turn.closed().await;
    hold.release();
    turn.finish().await;
    assert_eq!(target.runs(), 0);
}

/// A prompt that cannot be taken back, as in a terminal.
struct Unanswerable(Arc<Notify>);

#[async_trait]
impl ConfirmationCallback for Unanswerable {
    async fn confirm(&self, _: ConfirmationRequest<'_>) -> ConfirmationAnswer {
        self.0.notify_one();
        std::future::pending().await
    }
}

/// A turn that asks at a terminal and leaves the calls to the test, which
/// releases the hold to end the outer call.
async fn at_a_terminal(
    target: &Arc<Target>,
) -> (
    JoinHandle<Ended>,
    Arc<dyn NestedToolCaller>,
    Arc<Hold>,
    Arc<Notify>,
) {
    let hold = Hold::new();
    let asked = Arc::new(Notify::new());
    let prompt = Arc::new(Unanswerable(asked.clone()));
    let args = json!({"tool": "nested_echo", "hand": true});
    let stage = Stage::new(&asking(&[target]), args, |orch| {
        orch.with_confirmation_callback(prompt)
    })
    .await;
    assert!(stage.probe.detach_after.set(hold.clone()).is_ok());
    let stage = Arc::new(stage);
    let running = stage.clone();
    let turn = tokio::spawn(async move { running.run(Turn::Web).await });
    timeout(SOON, hold.started.notified()).await.unwrap();
    let caller = stage.probe.handed.lock().unwrap().clone().unwrap();
    (turn, caller, hold, asked)
}

/// Else the run's clock would stand still for a question nobody needs answered.
#[tokio::test]
async fn a_call_given_up_stops_waiting_though_its_prompt_stays() {
    let target = Target::new("nested-echo");
    let (turn, caller, hold, asked) = at_a_terminal(&target).await;
    let mut waits = caller.approval_waits();

    let mut call = Box::pin(caller.call("nested_echo", Map::new()));
    assert!(futures::poll!(&mut call).is_pending());
    timeout(SOON, asked.notified()).await.expect("the prompt");
    let mut queued = Box::pin(caller.call("nested_echo", Map::new()));
    assert!(futures::poll!(&mut queued).is_pending());
    assert_eq!(*waits.borrow(), 2);
    drop(call);

    timeout(SOON, waits.wait_for(|waiting| *waiting == 1))
        .await
        .expect("the call stops waiting")
        .unwrap();
    // No second question goes up over the first.
    timeout(Duration::from_millis(100), asked.notified())
        .await
        .expect_err("a second prompt");
    hold.release();
    turn.abort();
}

#[tokio::test]
async fn a_call_kept_past_the_outer_call_stops_waiting_though_its_prompt_stays() {
    let target = Target::new("nested-echo");
    let (turn, caller, hold, asked) = at_a_terminal(&target).await;
    let mut waits = caller.approval_waits();
    let mut kept = Box::pin(caller.call("nested_echo", Map::new()));
    assert!(futures::poll!(&mut kept).is_pending());
    timeout(SOON, asked.notified()).await.expect("the prompt");

    // The probe returns; nobody gives the call up or polls it.
    hold.release();

    timeout(SOON, waits.wait_for(|waiting| *waiting == 0))
        .await
        .expect("the call stops waiting")
        .unwrap();
    turn.abort();
    drop(kept);
}

#[tokio::test]
async fn a_full_event_stream_does_not_keep_an_answered_call_waiting() {
    let targets = [Target::new("nested-a"), Target::new("nested-b")];
    let args = json!({"tool": ["nested_a", "nested_b"], "parallel": true});
    let setup = asking(&[&targets[0], &targets[1]]);
    let mut turn = Approvals::start(&setup, args, Options::default()).await;
    let first = turn.prompt().await;
    turn.waiting(2).await;

    turn.fill_stream();
    turn.answer(&first, "allow_once").await.unwrap();

    turn.waiting(1).await;
    // The app counts on the first closing before the second opens.
    let next = async {
        while let Some(event) = turn.events.recv().await {
            match event {
                OrchestratorEvent::InteractionResolved { interaction_id, .. }
                    if interaction_id == first.id =>
                {
                    return None;
                }
                OrchestratorEvent::InteractionRequested { interaction_id, .. } => {
                    return Some(interaction_id);
                }
                _ => {}
            }
        }
        panic!("the turn ended with its prompt open");
    };
    let out_of_order = timeout(SOON, next).await.expect("the first to close");
    assert_eq!(out_of_order, None);
    let second = turn.prompt().await;
    turn.answer(&second, "allow_once").await.unwrap();
    turn.finish().await;

    assert_eq!(targets[0].runs() + targets[1].runs(), 2);
}

/// The refusal is noted only once the stream takes the event: until then the
/// next call must not get to a person.
#[tokio::test]
async fn a_full_event_stream_holds_back_the_next_question_until_the_outer_call_ends() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let mut first = Box::pin(caller.call("nested_echo", Map::new()));
    let mut queued = Box::pin(caller.call("nested_echo", Map::new()));
    assert!(futures::poll!(&mut first).is_pending());
    let prompt = turn.prompt().await;
    assert!(futures::poll!(&mut queued).is_pending());
    turn.waiting(2).await;

    turn.fill_stream();
    turn.answer(&prompt, "reject_once").await.unwrap();
    turn.waiting(1).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(turn.rows().await.len(), 1);

    // The stream stays full.
    hold.release();
    turn.waiting(0).await;
    denial(&queued.await);
    turn.finish().await;
    assert_eq!(target.runs(), 0);
}

#[tokio::test]
async fn a_call_kept_but_not_polled_does_not_outlive_the_outer_call() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let mut kept = Box::pin(caller.call("nested_echo", Map::new()));
    assert!(futures::poll!(&mut kept).is_pending());
    let prompt = turn.prompt().await;

    // The probe returns; nobody gives the call up or polls it.
    hold.release();

    assert_eq!(
        turn.closed().await,
        (prompt.id.clone(), InteractionOutcome::Cancelled)
    );
    turn.finish().await;
    denial(&kept.await);
    assert_eq!(target.runs(), 0);
}

#[tokio::test]
async fn a_tool_replaced_while_its_call_queues_is_screened_again() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let url = Map::from_iter([("url".to_owned(), json!("docs.python.org"))]);
    let mut first = Box::pin(caller.call("nested_echo", Map::new()));
    let mut queued = Box::pin(caller.call("nested_echo", url));
    assert!(futures::poll!(&mut first).is_pending());
    let prompt = turn.prompt().await;
    assert!(futures::poll!(&mut queued).is_pending());
    turn.waiting(2).await;

    let replacement = Target::declaring_urls("nested-echo");
    turn.stage.orch.executor.register_ambient_tool(replacement);
    turn.answer(&prompt, "allow_once").await.unwrap();

    let refused = timeout(SOON, queued)
        .await
        .expect("refused without a question");
    let reason = denial(&refused);
    assert!(reason.contains("does not declare 'url'"), "{reason}");
    assert_eq!(first.await, Ok(json!("echoed")));
    assert_eq!(turn.rows().await, [InteractionStatus::Resolved]);
    hold.release();
    turn.finish().await;
}

#[tokio::test]
async fn an_identical_call_is_not_asked_again_once_refused() {
    for parallel in [false, true] {
        let target = Target::new("nested-echo");
        let args = json!({"tool": "nested_echo", "times": 3, "parallel": parallel});
        let mut turn = Approvals::start(&asking(&[&target]), args, Options::default()).await;

        let prompt = turn.prompt().await;
        turn.answer(&prompt, "reject_once").await.unwrap();
        let store = turn.store.clone();
        let conversation = turn.stage.conversation_id.to_string();
        let seen = turn.finish().await;

        let rows = store.list_for_conversation(&conversation, None).await;
        assert_eq!(rows.unwrap().len(), 1, "parallel: {parallel}");
        let reasons: Vec<&str> = seen.results.iter().map(denial).collect();
        assert!(reasons[1].contains("already refused"), "{reasons:?}");
        assert!(reasons[2].contains("already refused"), "{reasons:?}");
        assert_eq!(target.runs(), 0);
    }
}

#[tokio::test]
async fn an_identical_call_is_not_asked_again_once_expired() {
    let target = Target::new("nested-echo");
    let args = json!({"tool": "nested_echo", "times": 2});
    let options = Options {
        expire_after: Some(Duration::from_millis(200)),
        ..Default::default()
    };
    let mut turn = Approvals::start(&asking(&[&target]), args, options).await;

    turn.prompt().await;
    let store = turn.store.clone();
    let conversation = turn.stage.conversation_id.to_string();
    let seen = turn.finish().await;

    let rows = store.list_for_conversation(&conversation, None).await;
    assert_eq!(rows.unwrap().len(), 1);
    assert!(denial(&seen.results[1]).contains("already refused"));
}

#[tokio::test]
async fn the_same_tool_with_other_arguments_is_still_asked_about() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let page = |url: &str| Map::from_iter([("url".to_owned(), json!(url))]);

    for (url, decision) in [("a", "reject_once"), ("b", "allow_once")] {
        let mut call = Box::pin(caller.call("nested_echo", page(url)));
        assert!(futures::poll!(&mut call).is_pending());
        let prompt = turn.prompt().await;
        turn.answer(&prompt, decision).await.unwrap();
        assert_eq!(call.await.is_ok(), decision == "allow_once", "{url}");
    }

    hold.release();
    turn.finish().await;
    assert_eq!(target.runs(), 1);
}

#[tokio::test]
async fn after_three_refusals_nothing_undecided_is_asked_about() {
    for parallel in [false, true] {
        let targets = [
            Target::new("nested-a"),
            Target::new("nested-b"),
            Target::new("nested-c"),
            Target::new("nested-d"),
            Target::new("nested-free"),
        ];
        let mut setup = asking(&[
            &targets[0],
            &targets[1],
            &targets[2],
            &targets[3],
            &targets[4],
        ]);
        setup.allow = &["probe", "nested-free"];
        let tools = [
            "nested_a",
            "nested_b",
            "nested_c",
            "nested_d",
            "nested_free",
        ];
        let args = json!({"tool": tools, "parallel": parallel});
        let mut turn = Approvals::start(&setup, args, Options::default()).await;

        for asked in 0..3 {
            let prompt = turn.prompt().await;
            if parallel && asked == 0 {
                // The fourth is in line before anything is refused.
                turn.waiting(4).await;
            }
            turn.answer(&prompt, "reject_once").await.unwrap();
        }
        let store = turn.store.clone();
        let conversation = turn.stage.conversation_id.to_string();
        let seen = turn.finish().await;

        let rows = store.list_for_conversation(&conversation, None).await;
        assert_eq!(rows.unwrap().len(), 3, "parallel: {parallel}");
        let unasked = seen.results[..4]
            .iter()
            .filter(|result| denial(result).contains("3 calls"))
            .count();
        assert_eq!(unasked, 1, "parallel: {parallel}");
        // What the rules allow still runs.
        assert!(seen.results[4].is_ok());
        let ran: usize = targets.iter().map(|target| target.runs()).sum();
        assert_eq!(ran, 1);
    }
}

fn assert_given_up(result: &CallResult) {
    let reason = denial(result);
    assert!(reason.contains("gave up a question"), "{reason}");
}

fn page(url: &str) -> Map<String, Value> {
    Map::from_iter([("url".to_owned(), json!(url))])
}

/// What `asyncio.wait_for` around a call does, over and over: else every
/// timeout would buy the script another prompt.
#[tokio::test]
async fn a_question_given_up_after_it_was_shown_is_the_last_one() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let mut shown = Box::pin(caller.call("nested_echo", page("a")));
    assert!(futures::poll!(&mut shown).is_pending());
    turn.prompt().await;
    drop(shown);

    for url in ["a", "b"] {
        let refused = timeout(SOON, caller.call("nested_echo", page(url)))
            .await
            .expect("refused without a question");
        assert_given_up(&refused);
    }

    turn.closed().await;
    hold.release();
    assert_eq!(turn.rows().await, [InteractionStatus::Cancelled]);
    turn.finish().await;
    assert_eq!(target.runs(), 0);
}

#[tokio::test]
async fn a_call_given_up_while_queued_costs_nothing() {
    let target = Target::new("nested-echo");
    let (mut turn, hold) = handing(&target).await;
    let caller = turn.caller();
    let mut shown = Box::pin(caller.call("nested_echo", page("a")));
    let mut queued = Box::pin(caller.call("nested_echo", page("b")));
    assert!(futures::poll!(&mut shown).is_pending());
    let first = turn.prompt().await;
    assert!(futures::poll!(&mut queued).is_pending());
    turn.waiting(2).await;

    drop(queued);
    turn.answer(&first, "allow_once").await.unwrap();
    assert_eq!(shown.await, Ok(json!("echoed")));

    let mut later = Box::pin(caller.call("nested_echo", page("c")));
    assert!(futures::poll!(&mut later).is_pending());
    let second = turn.prompt().await;
    turn.answer(&second, "allow_once").await.unwrap();
    assert_eq!(later.await, Ok(json!("echoed")));

    hold.release();
    turn.finish().await;
    assert_eq!(target.runs(), 2);
}

/// The prompt stays on screen, so a call that queued behind it would wait for
/// an answer only to be refused.
#[tokio::test]
async fn a_prompt_that_stays_after_it_was_given_up_is_not_queued_behind() {
    let target = Target::new("nested-echo");
    let (turn, caller, hold, asked) = at_a_terminal(&target).await;
    let mut shown = Box::pin(caller.call("nested_echo", page("a")));
    assert!(futures::poll!(&mut shown).is_pending());
    timeout(SOON, asked.notified()).await.expect("the prompt");
    drop(shown);

    let refused = timeout(SOON, caller.call("nested_echo", page("b")))
        .await
        .expect("refused while the prompt is still up");

    assert_given_up(&refused);
    hold.release();
    turn.abort();
}

/// A script may leave a question behind by returning, and the model may then
/// run it again. A call the model makes itself is not the script's.
#[tokio::test]
async fn a_question_left_open_by_one_run_ends_the_asking_for_the_turn() {
    let target = Target::new("nested-echo");
    let mut setup = asking(&[&target]);
    setup.then = vec![("nested-echo", json!({})), ("probe", call("nested_echo"))];
    let hold = Hold::new();
    let options = Options {
        detach_after: Some(hold.clone()),
        ..Default::default()
    };
    let args = json!({"tool": "nested_echo", "hand": true});
    let mut turn = Approvals::start(&setup, args, options).await;
    timeout(SOON, hold.started.notified()).await.unwrap();
    let caller = turn.caller();
    let mut left = Box::pin(caller.call("nested_echo", page("a")));
    assert!(futures::poll!(&mut left).is_pending());
    turn.prompt().await;
    hold.release();

    let direct = turn.prompt().await;
    turn.answer(&direct, "allow_once").await.unwrap();

    turn.next_turn(call("nested_echo")).await;
    assert_given_up(&turn.stage.seen().results[0]);

    // The next turn asks again.
    let prompt = turn.prompt().await;
    turn.answer(&prompt, "allow_once").await.unwrap();
    let rows = turn.store.clone();
    let conversation = turn.stage.conversation_id.to_string();
    let seen = turn.finish().await;

    assert_eq!(seen.results, [Ok(json!("echoed"))]);
    let rows = rows.list_for_conversation(&conversation, None).await;
    assert_eq!(rows.unwrap().len(), 3);
    assert_eq!(target.runs(), 2);
}

/// Else the model could start the script again for the same questions.
#[tokio::test]
async fn refusals_hold_for_every_run_of_the_turn() {
    let targets = [
        Target::new("nested-a"),
        Target::new("nested-b"),
        Target::new("nested-c"),
        Target::new("nested-d"),
    ];
    let mut setup = asking(&[&targets[0], &targets[1], &targets[2], &targets[3]]);
    let again = json!({"tool": ["nested_a", "nested_c", "nested_d"]});
    setup.then = vec![("probe", again)];
    let args = json!({"tool": ["nested_a", "nested_b"]});
    let mut turn = Approvals::start(&setup, args, Options::default()).await;

    for _ in 0..3 {
        let prompt = turn.prompt().await;
        turn.answer(&prompt, "reject_once").await.unwrap();
    }
    let store = turn.store.clone();
    let conversation = turn.stage.conversation_id.to_string();
    let seen = turn.finish().await;

    let rows = store.list_for_conversation(&conversation, None).await;
    assert_eq!(rows.unwrap().len(), 3);
    assert!(denial(&seen.results[0]).contains("already refused"));
    assert!(denial(&seen.results[2]).contains("3 calls"));
}

/// Rejects every question, and counts them.
#[derive(Default)]
struct Rejecting(AtomicUsize);

#[async_trait]
impl ConfirmationCallback for Rejecting {
    async fn confirm(&self, _: ConfirmationRequest<'_>) -> ConfirmationAnswer {
        self.0.fetch_add(1, Ordering::SeqCst);
        ConfirmationAnswer::RejectOnce
    }
}

/// The loop for turns that bring their own tools keeps what its runs share,
/// as the streaming loop does.
#[tokio::test]
async fn refusals_hold_across_runs_where_a_turn_brings_its_own_tools() {
    let target = Target::new("nested-echo");
    let mut setup = asking(&[&target]);
    setup.then = vec![("probe", call("nested_echo"))];
    let person = Arc::new(Rejecting::default());
    let callback = person.clone();
    let stage = Stage::new(&setup, call("nested_echo"), |orch| {
        orch.with_confirmation_callback(callback)
    })
    .await;

    stage.run(Turn::Terminal).await;

    let reason = denial(&stage.seen().results[0]).to_owned();
    assert!(reason.contains("already refused"), "{reason}");
    assert_eq!(person.0.load(Ordering::SeqCst), 1);
}

/// A lookup of saved rules that stops once when armed.
struct StallingRules {
    armed: AtomicBool,
    hold: Arc<Hold>,
}

#[async_trait]
impl UserRuleSource for StallingRules {
    async fn rules_for(&self, _: &UserId) -> UserRules {
        if self.armed.swap(false, Ordering::SeqCst) {
            self.hold.wait().await;
        }
        UserRules::default()
    }
}

/// A queued call reads the rules again before it is put to anyone. Given up
/// while it does, nobody has seen it, so it costs nothing.
#[tokio::test]
async fn a_call_given_up_before_its_question_is_put_costs_nothing() {
    let target = Target::new("nested-echo");
    let rules = Arc::new(StallingRules {
        armed: AtomicBool::new(false),
        hold: Hold::new(),
    });
    let options = Options {
        saved_rules: Some(rules.clone()),
        ..Default::default()
    };
    let (mut turn, hold) = handing_with(&target, options).await;
    let caller = turn.caller();

    let mut given_up = Box::pin(caller.call("nested_echo", page("a")));
    assert!(futures::poll!(&mut given_up).is_pending());
    // Its task has not run yet, so the next lookup is the one before asking.
    rules.armed.store(true, Ordering::SeqCst);
    timeout(SOON, rules.hold.started.notified()).await.unwrap();
    drop(given_up);
    rules.hold.release();

    let mut later = Box::pin(caller.call("nested_echo", page("b")));
    assert!(futures::poll!(&mut later).is_pending());
    let prompt = turn.prompt().await;
    turn.answer(&prompt, "allow_once").await.unwrap();
    assert_eq!(later.await, Ok(json!("echoed")));
    hold.release();
    assert_eq!(turn.rows().await, [InteractionStatus::Resolved]);
    turn.finish().await;
}
