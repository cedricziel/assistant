//! The scripted sandbox stands in for a real one behind `Arc<dyn CodeSandbox>`.

use std::sync::Arc;
use std::time::Duration;

use assistant_core::{
    CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, ScriptResult,
};
use assistant_test_support::ScriptedCodeSandbox;
use serde_json::json;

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

    let one = sandbox.run(CodeRequest::new("print(45)")).await.unwrap();
    let two = sandbox
        .run(CodeRequest::new("while True: pass").with_limits(limits.clone()))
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

#[tokio::test]
async fn reports_a_scripted_sandbox_failure() {
    let sandbox = ScriptedCodeSandbox::new().with_failure("runtime did not load");

    let error = sandbox.run(CodeRequest::new("1")).await.unwrap_err();

    assert_eq!(error.to_string(), "runtime did not load");
}

#[tokio::test]
async fn fails_when_the_script_runs_out() {
    let sandbox = ScriptedCodeSandbox::new();

    let error = sandbox.run(CodeRequest::new("1")).await.unwrap_err();

    assert!(error.to_string().contains("no scripted outcome"), "{error}");
}
