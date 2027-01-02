//! What a script can hand to its tools, and get back from them.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use assistant_core::CodeStatus;
use assistant_core::nested_tools::NestedToolError;
use common::sandbox;
use common::tools::{Behaviour, FakeTools, run_with_tools};
use serde_json::{Value, json};
use tokio::sync::Barrier;

/// Run `code` with one tool `echo`, and return what it printed and how often
/// the tool ran.
async fn echo(code: &str) -> Option<(String, usize)> {
    printed(code, Behaviour::Echo).await
}

async fn printed(code: &str, behaviour: Behaviour) -> Option<(String, usize)> {
    let sandbox = sandbox()?;
    let tools = FakeTools::new([("echo", behaviour)]);
    let outcome = run_with_tools(sandbox, code, tools.clone()).await;
    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    Some((outcome.stdout, tools.calls.count()))
}

/// Call `echo` with `arguments` and print the error, or `ran`.
fn one_call(arguments: &str) -> String {
    format!(
        "try:\n\
         \x20   await tools.echo({arguments})\n\
         \x20   print('ran')\n\
         except ToolError as error:\n\
         \x20   print(error)"
    )
}

#[tokio::test]
async fn arguments_over_the_size_limit_never_reach_the_tool() {
    let Some((stdout, calls)) = echo(&one_call("text='x' * 1_000_000")).await else {
        return;
    };

    assert_eq!(
        stdout,
        "the arguments are too large: 1000011 bytes of JSON, and the limit is 1000000\n"
    );
    assert_eq!(calls, 0);
}

#[tokio::test]
async fn arguments_with_too_many_values_never_reach_the_tool() {
    for values in [
        "[0] * 50_000",
        // A list and an object count as four.
        "[[]] * 10_000",
        "[{'': 0}] * 10_000",
        "[{'': {'': {'': 0}}}] * 4_000",
    ] {
        let Some((stdout, calls)) = echo(&one_call(&format!("rows={values}"))).await else {
            return;
        };

        assert_eq!(
            stdout,
            "the arguments hold more than 50000 values, counting each list and object as 4\n",
            "{values}"
        );
        assert_eq!(calls, 0, "{values}");
    }
}

#[tokio::test]
async fn a_few_thousand_rows_are_not_too_many_values() {
    let arguments = "rows=[{'id': 1, 'name': 'x'}] * 8_000";
    let Some((stdout, calls)) = echo(&one_call(arguments)).await else {
        return;
    };

    assert_eq!(stdout, "ran\n");
    assert_eq!(calls, 1);
}

#[tokio::test]
async fn punctuation_inside_a_string_is_not_counted_as_values() {
    let arguments = r#"text='a,[{"\\",' * 60_000, rows=[0] * 49_000"#;
    let Some((stdout, calls)) = echo(&one_call(arguments)).await else {
        return;
    };

    assert_eq!(stdout, "ran\n");
    assert_eq!(calls, 1);
}

#[tokio::test]
async fn arguments_sent_past_the_bindings_must_still_be_an_object() {
    let code = "from _eryx_async import await_invoke\n\
                for text in ('[1]', 'null', '{\"a\": NaN}', 'x', '[' * 100_000):\n\
                \x20   print((await await_invoke('echo', text))[:9])";

    let Some((stdout, calls)) = echo(code).await else {
        return;
    };

    assert_eq!(stdout, "{\"error\":\n".repeat(5));
    assert_eq!(calls, 0);
}

#[tokio::test]
async fn an_unknown_name_is_not_repeated_back_in_full() {
    let code = "try:\n\
                \x20   await getattr(tools, 'n' * 1_000_000)()\n\
                except ToolError as error:\n\
                \x20   print(len(str(error)) < 300)";

    let Some((stdout, calls)) = echo(code).await else {
        return;
    };

    assert_eq!(stdout, "True\n");
    assert_eq!(calls, 0);
}

