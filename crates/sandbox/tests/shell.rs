//! Shell scripts through [`CodeSandbox`].

mod common;

use std::sync::Arc;
use std::time::Duration;

use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{
    CodeLanguage, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, SHELL_COMMANDS,
};
use assistant_sandbox::{EryxSandbox, embedded_shell};

use common::{load, sandbox};

/// `None` when this build embeds no shell, or no Python runtime beside it.
fn shell() -> Option<&'static EryxSandbox> {
    embedded_shell()?;
    sandbox()
}

async fn run(sandbox: &EryxSandbox, script: &str) -> CodeOutcome {
    sandbox
        .run(CodeRequest::shell(script), None)
        .await
        .expect("the sandbox itself works")
}

#[tokio::test]
async fn a_pipeline_completes_with_its_output() {
    let Some(sandbox) = shell() else { return };
    assert!(sandbox.supports(CodeLanguage::Shell));

    let outcome = run(sandbox, "printf 'b\\na\\nb\\n' | sort | uniq -c").await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "      1 a\n      2 b\n");
    assert_eq!(outcome.stderr, "");
}

#[tokio::test]
async fn stderr_is_kept_when_the_script_succeeds() {
    let Some(sandbox) = shell() else { return };

    let outcome = run(sandbox, "echo careful >&2; echo done").await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(
        (outcome.stdout.as_str(), outcome.stderr.as_str()),
        ("done\n", "careful\n")
    );
}

#[tokio::test]
async fn a_non_zero_exit_keeps_the_status_and_both_streams() {
    let Some(sandbox) = shell() else { return };

    let outcome = run(sandbox, "echo step 1; echo broke >&2; exit 3").await;

    assert_eq!(
        outcome.status,
        CodeStatus::Exited { code: 3 },
        "{outcome:?}"
    );
    assert_eq!(
        (outcome.stdout.as_str(), outcome.stderr.as_str()),
        ("step 1\n", "broke\n")
    );
}

/// What `run-shell` tells the model there is.
#[tokio::test]
async fn every_command_the_model_is_told_of_exists() {
    let Some(sandbox) = shell() else { return };
    let script = format!(
        "for name in {}; do type $name >/dev/null 2>&1 || echo $name; done",
        SHELL_COMMANDS.join(" ")
    );

    let outcome = run(sandbox, &script).await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "", "these are missing");
}

#[test]
fn the_commands_the_model_is_told_of_include_every_bundled_one() {
    for (_, names) in assistant_sandbox::SHELL_COMMANDS {
        for name in *names {
            assert!(SHELL_COMMANDS.contains(name), "{name}");
        }
    }
}

#[tokio::test]
async fn an_unknown_command_exits_127() {
    let Some(sandbox) = shell() else { return };

    let outcome = run(sandbox, "git status").await;

    assert_eq!(
        outcome.status,
        CodeStatus::Exited { code: 127 },
        "{outcome:?}"
    );
    assert!(outcome.stderr.contains("git"), "{outcome:?}");
}

#[tokio::test]
async fn a_script_that_does_not_parse_is_not_a_success() {
    let Some(sandbox) = shell() else { return };

    let outcome = run(sandbox, "echo 'unterminated").await;

    assert!(
        matches!(outcome.status, CodeStatus::Exited { code } if code != 0),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn nothing_of_one_run_is_there_in_the_next() {
    let Some(sandbox) = shell() else { return };

    let first = run(
        sandbox,
        "x=1; export y=2; echo a > /tmp/a; cd /tmp; f() { :; }",
    )
    .await;
    assert_eq!(first.status, CodeStatus::Completed, "{first:?}");
    let second = run(
        sandbox,
        "echo ${x-unset} ${y-unset}; test -e /tmp/a || echo gone; type f || echo no function",
    )
    .await;

    assert_eq!(
        second.stdout, "unset unset\ngone\nno function\n",
        "{second:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_a_run_stops_the_shell_and_its_commands() {
    if embedded_shell().is_none() {
        return;
    }
    // One run executes at a time, and the next waits while the dropped one's
    // memory goes back to the system.
    let one_slot = SandboxConfig {
        max_concurrent_runs: 1,
        max_unfinished_runs: 2,
        queue_timeout_secs: 5,
    };
    let Some(sandbox) = load(&one_slot) else {
        return;
    };
    let sandbox = Arc::new(sandbox);
    let idle = tokio::runtime::Handle::current()
        .metrics()
        .num_alive_tasks();

    for endless in [
        "while :; do :; done",
        "awk 'BEGIN { while (1) x = 1 }' | cat",
    ] {
        let running = tokio::spawn({
            let sandbox = sandbox.clone();
            async move { sandbox.run(CodeRequest::shell(endless), None).await }
        });
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!running.is_finished(), "{endless} is still looping");

        running.abort();
        let aborted = tokio::time::timeout(Duration::from_secs(1), running)
            .await
            .expect("the script lets go within a second");

        assert!(aborted.is_err_and(|e| e.is_cancelled()));
        // Nothing of the run goes on by itself, and its slot is free.
        tokio::time::timeout(Duration::from_secs(1), async {
            while tokio::runtime::Handle::current()
                .metrics()
                .num_alive_tasks()
                > idle
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{endless} left a task running"));
        let next = tokio::time::timeout(Duration::from_secs(5), run(&sandbox, "echo next"))
            .await
            .expect("the slot is free");
        assert_eq!(next.stdout, "next\n", "{endless}: {next:?}");
    }
}
