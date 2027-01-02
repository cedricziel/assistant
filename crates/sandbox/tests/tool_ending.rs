//! No tool call outlives its run.

mod common;

use std::sync::Arc;
use std::time::Duration;

use assistant_core::{CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use common::sandbox;
use common::tools::{Behaviour, Calls, FakeTools};
use tokio::sync::Barrier;

/// Starts two calls that never return, and waits until they reach the host.
const START: &str = "import asyncio\n\
                     first = asyncio.ensure_future(tools.hang())\n\
                     second = asyncio.ensure_future(tools.hang())\n\
                     await tools.started()\n";

/// `started` returns once both calls of `hang` are running.
fn hanging() -> Arc<FakeTools> {
    let all_three = Arc::new(Barrier::new(3));
    FakeTools::new([
        ("hang", Behaviour::HangAfter(all_three.clone())),
        ("started", Behaviour::Meet(all_three)),
    ])
}

async fn run(code: &str, limits: CodeLimits, tools: Arc<FakeTools>) -> Option<CodeOutcome> {
    let sandbox = sandbox()?;
    let run = sandbox.run(CodeRequest::new(code).with_limits(limits), Some(tools));
    let outcome = tokio::time::timeout(Duration::from_secs(30), run)
        .await
        .expect("the run ends")
        .expect("the sandbox itself works");
    Some(outcome)
}

fn assert_both_calls_stopped(calls: &Calls, how: &str) {
    assert_eq!(calls.count(), 3, "{how}: both calls started");
    assert_eq!(calls.running(), 0, "{how}: a call is still running");
    assert_eq!(
        calls.dropped.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "{how}"
    );
}

#[tokio::test]
async fn calls_still_running_stop_when_the_script_ends() {
    for (how, end) in [
        ("the script ends", "print('end')"),
        ("the script raises", "raise ValueError('bad')"),
        ("the script exits", "import os\nos._exit(0)"),
        ("the script gives up", "first.cancel()\nsecond.cancel()"),
    ] {
        let tools = hanging();

        let Some(outcome) = run(
            &format!("{START}{end}"),
            CodeLimits::default(),
            tools.clone(),
        )
        .await
        else {
            return;
        };

        assert_ne!(
            outcome.status,
            CodeStatus::LimitExceeded(CodeLimit::ActiveTime),
            "{how}"
        );
        assert_both_calls_stopped(&tools.calls, how);
    }
}

#[tokio::test]
async fn calls_still_running_stop_when_a_limit_stops_the_run() {
    let short = |change: fn(&mut CodeLimits)| {
        let mut limits = CodeLimits::default();
        change(&mut limits);
        limits
    };
    for (end, limits, limit) in [
        (
            "await asyncio.gather(first, second)",
            // The one limit that depends on the machine: the calls must start
            // within it.
            short(|limits| limits.max_active_time = Duration::from_secs(5)),
            CodeLimit::ActiveTime,
        ),
        (
            "while True: pass",
            short(|limits| limits.max_instructions = 500_000_000),
            CodeLimit::Instructions,
        ),
        (
            "x = bytearray(300_000_000)",
            CodeLimits::default(),
            CodeLimit::Memory,
        ),
    ] {
        let tools = hanging();

        let Some(outcome) = run(&format!("{START}{end}"), limits, tools.clone()).await else {
            return;
        };

        assert_eq!(
            outcome.status,
            CodeStatus::LimitExceeded(limit),
            "{outcome:?}"
        );
        assert_both_calls_stopped(&tools.calls, end);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_a_run_stops_its_calls_at_once() {
    let Some(sandbox) = sandbox() else { return };
    let tools = hanging();
    let run = tokio::spawn(sandbox.run(
        CodeRequest::new(format!("{START}await first")),
        Some(tools.clone()),
    ));
    // `started` has returned once it no longer counts as running.
    while tools.calls.count() < 3 || tools.calls.running() > 2 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    run.abort();
    let aborted = run.await;

    assert!(aborted.is_err_and(|error| error.is_cancelled()));
    // Nothing is left to finish the calls: they are gone with the run.
    assert_both_calls_stopped(&tools.calls, "the run is dropped");
}
