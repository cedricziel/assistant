//! Tools as `tools.<name>` commands of a shell script.

mod common;

use std::sync::Arc;
use std::time::Duration;

use assistant_core::nested_tools::NestedToolError;
use assistant_core::{CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use assistant_sandbox::{EryxSandbox, embedded_shell};
use serde_json::{Map, Value, json};

use common::sandbox;
use common::tools::{Behaviour, FakeTools};

/// `None` when this build embeds no shell, or no Python runtime beside it.
fn shell() -> Option<&'static EryxSandbox> {
    embedded_shell()?;
    sandbox()
}

async fn run_under(
    sandbox: &EryxSandbox,
    script: &str,
    tools: Arc<FakeTools>,
    limits: CodeLimits,
) -> CodeOutcome {
    let request = CodeRequest::shell(script).with_limits(limits);
    let run = sandbox.run(request, Some(tools));
    tokio::time::timeout(Duration::from_secs(60), run)
        .await
        .expect("the run ends")
        .expect("the sandbox itself works")
}

async fn run(sandbox: &EryxSandbox, script: &str, tools: Arc<FakeTools>) -> CodeOutcome {
    run_under(sandbox, script, tools, CodeLimits::default()).await
}

/// The arguments of the calls made.
fn arguments(tools: &FakeTools) -> Vec<Value> {
    let made = tools.calls.made.lock().expect("no call panicked");
    made.iter()
        .map(|(_, params)| Value::Object(params.clone()))
        .collect::<Vec<_>>()
}

fn typed() -> Arc<FakeTools> {
    FakeTools::typed(
        json!({
            "count": { "type": "integer" },
            "dry_run": { "type": "boolean" },
            "name": { "type": "string" },
            "tags": { "type": "array" },
            "filter": { "type": ["object", "null"] },
        }),
        [("echo", Behaviour::Echo)],
    )
}

#[tokio::test]
async fn a_tool_takes_flags_and_prints_its_result_into_a_pipeline() {
    let Some(sandbox) = shell() else { return };
    let tools = FakeTools::new([(
        "file-read",
        Behaviour::Return(json!("one\nTODO two\nthree")),
    )]);

    let outcome = run(
        sandbox,
        "tools.file_read --path notes.md | grep TODO",
        tools.clone(),
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "TODO two\n");
    assert_eq!(arguments(&tools), [json!({ "path": "notes.md" })]);
}

#[tokio::test]
async fn a_result_that_is_not_text_is_printed_as_json() {
    let Some(sandbox) = shell() else { return };
    let tools = FakeTools::new([("count", Behaviour::Return(json!({ "total": 45 })))]);

    let outcome = run(sandbox, "tools.count | jq .total", tools).await;

    assert_eq!(outcome.stdout, "45\n", "{outcome:?}");
}

