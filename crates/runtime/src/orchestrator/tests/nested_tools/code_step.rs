//! The tool caller of a workflow code step: the space's own, outside any turn.

use assistant_core::identity::{OrgId, SpaceId};
use assistant_core::nested_tools::{NestedCall, NestedSession};
use assistant_core::permission::{
    Decision, PermissionPolicy, PermissionRequest, ToolDecider, Verdict,
};

use super::*;

/// The workflow run the step belongs to.
const RUN: Uuid = Uuid::from_u128(7);

/// No rules of the organization's own, unlike [`Setup::default`].
fn setup(targets: &[Arc<Target>]) -> Setup {
    Setup {
        allow: &[],
        targets: targets.to_vec(),
        ..Default::default()
    }
}

/// The orchestrator of a space that has `setup`'s tools. It never calls its
/// model.
async fn space(
    setup: &Setup,
    customize: impl FnOnce(Orchestrator) -> Orchestrator,
) -> (Arc<Orchestrator>, Arc<StorageLayer>) {
    let (orch, storage) = build_customized("http://127.0.0.1:1", config(setup), customize).await;
    for target in &setup.targets {
        orch.executor.register_ambient_tool(target.clone());
    }
    (orch, storage)
}

async fn step(orch: &Orchestrator) -> Box<dyn NestedSession> {
    orch.code_step_session(RUN, OrgId::from("org_acme"), SpaceId::from("spc_beta"))
        .await
}

async fn call(caller: &Arc<dyn NestedToolCaller>, name: &str, args: Value) -> CallResult {
    let args = args.as_object().cloned().unwrap_or_default();
    timeout(Duration::from_secs(5), caller.call(name, args))
        .await
        .expect("a code step's call never waits for a person")
}

fn denied(result: &CallResult) -> bool {
    matches!(result, Err(NestedToolError::Denied(_)))
}

#[tokio::test]
async fn a_step_may_call_only_tools_that_are_callable_from_code() {
    let mine = Target::new("mine");
    let closed = Target::with("closed", false, || ToolOutput::success("no"));
    let rich = Target::rich_client("pictured");
    let setup = Setup {
        targets: vec![mine.clone(), closed.clone(), rich],
        ..Default::default()
    };
    let (orch, _) = space(&setup, |o| o).await;
    let session = step(&orch).await;
    let caller = session.caller();

    let listed: Vec<String> = caller.tools().into_iter().map(|t| t.code_name).collect();

    assert!(listed.iter().any(|n| n == "mine"), "{listed:?}");
    for name in ["closed", "pictured", "ask_user", "agent", "run_code"] {
        assert!(!listed.iter().any(|n| n == name), "{name} in {listed:?}");
        assert_eq!(
            call(&caller, name, json!({})).await,
            Err(NestedToolError::Unknown(name.to_owned()))
        );
    }
    assert_eq!(closed.runs(), 0);
}

#[tokio::test]
async fn the_organizations_rules_decide_and_nobody_is_asked() {
    let allowed = Target::new("allowed");
    let both = Target::new("both");
    let asked_for = Target::new("asked-for");
    let undecided = Target::new("undecided");
    let setup = Setup {
        allow: &["allowed", "both", "asked-for"],
        deny: &["both"],
        ask: &["asked-for"],
        targets: vec![
            allowed.clone(),
            both.clone(),
            asked_for.clone(),
            undecided.clone(),
        ],
        ..Default::default()
    };
    // Would say yes, were it asked.
    let person = Arc::new(Asked::default());
    let (orch, _) = space(&setup, |o| o.with_confirmation_callback(person.clone())).await;
    let session = step(&orch).await;
    let caller = session.caller();

    assert_eq!(
        call(&caller, "allowed", json!({})).await,
        Ok(json!("echoed"))
    );
    for name in ["both", "asked_for", "undecided"] {
        let result = call(&caller, name, json!({})).await;
        assert!(denied(&result), "{name}: {result:?}");
    }

    let ran: Vec<usize> = [&allowed, &both, &asked_for, &undecided]
        .map(|t| t.runs())
        .into();
    assert_eq!(ran, [1, 0, 0, 0]);
    assert!(
        person.calls.lock().unwrap().is_empty(),
        "somebody was asked"
    );
    assert_eq!(*caller.approval_waits().borrow(), 0);
}

struct AlwaysAllow(AtomicUsize);

