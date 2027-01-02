//! Runs are resource limited.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use assistant_core::{CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use assistant_sandbox::EryxSandbox;
use common::sandbox;

/// Fails the test, instead of hanging it, when a run is not stopped.
const GUARD: Duration = Duration::from_secs(30);

async fn run_with(sandbox: &EryxSandbox, code: &str, limits: CodeLimits) -> CodeOutcome {
    let run = sandbox.run(CodeRequest::new(code).with_limits(limits), None);
    tokio::time::timeout(GUARD, run)
        .await
        .expect("the run is stopped")
        .expect("the sandbox itself works")
}

fn limits(change: impl FnOnce(&mut CodeLimits)) -> CodeLimits {
    let mut limits = CodeLimits::default();
    change(&mut limits);
    limits
}

fn exceeded(limit: CodeLimit) -> CodeStatus {
    CodeStatus::LimitExceeded(limit)
}

#[tokio::test]
async fn an_endless_loop_stops_at_the_instruction_limit() {
    let Some(sandbox) = sandbox() else { return };
    let limits = limits(|l| l.max_instructions = 500_000_000);

    let outcome = run_with(sandbox, "while True: pass", limits).await;

    assert_eq!(outcome.status, exceeded(CodeLimit::Instructions));
}

#[tokio::test]
async fn running_and_waiting_both_stop_at_the_active_time_limit() {
    let Some(sandbox) = sandbox() else { return };
    let limits = limits(|l| l.max_active_time = Duration::from_millis(500));

    // Sleeping uses no instructions, so only the clock can stop it.
    for code in ["while True: pass", "import time\ntime.sleep(3600)"] {
        let outcome = run_with(sandbox, code, limits.clone()).await;

        assert_eq!(outcome.status, exceeded(CodeLimit::ActiveTime), "{code}");
    }
}

#[tokio::test]
async fn allocating_past_the_memory_limit_keeps_the_output() {
    let Some(sandbox) = sandbox() else { return };

    for code in [
        "x = bytearray(300_000_000)",
        "x = []\nwhile True: x.append(bytearray(1_000_000))",
        "x = []\nwhile True: x.append(str(len(x)) * 100)",
    ] {
        let code = format!("print('step 1')\n{code}");

        let outcome = run_with(sandbox, &code, CodeLimits::default()).await;

        assert_eq!(outcome.status, exceeded(CodeLimit::Memory), "{code}");
        assert_eq!(outcome.stdout, "step 1\n", "{code}");
    }
}

/// Output is held in the guest, and enough of it takes the interpreter down.
#[tokio::test]
async fn too_much_output_stops_at_the_memory_limit() {
    let Some(sandbox) = sandbox() else { return };
    let code = "for _ in range(200):\n    print('x' * 1_000_000)";

    let outcome = run_with(sandbox, code, CodeLimits::default()).await;

    assert_eq!(outcome.status, exceeded(CodeLimit::Memory));
}

#[tokio::test]
async fn the_memory_limit_is_the_requested_one() {
    let Some(sandbox) = sandbox() else { return };
    let code = "x = bytearray(100_000_000)";

    let allowed = run_with(sandbox, code, CodeLimits::default()).await;
    let lowered = limits(|l| l.max_memory_bytes = 64 * 1024 * 1024);
    let refused = run_with(sandbox, code, lowered).await;
    // Less than the interpreter needs to start at all.
    let tiny = limits(|l| l.max_memory_bytes = 1024 * 1024);
    let unstartable = run_with(sandbox, "pass", tiny).await;

    assert_eq!(allowed.status, CodeStatus::Completed);
    assert_eq!(refused.status, exceeded(CodeLimit::Memory));
    assert_eq!(unstartable.status, exceeded(CodeLimit::Memory));
}

#[tokio::test(flavor = "current_thread")]
async fn other_tasks_progress_during_an_endless_loop() {
    let Some(sandbox) = sandbox() else { return };
    let ticks = Arc::new(AtomicUsize::new(0));
    let ticker = tokio::spawn({
        let ticks = ticks.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_millis(10)).await;
                ticks.fetch_add(1, Ordering::Relaxed);
            }
        }
    });
    let limits = limits(|l| l.max_active_time = Duration::from_secs(1));

    run_with(sandbox, "while True: pass", limits).await;
    ticker.abort();

    let ticks = ticks.load(Ordering::Relaxed);
    assert!(ticks >= 10, "the other task ran {ticks} times in 1 s");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_a_run_stops_the_guest() {
    let Some(sandbox) = sandbox() else { return };
    let run = tokio::spawn(sandbox.run(CodeRequest::new("while True: pass"), None));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!run.is_finished(), "the guest is still looping");

    run.abort();
    // The guest runs inside the run's future, so a finished abort means
    // the guest is gone.
    let aborted = tokio::time::timeout(Duration::from_secs(1), run)
        .await
        .expect("the guest lets go within a second");

    assert!(aborted.is_err_and(|e| e.is_cancelled()));
}
