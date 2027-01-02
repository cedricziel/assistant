//! What stops a shell run, and the commands it starts.

mod common;

use assistant_core::{CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use assistant_sandbox::{EryxSandbox, embedded_shell};

use common::sandbox;

const MIB: u64 = 1024 * 1024;

/// Doubles a string until it has no room for it, then fails. Nothing in it is
/// a `{}` that `find` would replace.
const HOG: &str = r#"awk 'BEGIN { s = "x"; while (length(s) < 200000000) s = s s; print "held" }'"#;

/// `None` when this build embeds no shell, or no Python runtime beside it.
fn shell() -> Option<&'static EryxSandbox> {
    embedded_shell()?;
    sandbox()
}

fn limits(change: impl FnOnce(&mut CodeLimits)) -> CodeLimits {
    let mut limits = CodeLimits::default();
    change(&mut limits);
    limits
}

async fn run(sandbox: &EryxSandbox, script: &str, limits: CodeLimits) -> CodeOutcome {
    sandbox
        .run(CodeRequest::shell(script).with_limits(limits), None)
        .await
        .expect("the sandbox itself works")
}

/// Room for any command here but [`HOG`] and a large `sort`.
fn small_commands() -> CodeLimits {
    limits(|l| l.max_command_memory_bytes = 32 * MIB)
}

#[tokio::test]
async fn a_command_refused_memory_fails_the_run_whatever_the_shell_says() {
    let Some(sandbox) = shell() else { return };

    for script in [
        "seq 3000000 | sort | head -1".to_string(),
        "seq 3000000 | sort 2>/dev/null | wc -l".to_string(),
        HOG.to_string(),
        format!("{HOG} || true"),
        format!("{HOG} 2>/dev/null; echo done"),
        format!("({HOG}); echo done"),
        format!("x=$({HOG}); echo done"),
        format!("echo x | xargs {HOG}; echo done"),
        format!("find /tmp -maxdepth 0 -exec {HOG} \\; ; echo done"),
        format!("{HOG} & wait; echo done"),
    ] {
        let outcome = run(sandbox, &script, small_commands()).await;

        assert_eq!(
            outcome.status,
            CodeStatus::LimitExceeded(CodeLimit::Memory),
            "{script}: {outcome:?}"
        );
    }
}

#[tokio::test]
async fn what_a_run_wrote_before_a_command_was_refused_is_kept() {
    let Some(sandbox) = shell() else { return };

    let script = format!("echo before; {HOG} || true; echo after");
    let outcome = run(sandbox, &script, small_commands()).await;

    assert_eq!(outcome.stdout, "before\nafter\n", "{outcome:?}");
}

#[tokio::test]
async fn the_command_memory_limit_is_the_requested_one() {
    let Some(sandbox) = shell() else { return };
    let script = r#"awk 'BEGIN { s = "x"; while (length(s) < 20000000) s = s s; print "held" }'"#;

    let outcome = run(
        sandbox,
        script,
        limits(|l| l.max_command_memory_bytes = 128 * MIB),
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "held\n");
}

#[tokio::test]
async fn commands_have_memory_apart_from_the_shells() {
    let Some(sandbox) = shell() else { return };
    let script =
        r#"awk 'BEGIN { s = "x"; while (length(s) < 20000000) s = s s; print "held" }'; exit 3"#;
    let roomy_commands = limits(|l| {
        l.max_memory_bytes = 32 * MIB;
        l.max_command_memory_bytes = 128 * MIB;
    });

    let outcome = run(sandbox, script, roomy_commands).await;

    assert_eq!(
        outcome.status,
        CodeStatus::Exited { code: 3 },
        "{outcome:?}"
    );
}

#[tokio::test]
async fn a_shell_out_of_memory_stops_at_the_memory_limit() {
    let Some(sandbox) = shell() else { return };

    let outcome = run(
        sandbox,
        r#"x=a; while :; do x="$x$x"; done"#,
        limits(|l| l.max_memory_bytes = 64 * MIB),
    )
    .await;

    assert_eq!(
        outcome.status,
        CodeStatus::LimitExceeded(CodeLimit::Memory),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn an_endless_loop_stops_at_the_instruction_limit() {
    let Some(sandbox) = shell() else { return };

    for script in [
        "while :; do :; done",
        "awk 'BEGIN { while (1) x = 1 }'",
        "awk 'BEGIN { while (1) x = 1 }' | cat; echo done",
        "awk 'BEGIN { while (1) x = 1 }' || true",
    ] {
        let outcome = run(
            sandbox,
            script,
            limits(|l| l.max_instructions = 2_000_000_000),
        )
        .await;

        assert_eq!(
            outcome.status,
            CodeStatus::LimitExceeded(CodeLimit::Instructions),
            "{script}: {outcome:?}"
        );
    }
}

#[tokio::test]
async fn a_full_tmp_refuses_the_write() {
    let Some(sandbox) = shell() else { return };

    // 22 MB of numbers, against 16 MiB of scratch.
    let outcome = run(sandbox, "seq 3000000 > /tmp/big", CodeLimits::default()).await;

    assert!(
        matches!(outcome.status, CodeStatus::Exited { code } if code != 0),
        "{outcome:?}"
    );
    assert!(
        outcome.stderr.contains("No space left on device"),
        "{outcome:?}"
    );
}
