//! The scripted sandbox stands in for a real one behind `Arc<dyn CodeSandbox>`.

use std::sync::Arc;
use std::time::Duration;

use assistant_core::nested_tools::{ApprovalWaits, NestedTool, NestedToolCaller, NestedToolError};
use assistant_core::{
    CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, ScriptResult,
};
use assistant_test_support::ScriptedCodeSandbox;
use async_trait::async_trait;
use serde_json::{Map, Value, json};
use tokio::sync::watch;

#[tokio::test]
async fn replays_outcomes_in_order_and_records_requests() {
    let first = CodeOutcome {
        stdout: "45\n".into(),
        result: ScriptResult::Json(json!({ "total": 45 })),
        ..CodeOutcome::default()
    };
    let second = CodeOutcome {
        status: CodeStatus::LimitExceeded(CodeLimit::Instructions),
        ..CodeOutcome::default()
    };
    let fake = Arc::new(
        ScriptedCodeSandbox::new()
            .with_outcome(first.clone())
            .with_outcome(second.clone()),
    );
    let sandbox: Arc<dyn CodeSandbox> = fake.clone();
    let mut limits = CodeLimits::default();
    limits.max_active_time = Duration::from_secs(1);

    let one = sandbox
        .run(CodeRequest::new("print(45)"), None)
        .await
        .unwrap();
    let two = sandbox
        .run(
            CodeRequest::new("while True: pass").with_limits(limits.clone()),
            None,
        )
        .await
        .unwrap();

    assert_eq!(one, first);
    assert_eq!(two, second);
    assert_eq!(
        fake.requests(),
        vec![
            CodeRequest::new("print(45)"),
            CodeRequest::new("while True: pass").with_limits(limits),
        ]
    );
}

struct NoTools;

#[async_trait]
impl NestedToolCaller for NoTools {
    fn tools(&self) -> Vec<NestedTool> {
        Vec::new()
    }

    fn approval_waits(&self) -> watch::Receiver<usize> {
        // Never waits for a person.
        ApprovalWaits::default().subscribe()
    }

    async fn call(
        &self,
        code_name: &str,
        _params: Map<String, Value>,
    ) -> Result<Value, NestedToolError> {
        Err(NestedToolError::Unknown(code_name.to_owned()))
    }
}

#[tokio::test]
async fn records_the_tool_caller_of_each_run() {
    let sandbox = ScriptedCodeSandbox::new()
        .with_outcome(CodeOutcome::default())
        .with_outcome(CodeOutcome::default());
    let tools: Arc<dyn NestedToolCaller> = Arc::new(NoTools);

    let request = CodeRequest::new("1");
    sandbox.run(request.clone(), None).await.unwrap();
    sandbox.run(request, Some(tools.clone())).await.unwrap();

    let callers = sandbox.tool_callers();
    assert!(callers[0].is_none());
    assert!(
        callers[1]
            .as_ref()
            .is_some_and(|caller| Arc::ptr_eq(caller, &tools))
    );
}

#[tokio::test]
async fn reports_a_scripted_sandbox_failure() {
    let sandbox = ScriptedCodeSandbox::new().with_failure("runtime did not load");

    let error = sandbox.run(CodeRequest::new("1"), None).await.unwrap_err();

    assert_eq!(error.to_string(), "runtime did not load");
}

#[tokio::test]
async fn fails_when_the_script_runs_out() {
    let sandbox = ScriptedCodeSandbox::new();

    let error = sandbox.run(CodeRequest::new("1"), None).await.unwrap_err();

    assert!(error.to_string().contains("no scripted outcome"), "{error}");
}
