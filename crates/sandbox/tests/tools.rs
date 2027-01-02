//! Calling the turn's tools from a script.

mod common;

use assistant_core::nested_tools::{NestedToolError, code_names};
use assistant_core::{CodeStatus, ScriptResult};
use common::tools::{Behaviour, FakeTools, run_with_tools};
use common::{run, sandbox};
use serde_json::json;

#[tokio::test]
async fn a_script_calls_a_tool_by_its_python_name() {
    let Some(sandbox) = sandbox() else { return };
    let tools = FakeTools::new([("file-read", Behaviour::Echo)]);

    let outcome = run_with_tools(
        sandbox,
        "reply = await tools.file_read(path='notes.md', lines=[1, 2], raw=False, limit=None)\n\
         print(type(reply).__name__, reply['lines'][1])\n\
         result = reply",
        tools.clone(),
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.stdout, "dict 2\n");
    let args = json!({ "path": "notes.md", "lines": [1, 2], "raw": false, "limit": null });
    assert_eq!(outcome.result, ScriptResult::Json(args.clone()));
    let made = tools.calls.made.lock().unwrap().clone();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].0, "file-read");
    assert_eq!(serde_json::Value::Object(made[0].1.clone()), args);
}

#[tokio::test]
async fn a_failed_tool_a_denial_and_the_call_limit_are_exceptions_a_script_can_tell_apart() {
    let Some(sandbox) = sandbox() else { return };
    let fail = |error| Behaviour::Fail(error);
    let tools = FakeTools::new([
        (
            "broken",
            fail(NestedToolError::Failed("disk \"full\"".into())),
        ),
        (
            "forbidden",
            fail(NestedToolError::Denied("no rule allows it".into())),
        ),
        ("limited", fail(NestedToolError::CallLimit(100))),
    ]);

    let outcome = run_with_tools(
        sandbox,
        "assert not issubclass(ToolDenied, ToolError)\n\
         assert not issubclass(ToolError, ToolDenied)\n\
         for call in (tools.broken, tools.forbidden, tools.limited):\n\
         \x20   try:\n\
         \x20       await call()\n\
         \x20   except (ToolError, ToolDenied) as error:\n\
         \x20       print(type(error).__name__, error)\n\
         await tools.forbidden()",
        tools.clone(),
    )
    .await;

    assert_eq!(
        outcome.stdout,
        "ToolError disk \"full\"\n\
         ToolDenied no rule allows it\n\
         ToolError the limit of 100 tool calls per run is reached\n"
    );
    let CodeStatus::Failed { traceback } = outcome.status else {
        panic!("expected the uncaught denial, got {:?}", outcome.status);
    };
    assert!(
        traceback.contains("\nToolDenied: no rule allows it"),
        "{traceback}"
    );
    assert!(traceback.contains("line 8"), "{traceback}");
}

#[tokio::test]
async fn calls_a_script_times_out_give_up_their_slots() {
    let Some(sandbox) = sandbox() else { return };
    let tools = FakeTools::new([("hang", Behaviour::Hang), ("echo", Behaviour::Echo)]);
    let code = "import asyncio\n\
                slow = [asyncio.wait_for(tools.hang(), 0.05) for _ in range(8)]\n\
                replies = await asyncio.gather(*slow, return_exceptions=True)\n\
                print([type(reply).__name__ for reply in replies].count('TimeoutError'))\n\
                print(await tools.echo(n=1))";

    let outcome = run_with_tools(sandbox, code, tools.clone()).await;

    assert_eq!(outcome.stdout, "8\n{'n': 1}\n", "{outcome:?}");
    assert_eq!(tools.calls.running(), 0);
}

#[tokio::test]
async fn a_queued_call_the_script_cancels_does_not_run() {
    let Some(sandbox) = sandbox() else { return };
    let tools = FakeTools::new([
        ("hang", Behaviour::Hang),
        ("write", Behaviour::Echo),
        ("echo", Behaviour::Echo),
    ]);
    let code = "import asyncio\n\
                running = [asyncio.ensure_future(tools.hang()) for _ in range(8)]\n\
                write = asyncio.ensure_future(tools.write())\n\
                await asyncio.sleep(0)\n\
                write.cancel()\n\
                for call in running:\n\
                \x20   call.cancel()\n\
                await tools.echo()";

    let outcome = run_with_tools(sandbox, code, tools.clone()).await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    let made = tools.calls.made.lock().unwrap();
    assert!(made.iter().all(|(name, _)| name != "write"), "{made:?}");
}