#[async_trait]
impl ToolDecider for AlwaysAllow {
    async fn decide(&self, _req: &PermissionRequest<'_>) -> Decision {
        self.0.fetch_add(1, Ordering::SeqCst);
        Decision::new(Verdict::Allow, "scripted", "scripted").with_confidence(1.0)
    }
}

#[tokio::test]
async fn neither_a_saved_rule_nor_the_decision_model_grants_a_call() {
    let target = Target::new("mine");
    let setup = setup(std::slice::from_ref(&target));
    let saved = Arc::new(InMemoryToolPermissionRuleStore::new());
    // The workflow's author, and the caller a space's workflows run as.
    for user in ["alice", "system"] {
        saved
            .upsert(user, RuleEffect::Allow, "mine", None)
            .await
            .unwrap();
    }
    let model = Arc::new(AlwaysAllow(AtomicUsize::new(0)));
    let policy =
        PermissionPolicy::from_config(&config(&setup).permissions).with_model(model.clone());
    let rules = Arc::new(StoredUserRules::new(saved));
    let (orch, _) = space(&setup, |o| {
        o.with_permission_policy(policy).with_user_rules(rules)
    })
    .await;
    let session = step(&orch).await;
    let caller = session.caller();

    let result = call(&caller, "mine", json!({})).await;

    assert!(denied(&result), "{result:?}");
    assert_eq!(target.runs(), 0);
    assert_eq!(model.0.load(Ordering::SeqCst), 0, "the model was asked");
}

#[tokio::test]
async fn built_in_denies_and_confinement_hold_whatever_the_organization_allows() {
    let (orch, _) = space(&Setup::default(), |o| o).await;
    let session = step(&orch).await;
    let caller = session.caller();

    let sudo = call(&caller, "bash", json!({"command": "sudo true"})).await;
    let outside = call(&caller, "file_read", json!({"path": "/etc/hostname"})).await;

    assert!(denied(&sudo), "{sudo:?}");
    assert!(denied(&outside), "{outside:?}");
}

/// Records the context it ran under.
#[derive(Default)]
struct Context(Mutex<Option<ExecutionContext>>);

#[async_trait]
impl ToolHandler for Context {
    fn name(&self) -> &str {
        "context"
    }

    fn description(&self) -> &str {
        "records its context"
    }

    fn params_schema(&self) -> Value {
        json!({"type": "object"})
    }

    fn callable_from_code(&self) -> bool {
        true
    }

    async fn run(
        &self,
        _params: HashMap<String, Value>,
        ctx: &ExecutionContext,
    ) -> anyhow::Result<ToolOutput> {
        *self.0.lock().unwrap() = Some(ctx.clone());
        Ok(ToolOutput::success("seen"))
    }
}

#[tokio::test]
async fn a_step_acts_for_its_space_and_names_no_user() {
    let (orch, _) = space(&Setup::default(), |o| o).await;
    let context = Arc::new(Context::default());
    orch.executor.register_ambient_tool(context.clone());
    let session = step(&orch).await;
    let caller = session.caller();

    call(&caller, "context", json!({})).await.unwrap();

    let ctx = context.0.lock().unwrap().take().unwrap();
    assert_eq!(ctx.user_id, None);
    assert_eq!(ctx.org_id, Some(OrgId::from("org_acme")));
    assert_eq!(ctx.space_id, Some(SpaceId::from("spc_beta")));
    assert!(!ctx.interactive);
    assert!(matches!(ctx.interface, Interface::Scheduler));
    assert_eq!(ctx.conversation_id, RUN);
}

/// Offers `theirs` to any turn, and records whose tools were asked for.
struct Source {
    tool: Arc<Target>,
    asked: Mutex<Vec<(String, String, Option<UserId>)>>,
}

#[async_trait]
impl TurnToolSource for Source {
    async fn tools_for_turn(&self, scope: &TurnScope<'_>) -> Vec<Arc<dyn ToolHandler>> {
        self.asked.lock().unwrap().push((
            scope.org_slug.to_owned(),
            scope.space_slug.to_owned(),
            scope.user_id.cloned(),
        ));
        vec![self.tool.clone()]
    }
}

