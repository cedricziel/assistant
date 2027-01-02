//! What waiting for a person does to a run's time and to its slot, with the real
//! interpreter.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{CodeLimit, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use assistant_sandbox::EryxSandbox;
use common::tools::{Behaviour, FakeTools};
use common::{load, sandbox};
use tokio::sync::Barrier;

/// Longer than the active time the tests give a run.
const SLOW_ANSWER: Duration = Duration::from_secs(4);

async fn run(
    sandbox: &EryxSandbox,
    code: &str,
    tools: Arc<FakeTools>,
    total_secs: u64,
) -> CodeOutcome {
    let mut request = CodeRequest::new(code);
    // So that only time can stop a script that never ends.
    request.limits.max_instructions = u64::MAX;
    request.limits.max_active_time = Duration::from_secs(3);
    request.limits.max_total_time = Duration::from_secs(total_secs);
    let run = sandbox.run(request, Some(tools));
    tokio::time::timeout(Duration::from_secs(60), run)
        .await
        .expect("the run ends")
        .expect("the sandbox itself works")
}

fn people() -> Arc<FakeTools> {
    FakeTools::new([
        ("ask", Behaviour::Approve(SLOW_ANSWER)),
        ("never", Behaviour::AskForever),
        ("free", Behaviour::Echo),
    ])
}

#[tokio::test]
async fn an_answer_slower_than_the_time_limit_is_waited_for() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(sandbox, "print(await tools.ask(n=1))", people(), 60).await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "{'n': 1}\n");
}

/// Each returns only once all nine wait and the free call runs beside them.
#[tokio::test]
async fn nine_calls_to_approve_hold_up_neither_each_other_nor_a_free_call() {
    let Some(sandbox) = sandbox() else { return };
    let together = Arc::new(Barrier::new(10));
    let tools = FakeTools::new([
        ("ask", Behaviour::AskTogether(together.clone())),
        ("free", Behaviour::Meet(together)),
    ]);
    let code = "import asyncio\n\
                asked = [asyncio.create_task(tools.ask(n=n)) for n in range(9)]\n\
                print(await tools.free(text='free'))\n\
                print(len(await asyncio.gather(*asked)))";

    let outcome = run(sandbox, code, tools, 20).await;

    assert_eq!(outcome.stdout, "{'text': 'free'}\n9\n", "{outcome:?}");
}

#[tokio::test]
async fn computing_while_a_call_waits_for_a_person_is_charged() {
    let Some(sandbox) = sandbox() else { return };
    // Plain work, and bulk copies, which cost few instructions.
    for work in [
        "    sum(range(1000))",
        "    bytearray(8_000_000)[:] = bytes(8_000_000)",
    ] {
        let code = format!(
            "import asyncio\n\
             asked = asyncio.create_task(tools.never())\n\
             await asyncio.sleep(0)\n\
             while True:\n{work}"
        );

        let outcome = run(sandbox, &code, people(), 30).await;

        assert_eq!(
            outcome.status,
            CodeStatus::LimitExceeded(CodeLimit::ActiveTime),
            "{work}: {outcome:?}"
        );
    }
}

#[tokio::test]
async fn a_run_nobody_answers_ends_at_its_total_time() {
    let Some(sandbox) = sandbox() else { return };
    let tools = people();

    let started = Instant::now();
    let outcome = run(sandbox, "await tools.never()", tools.clone(), 5).await;

    assert_eq!(
        outcome.status,
        CodeStatus::LimitExceeded(CodeLimit::TotalTime)
    );
    assert!(started.elapsed() >= Duration::from_secs(5));
    assert_eq!(*tools.waits.subscribe().borrow(), 0);
}

#[tokio::test]
async fn a_run_that_waits_for_a_person_lets_another_execute() {
    let config = SandboxConfig {
        max_concurrent_runs: 1,
        queue_timeout_secs: 2,
        ..SandboxConfig::default()
    };
    let Some(sandbox) = load(&config) else { return };

    let tools = people();
    let mut waits = tools.waits.subscribe();
    let waiting = run(&sandbox, "print(await tools.ask(n=1))", tools, 60);
    let other = async {
        waits
            .wait_for(|waiting| *waiting == 1)
            .await
            .expect("the tools outlive their run");
        common::run(&sandbox, "print('ran')").await
    };
    let (waiting, other) = tokio::join!(waiting, other);

    assert_eq!(other.stdout, "ran\n", "{other:?}");
    assert_eq!(waiting.stdout, "{'n': 1}\n", "{waiting:?}");
}