#[tokio::test]
async fn only_the_callers_tools_exist() {
    let Some(sandbox) = sandbox() else { return };
    let tools = FakeTools::new([
        ("a-b", Behaviour::Echo),
        ("a_b", Behaviour::Echo),
        ("other", Behaviour::Echo),
    ]);

    // `run_code` is not the caller's, and two of its tools share a name.
    let outcome = run_with_tools(
        sandbox,
        "for name in ('run_code', 'a_b', 'a-b'):\n\
         \x20   try:\n\
         \x20       await getattr(tools, name)()\n\
         \x20   except ToolError as error:\n\
         \x20       print(error)\n\
         print(list_callbacks())",
        tools.clone(),
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(
        outcome.stdout,
        "no tool named 'run_code' is callable from code\n\
         no tool named 'a_b' is callable from code\n\
         no tool named 'a-b' is callable from code\n\
         []\n"
    );
    assert_eq!(tools.calls.count(), 0);
}

#[tokio::test]
async fn a_run_without_a_caller_has_no_tools_even_after_a_run_that_had_them() {
    let Some(sandbox) = sandbox() else { return };
    let tools = FakeTools::new([("file-read", Behaviour::Echo)]);
    let code = "import builtins\n\
                builtins.kept = tools\n\
                print(await tools.file_read())";
    assert_eq!(
        run_with_tools(sandbox, code, tools.clone()).await.stdout,
        "{}\n"
    );

    for call in [
        "await tools.file_read()",
        "await invoke('file_read')",
        "await kept.file_read()",
        "from _eryx_async import await_invoke\nawait await_invoke('file_read', '{}')",
    ] {
        let outcome = run(sandbox, &format!("{call}\nprint('reached')")).await;
        // A raw `invoke` only hands back the refusal; the rest raise.
        assert!(
            matches!(outcome.status, CodeStatus::Failed { .. }) || call.contains("invoke"),
            "{call}: {outcome:?}"
        );
    }

    assert_eq!(tools.calls.count(), 1);
}

#[tokio::test]
async fn a_caller_that_offers_no_tools_gets_no_channel_to_the_host() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run_with_tools(sandbox, "await tools.file_read()", FakeTools::new([])).await;

    // The engine's own refusal. With a channel, it would be the host's.
    let CodeStatus::Failed { traceback } = outcome.status else {
        panic!("expected a refusal, got {outcome:?}");
    };
    assert!(
        traceback.contains("'file_read' not available (no handler)"),
        "{traceback}"
    );
}

#[tokio::test]
async fn nothing_from_a_tool_or_its_result_runs_as_code() {
    let Some(sandbox) = sandbox() else { return };
    // Would end the run if any of it reached the interpreter as source.
    let hostile = "x\"\"\"')}\n\\\u{2028}\u{0}\nraise SystemExit(3)\n#{0}%s";
    let tools = FakeTools::described(
        hostile,
        [
            (hostile, Behaviour::Return(json!({ hostile: [hostile] }))),
            (
                "fails",
                Behaviour::Fail(NestedToolError::Failed(hostile.into())),
            ),
        ],
    );
    let name = code_names([hostile]).into_keys().next().unwrap();

    let outcome = run_with_tools(
        sandbox,
        &format!(
            "reply = await tools.{name}()\n\
             (key, values), = reply.items()\n\
             try:\n\
             \x20   await tools.fails()\n\
             except ToolError as error:\n\
             \x20   result = [key, values[0], str(error)]"
        ),
        tools.clone(),
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert_eq!(
        outcome.result,
        ScriptResult::Json(json!([hostile, hostile, hostile]))
    );
    assert_eq!(outcome.stdout, "");
}

#[tokio::test]
async fn argument_names_and_values_reach_the_tool_as_data() {
    let Some(sandbox) = sandbox() else { return };
    let tools = FakeTools::new([("echo", Behaviour::Echo), ("other", Behaviour::Echo)]);

    let outcome = run_with_tools(
        sandbox,
        "hostile = 'x\"}\\n\\\\\\u2028\\0'\n\
         reply = await tools.echo(**{hostile: hostile, 'name': 'other'})\n\
         print(reply == {hostile: hostile, 'name': 'other'})\n\
         try:\n\
         \x20   await tools.echo(_callback_name='other')\n\
         except TypeError:\n\
         \x20   print('refused')",
        tools.clone(),
    )
    .await;

    assert_eq!(outcome.stdout, "True\nrefused\n", "{outcome:?}");
    let made = tools.calls.made.lock().unwrap().clone();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].0, "echo");
}