#[tokio::test]
async fn a_result_over_the_size_limit_is_an_error() {
    let code = "try:\n\
                \x20   print(len(await tools.echo()))\n\
                except ToolError as error:\n\
                \x20   print(error)";
    let text = |bytes: usize| Behaviour::Return(Value::String("x".repeat(bytes)));

    let Some((fits, _)) = printed(code, text(3_900_000)).await else {
        return;
    };
    let Some((too_large, _)) = printed(code, text(4_000_000)).await else {
        return;
    };

    assert_eq!(fits, "3900000\n");
    assert_eq!(
        too_large,
        "the tool ran, but its result is over the limit of 4000000 bytes\n"
    );
}

#[tokio::test]
async fn the_results_of_one_run_are_limited_together() {
    let code = "done = 0\n\
                try:\n\
                \x20   for i in range(40):\n\
                \x20       await tools.echo()\n\
                \x20       done += 1\n\
                except ToolError as error:\n\
                \x20   print(done, error)";
    let text = Behaviour::Return(Value::String("x".repeat(3_000_000)));

    let Some((stdout, calls)) = printed(code, text).await else {
        return;
    };

    assert_eq!(
        stdout,
        "21 the tool ran, but the results of this run's tools are over the limit of 64000000 \
         bytes\n"
    );
    assert_eq!(calls, 22);
}

#[tokio::test]
async fn a_long_error_is_cut_short() {
    let code = "for call in (tools.echo, tools.echo):\n\
                \x20   try:\n\
                \x20       await call()\n\
                \x20   except (ToolError, ToolDenied) as error:\n\
                \x20       print(len(str(error)))";
    for error in [
        NestedToolError::Failed("\u{e9}".repeat(1_000_000)),
        NestedToolError::Denied("\u{e9}".repeat(1_000_000)),
    ] {
        let Some((stdout, _)) = printed(code, Behaviour::Fail(error)).await else {
            return;
        };

        assert_eq!(stdout, "50000\n50000\n");
    }
}

#[tokio::test]
async fn an_error_from_parsing_does_not_repeat_the_arguments() {
    let code = "from _eryx_async import await_invoke\n\
                reply = await await_invoke('echo', '\"' + 'x' * 900_000 + '\"')\n\
                print(len(reply) < 300, 'not a JSON object' in reply)";

    let Some((stdout, calls)) = echo(code).await else {
        return;
    };

    assert_eq!(stdout, "True True\n");
    assert_eq!(calls, 0);
}

#[tokio::test]
async fn errors_count_towards_the_results_of_a_run() {
    // Each error is 300 kB as JSON.
    let code = "full = short = 0\n\
                for _ in range(300):\n\
                \x20   try:\n\
                \x20       await tools.echo()\n\
                \x20   except ToolError as error:\n\
                \x20       last = str(error)\n\
                \x20       full += len(last) == 50_000\n\
                \x20       short += len(last) < 100\n\
                print(full, short, last)";
    let fails = Behaviour::Fail(NestedToolError::Failed("\u{1}".repeat(50_000)));

    let Some((stdout, calls)) = printed(code, fails).await else {
        return;
    };

    assert_eq!(
        stdout,
        "213 87 the tool ran and failed; the run's result limit is spent\n"
    );
    assert_eq!(calls, 300);
}

