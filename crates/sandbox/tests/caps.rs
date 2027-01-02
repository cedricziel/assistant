//! Concurrent runs are bounded.

mod common;

use std::sync::Arc;
use std::time::Duration;

use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{CodeLimits, CodeRequest, CodeSandbox, CodeStatus};
use common::{load, run};

fn one_slot(unfinished: usize) -> SandboxConfig {
    SandboxConfig {
        max_concurrent_runs: 1,
        max_unfinished_runs: unfinished,
        ..SandboxConfig::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_past_the_unfinished_cap_is_told_the_sandbox_is_busy() {
    let Some(sandbox) = load(&one_slot(1)) else {
        return;
    };
    let sandbox = Arc::new(sandbox);
    let first = tokio::spawn({
        let sandbox = sandbox.clone();
        async move {
            sandbox
                .run(CodeRequest::new("while True: pass"), None)
                .await
        }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;

    let second = run(&sandbox, "print(1)").await;
    first.abort();

    assert_eq!(second.status, CodeStatus::Busy);
    assert_eq!(second.stdout, "");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_a_run_frees_its_slot_within_a_second() {
    let Some(sandbox) = load(&one_slot(2)) else {
        return;
    };
    let sandbox = Arc::new(sandbox);
    let first = tokio::spawn({
        let sandbox = sandbox.clone();
        async move {
            sandbox
                .run(CodeRequest::new("while True: pass"), None)
                .await
        }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;

    first.abort();
    let next = tokio::time::timeout(Duration::from_secs(1), run(&sandbox, "pass"))
        .await
        .expect("the slot is free within a second");

    assert_eq!(next.status, CodeStatus::Completed);
}

#[tokio::test]
async fn time_in_the_queue_is_not_active_time() {
    let Some(sandbox) = load(&one_slot(2)) else {
        return;
    };
    let mut limits = CodeLimits::default();
    limits.max_active_time = Duration::from_millis(1500);
    let code = "import time\ntime.sleep(1)";
    let request = || CodeRequest::new(code).with_limits(limits.clone());

    let (first, second) = tokio::join!(sandbox.run(request(), None), sandbox.run(request(), None));

    assert_eq!(first.unwrap().status, CodeStatus::Completed);
    assert_eq!(second.unwrap().status, CodeStatus::Completed);
}