#[tokio::test]
async fn a_flag_has_the_type_the_tool_declares() {
    let Some(sandbox) = shell() else { return };
    let tools = typed();

    let outcome = run(
        sandbox,
        r#"tools.echo --count 3 --dry_run --name 007 --tags '["a","b"]' --filter=null >/dev/null &&
           tools.echo --dry_run false --name='-- not a flag' >/dev/null"#,
        tools.clone(),
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(
        arguments(&tools),
        [
            json!({ "count": 3, "dry_run": true, "name": "007", "tags": ["a", "b"], "filter": null }),
            json!({ "dry_run": false, "name": "-- not a flag" }),
        ]
    );
}

#[tokio::test]
async fn json_gives_all_the_arguments_at_once() {
    let Some(sandbox) = shell() else { return };
    let tools = typed();

    let outcome = run(
        sandbox,
        r#"tools.echo --json '{"name":"a","nested":{"list":[1]}}' && tools.echo"#,
        tools.clone(),
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(
        arguments(&tools),
        [
            json!({ "name": "a", "nested": { "list": [1] } }),
            Value::Object(Map::new())
        ]
    );
}

#[tokio::test]
async fn a_command_line_that_is_not_arguments_runs_nothing() {
    let Some(sandbox) = shell() else { return };

    for (line, reason) in [
        ("notes.md", "--name value"),
        ("--name", "needs a value"),
        ("--count three", "--count"),
        ("--name a --name b", "twice"),
        ("--json '{}' --name a", "--json"),
        ("--json '[1]'", "JSON object"),
        ("--json 'nope'", "JSON object"),
        ("--tags '[1'", "--tags"),
    ] {
        let tools = typed();

        let outcome = run(sandbox, &format!("tools.echo {line}"), tools.clone()).await;

        assert_eq!(
            outcome.status,
            CodeStatus::Exited { code: 1 },
            "{line}: {outcome:?}"
        );
        assert!(outcome.stderr.contains(reason), "{line}: {outcome:?}");
        assert!(outcome.stderr.starts_with("tools.echo: "), "{outcome:?}");
        assert_eq!(tools.calls.count(), 0, "{line}");
    }
}

#[tokio::test]
async fn a_failed_call_exits_1_and_a_denied_one_126() {
    let Some(sandbox) = shell() else { return };
    let tools = FakeTools::new([
        (
            "broken",
            Behaviour::Fail(NestedToolError::Failed("no such file".into())),
        ),
        (
            "refused",
            Behaviour::Fail(NestedToolError::Denied("a rule denies it".into())),
        ),
        ("spent", Behaviour::Fail(NestedToolError::CallLimit(100))),
    ]);

    let outcome = run(
        sandbox,
        "for tool in tools.broken tools.refused tools.spent; do $tool; echo $?; done",
        tools,
    )
    .await;

    assert_eq!(outcome.stdout, "1\n126\n1\n", "{outcome:?}");
    for reason in [
        "tools.broken: no such file",
        "tools.refused: a rule denies it",
        "tools.spent: the limit of 100 tool calls",
    ] {
        assert!(outcome.stderr.contains(reason), "{reason}: {outcome:?}");
    }
}

#[tokio::test]
async fn waiting_for_an_approval_is_not_active_time() {
    let Some(sandbox) = shell() else { return };
    let tools = FakeTools::new([("ask", Behaviour::Approve(Duration::from_secs(2)))]);
    let limits = {
        let mut limits = CodeLimits::default();
        limits.max_active_time = Duration::from_secs(1);
        limits
    };

    let outcome = run_under(sandbox, "tools.ask --a b | jq -r .a", tools, limits).await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "b\n");
}

#[tokio::test]
async fn too_many_requests_stop_the_run() {
    let Some(sandbox) = shell() else { return };
    let tools = FakeTools::new([("echo", Behaviour::Echo)]);
    let limits = {
        let mut limits = CodeLimits::default();
        limits.max_tool_requests = 5;
        limits
    };

    let outcome = run_under(
        sandbox,
        "while :; do tools.echo >/dev/null; done",
        tools.clone(),
        limits,
    )
    .await;

    assert_eq!(
        outcome.status,
        CodeStatus::LimitExceeded(CodeLimit::ToolRequests),
        "{outcome:?}"
    );
    assert_eq!(tools.calls.count(), 5);
}

#[tokio::test]
async fn a_result_is_data_to_the_shell() {
    let Some(sandbox) = shell() else { return };
    let text = "$(echo ran); `echo ran` ; echo ran";
    let tools = FakeTools::new([("say", Behaviour::Return(json!(text)))]);

    let outcome = run(sandbox, "x=$(tools.say); echo \"$x\"", tools).await;

    assert_eq!(outcome.stdout, format!("{text}\n"), "{outcome:?}");
}

#[tokio::test]
async fn stdin_too_large_to_send_runs_nothing() {
    let Some(sandbox) = shell() else { return };
    let tools = FakeTools::new([("echo", Behaviour::Echo)]);

    let outcome = run(sandbox, "seq 300000 | tools.echo --a b", tools.clone()).await;

    assert_eq!(
        outcome.status,
        CodeStatus::Exited { code: 1 },
        "{outcome:?}"
    );
    assert!(outcome.stderr.contains("too large"), "{outcome:?}");
    assert_eq!(tools.calls.count(), 0);
}

#[tokio::test]
async fn only_the_script_itself_reaches_tools() {
    let Some(sandbox) = shell() else { return };

    // A command that `find` starts is the host's, not the shell's. `find`
    // itself exits 0 all the same.
    for script in [
        "find /tmp -maxdepth 0 -exec tools.echo \\;",
        "invoke tools.nope",
        "tools.nope",
    ] {
        let tools = FakeTools::new([("echo", Behaviour::Echo)]);

        let outcome = run(sandbox, script, tools.clone()).await;

        assert!(!outcome.stderr.is_empty(), "{script}: {outcome:?}");
        assert_eq!(tools.calls.count(), 0, "{script}");
    }
}

#[tokio::test]
async fn a_run_without_a_caller_has_no_tool_commands_even_after_one_that_had_them() {
    let Some(sandbox) = shell() else { return };
    let tools = FakeTools::new([("echo", Behaviour::Echo)]);
    let with = run(sandbox, "tools.echo", tools.clone()).await;
    assert_eq!(with.status, CodeStatus::Completed, "{with:?}");

    let without = sandbox
        .run(CodeRequest::shell("tools.echo"), None)
        .await
        .expect("the sandbox itself works");

    assert_eq!(
        without.status,
        CodeStatus::Exited { code: 127 },
        "{without:?}"
    );
    assert_eq!(tools.calls.count(), 1);
}