#[tokio::test]
async fn a_spent_result_limit_still_tells_what_became_of_a_call() {
    let Some(sandbox) = sandbox() else { return };
    let tools = FakeTools::new([
        (
            "big",
            Behaviour::Return(Value::String("x".repeat(3_900_000))),
        ),
        (
            "fails",
            Behaviour::Fail(NestedToolError::Failed("disk full".into())),
        ),
        (
            "forbidden",
            Behaviour::Fail(NestedToolError::Denied("no rule".into())),
        ),
        ("limited", Behaviour::Fail(NestedToolError::CallLimit(100))),
    ]);
    let code = "for _ in range(16):\n\
                \x20   await tools.big()\n\
                for call in (tools.big, tools.fails, tools.forbidden, tools.limited, tools.nope):\n\
                \x20   try:\n\
                \x20       await call()\n\
                \x20   except (ToolError, ToolDenied) as error:\n\
                \x20       print(type(error).__name__, error)";

    let outcome = run_with_tools(sandbox, code, tools).await;

    assert_eq!(
        outcome.stdout,
        "ToolError the tool ran, but the results of this run's tools are over the limit of \
         64000000 bytes\n\
         ToolError the tool ran and failed; the run's result limit is spent\n\
         ToolDenied not permitted; the run's result limit is spent\n\
         ToolError the tool did not run; the run's result limit is spent\n\
         ToolError the tool did not run; the run's result limit is spent\n",
        "{outcome:?}"
    );
}

#[tokio::test]
async fn calls_awaited_together_run_at_the_same_time() {
    let code = "import asyncio\n\
                replies = await asyncio.gather(*[tools.echo(n=n) for n in range(5)])\n\
                print([reply['n'] for reply in replies])";
    let meet = Behaviour::Meet(Arc::new(Barrier::new(5)));

    let Some((stdout, _)) = printed(code, meet).await else {
        return;
    };

    assert_eq!(stdout, "[0, 1, 2, 3, 4]\n");
}

#[tokio::test]
async fn a_run_has_at_most_eight_calls_running() {
    // No call finishes. The unknown name is refused without a slot, and only
    // after the calls made before it have been looked at.
    let code = "import asyncio\n\
                calls = [asyncio.ensure_future(tools.echo()) for _ in range(30)]\n\
                try:\n\
                \x20   await asyncio.ensure_future(tools.nope())\n\
                except ToolError:\n\
                \x20   print('all seen')";

    let Some((stdout, calls)) = printed(code, Behaviour::Hang).await else {
        return;
    };

    assert_eq!(stdout, "all seen\n");
    assert_eq!(calls, 8);
}

#[tokio::test]
async fn calls_over_the_limit_wait_their_turn() {
    let Some(sandbox) = sandbox() else { return };
    // Calls only return eight at a time.
    let meet = Behaviour::Meet(Arc::new(Barrier::new(8)));
    let tools = FakeTools::new([("echo", meet)]);
    let code = "import asyncio\n\
                replies = await asyncio.gather(*[tools.echo(n=n) for n in range(32)])\n\
                result = [reply['n'] for reply in replies]";

    let outcome = run_with_tools(sandbox, code, tools.clone()).await;

    assert_eq!(
        outcome.result,
        assistant_core::ScriptResult::Json(json!((0..32).collect::<Vec<_>>())),
        "{outcome:?}"
    );
    assert_eq!(tools.calls.most_running.load(Ordering::SeqCst), 8);
}

#[tokio::test]
async fn arguments_of_unfinished_calls_are_limited_together() {
    // No call finishes, so it does not matter how fast they are made.
    let code = "import asyncio\n\
                text = 'x' * 900_000\n\
                calls = [asyncio.ensure_future(tools.echo(text=text)) for _ in range(40)]\n\
                refused = []\n\
                for reply in asyncio.as_completed(calls):\n\
                \x20   try:\n\
                \x20       await reply\n\
                \x20   except ToolError as error:\n\
                \x20       refused.append(str(error))\n\
                \x20   if len(refused) == 5:\n\
                \x20       break\n\
                print(len(refused), set(refused))\n\
                print([n for n, call in enumerate(calls) if call.done()])";

    let Some((stdout, calls)) = printed(code, Behaviour::Hang).await else {
        return;
    };

    // 35 calls of 900 kB fit in 32 MB. Eight of them run and the rest wait.
    assert_eq!(
        stdout,
        "5 {'too many arguments are waiting in unfinished calls; await some of them first'}\n\
         [35, 36, 37, 38, 39]\n"
    );
    assert_eq!(calls, 8);
}
