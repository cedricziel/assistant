//! A script that keeps calling the host is stopped.

mod common;

use std::sync::Arc;
use std::time::Duration;

use assistant_core::{CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use common::sandbox;
use common::tools::{Behaviour, FakeTools};

/// Run `code`, which may make five requests, with one tool `echo`. Returns how
/// often the tool ran too.
async fn run(code: &str) -> Option<(CodeOutcome, usize)> {
    let sandbox = sandbox()?;
    let tools = FakeTools::new([("echo", Behaviour::Echo)]);
    let mut limits = CodeLimits::default();
    limits.max_tool_requests = 5;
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