#[tokio::test]
async fn a_step_reaches_its_own_spaces_tools_and_no_others() {
    let integration = Target::new("integration");
    let source = Arc::new(Source {
        tool: integration.clone(),
        asked: Mutex::default(),
    });
    let elsewhere = Target::new("elsewhere");
    let (_other, _) = space(
        &Setup {
            targets: vec![elsewhere.clone()],
            ..Default::default()
        },
        |o| o,
    )
    .await;
    let (orch, _) = space(&Setup::default(), |o| {
        o.with_turn_tool_source(source.clone(), "acme", "beta")
    })
    .await;
    let session = step(&orch).await;
    let caller = session.caller();

    assert_eq!(
        call(&caller, "integration", json!({})).await,
        Ok(json!("echoed"))
    );
    assert_eq!(
        call(&caller, "elsewhere", json!({})).await,
        Err(NestedToolError::Unknown("elsewhere".to_owned()))
    );
    assert_eq!(elsewhere.runs(), 0);
    // No user: no one's personal integrations.
    assert_eq!(
        *source.asked.lock().unwrap(),
        [("acme".to_owned(), "beta".to_owned(), None)]
    );
}

#[tokio::test]
async fn a_step_makes_no_more_calls_than_a_run_of_code_may() {
    let target = Target::new("mine");
    let setup = Setup {
        max_calls: 2,
        targets: vec![target.clone()],
        ..Default::default()
    };
    let (orch, _) = space(&setup, |o| o).await;
    let session = step(&orch).await;
    let caller = session.caller();

    for _ in 0..2 {
        call(&caller, "mine", json!({})).await.unwrap();
    }

    assert_eq!(
        call(&caller, "mine", json!({})).await,
        Err(NestedToolError::CallLimit(2))
    );
    assert_eq!(target.runs(), 2);
}

#[tokio::test]
async fn ending_a_step_ends_its_calls_in_flight() {
    for drop_the_session in [false, true] {
        let hold = Hold::new();
        let target = Target::held("slow", &hold);
        let setup = Setup {
            targets: vec![target.clone()],
            ..Default::default()
        };
        let (orch, _) = space(&setup, |o| o).await;
        let session = step(&orch).await;
        let caller = session.caller();
        // On a task of its own, as the sandbox engine calls.
        let in_flight = tokio::spawn({
            let caller = caller.clone();
            async move { call(&caller, "slow", json!({})).await }
        });
        hold.started.notified().await;

        if drop_the_session {
            drop(session);
        } else {
            let summary = session.finish();
            let listed: Vec<_> = summary.calls.iter().map(|c| (&*c.tool, c.status)).collect();
            assert_eq!(listed, [("slow", "cancelled")]);
        }

        let result = in_flight.await.unwrap();
        assert!(denied(&result), "{result:?}");
        assert!(denied(&call(&caller, "slow", json!({})).await));
        hold.release();
        assert_eq!(hold.completed.load(Ordering::SeqCst), 0, "the tool ran on");
        assert_eq!(target.runs(), 1);
    }
}

#[tokio::test]
async fn a_finished_step_says_what_was_called_and_nothing_else() {
    let targets = [
        Target::new("fine"),
        Target::new("refused"),
        Target::with("broken", true, || ToolOutput::error("secret detail")),
    ];
    let setup = Setup {
        deny: &["refused"],
        targets: targets.to_vec(),
        ..Default::default()
    };
    let (orch, storage) = space(&setup, |o| o).await;
    let session = step(&orch).await;
    let caller = session.caller();
    for name in ["fine", "refused", "broken"] {
        let _ = call(&caller, name, json!({"secret": "detail"})).await;
    }

    let summary = session.finish();

    let listed: Vec<_> = summary.calls.iter().map(|c| (&*c.tool, c.status)).collect();
    assert_eq!(
        listed,
        [("fine", "ok"), ("refused", "denied"), ("broken", "error")]
    );
    assert!(!format!("{summary:?}").contains("secret"), "{summary:?}");
    assert_eq!(summary.discarded_files, 0);
    let _: Option<&NestedCall> = summary.calls.first();
    // No turn ran: nothing of it is a conversation's.
    let conversations =
        assistant_storage::SqliteConversationStore::for_agent(storage.pool.clone(), "default");
    assert!(conversations.list_conversations().await.unwrap().is_empty());
    assert!(conversations.load_history(RUN).await.unwrap().is_empty());
}

#[tokio::test]
async fn files_the_calls_attach_are_counted_and_dropped() {
    let target = Target::with("picture", true, || {
        ToolOutput::success("drawn").with_attachment(Attachment::new("a.png", "image/png", vec![1]))
    });
    let setup = Setup {
        targets: vec![target],
        ..Default::default()
    };
    let (orch, _) = space(&setup, |o| o).await;
    let session = step(&orch).await;
    call(&session.caller(), "picture", json!({})).await.unwrap();

    assert_eq!(session.finish().discarded_files, 1);
}
