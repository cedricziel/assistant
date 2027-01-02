//! A script that keeps calling the host is stopped.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use assistant_core::{CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use common::sandbox;
use common::tools::{Behaviour, FakeTools};

/// Run `code`, which may make five requests, with one tool `echo`. Returns how
/// often the tool ran too.
async fn run(code: &str) -> Option<(CodeOutcome, usize)> {
    run_limited(5, code).await
}

async fn run_limited(requests: usize, code: &str) -> Option<(CodeOutcome, usize)> {
    let sandbox = sandbox()?;
    let tools = FakeTools::new([("echo", Behaviour::Echo)]);
    let mut limits = CodeLimits::default();
    limits.max_tool_requests = requests;
    let run = sandbox.run(
        CodeRequest::new(code).with_limits(limits),
        Some(tools.clone()),
    );
    let outcome = tokio::time::timeout(Duration::from_secs(60), run)
        .await
        .expect("the run ends")
        .expect("the sandbox itself works");
    Some((outcome, tools.calls.count()))
}

const STOPPED: CodeStatus = CodeStatus::LimitExceeded(CodeLimit::ToolRequests);

#[tokio::test]
async fn a_script_may_make_as_many_requests_as_its_limit() {
    let Some((outcome, calls)) = run("for _ in range(5):\n\
         \x20   await tools.echo()\n\
         print('end')")
    .await
    else {
        return;
    };

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "end\n");
    assert_eq!(calls, 5);
}

#[tokio::test]
async fn one_request_more_stops_the_run() {
    let Some((outcome, calls)) = run("for _ in range(6):\n\
         \x20   await tools.echo()\n\
         print('not reached')")
    .await
    else {
        return;
    };

    assert_eq!(outcome.status, STOPPED, "{outcome:?}");
    assert_eq!(calls, 5);
}

#[tokio::test]
async fn refused_and_cancelled_requests_count_too() {
    let refused = |call: &str| {
        format!(
            "for _ in range(6):\n\
             \x20   try:\n\
             \x20       await {call}\n\
             \x20   except ToolError:\n\
             \x20       pass"
        )
    };
    let cancelled = "import _eryx\n\
                     for _ in range(6):\n\
                     \x20   status, state = _eryx._eryx_invoke_async('echo', '{}')\n\
                     \x20   if status == 2:\n\
                     \x20       _eryx.subtask_cancel_(state[0])\n\
                     \x20       _eryx.subtask_drop_(state[0])";

    for code in [
        refused("tools.nope()"),
        refused("tools.echo(text='x' * 1_000_000)"),
        cancelled.to_owned(),
    ] {
        let Some((outcome, _)) = run(&code).await else {
            return;
        };

        assert_eq!(outcome.status, STOPPED, "{code}: {outcome:?}");
    }
}

/// The script ends before the host has looked at its calls.
#[tokio::test]
async fn requests_made_just_before_the_end_count() {
    let Some((outcome, _)) = run("import _eryx\n\
         for _ in range(6):\n\
         \x20   _eryx._eryx_invoke_async('echo', '{}')")
    .await
    else {
        return;
    };

    assert_eq!(outcome.status, STOPPED, "{outcome:?}");
}

/// Without ever waiting, until the engine has no room for another call.
#[tokio::test]
async fn a_script_that_floods_the_host_is_stopped_for_that() {
    let Some((outcome, calls)) = run("import _eryx\n\
         while True:\n\
         \x20   _eryx._eryx_invoke_async('echo', '{}')")
    .await
    else {
        return;
    };

    assert_eq!(outcome.status, STOPPED, "{outcome:?}");
    assert!(calls <= 5, "{calls}");
}

/// More than the host takes in one turn of its task, were it held to a turn's
/// share of the thread.
fn requests_then_end(count: usize) -> String {
    format!(
        "import _eryx\n\
         for _ in range({count}):\n\
         \x20   _eryx._eryx_invoke_async('echo', '{{}}')\n\
         print('end')"
    )
}

#[tokio::test]
async fn every_request_over_a_large_limit_is_counted_just_before_the_end() {
    for limit in [128, 200, 2_000] {
        let Some((outcome, _)) = run_limited(limit, &requests_then_end(limit + 1)).await else {
            return;
        };

        assert_eq!(outcome.status, STOPPED, "{limit}: {outcome:?}");
    }
}

#[tokio::test]
async fn a_script_may_make_exactly_a_large_limit_just_before_the_end() {
    let Some((outcome, _)) = run_limited(2_000, &requests_then_end(2_000)).await else {
        return;
    };

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "end\n");
}

/// The test's runtime has one thread, which the run has to give up for the
/// ticks to happen.
#[tokio::test]
async fn other_tasks_get_their_turn_while_a_script_keeps_calling() {
    let ticks = Arc::new(AtomicUsize::new(0));
    let ticker = tokio::spawn({
        let ticks = ticks.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_millis(1)).await;
                ticks.fetch_add(1, Ordering::Relaxed);
            }
        }
    });

    // Computing, and calls that are each answered before the next.
    for work in ["sum(range(10_000))", "await tools.echo()"] {
        let code = format!(
            "import time\n\
             end = time.monotonic() + 1\n\
             while time.monotonic() < end:\n\
             \x20   {work}"
        );
        let before = ticks.load(Ordering::Relaxed);
        let Some((outcome, _)) = run_limited(usize::MAX, &code).await else {
            return;
        };

        assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
        // A second of slices of 10 ms leaves room for many.
        let turns = ticks.load(Ordering::Relaxed) - before;
        assert!(turns >= 20, "{work}: {turns} turns");
    }
    ticker.abort();
}
