//! What a run returns.

mod common;

use assistant_core::{CodeStatus, ScriptResult};
use common::{run, sandbox};
use serde_json::json;

#[tokio::test]
async fn returns_output_and_the_result_variable() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(
        sandbox,
        "import sys, asyncio\n\
         await asyncio.sleep(0)\n\
         print(sum(range(10)))\n\
         print('careful', file=sys.stderr)\n\
         result = {'total': 3}",
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed);
    assert_eq!(outcome.stdout, "45\n");
    assert_eq!(outcome.stderr, "careful\n");
    assert_eq!(outcome.result, ScriptResult::Json(json!({ "total": 3 })));
}

#[tokio::test]
async fn a_script_that_raises_keeps_its_output_and_traceback() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(
        sandbox,
        "import sys\n\
         print('step 1')\n\
         print('careful', file=sys.stderr)\n\
         raise ValueError('bad')",
    )
    .await;

    let CodeStatus::Failed { traceback } = outcome.status else {
        panic!("expected a failure, got {:?}", outcome.status);
    };
    assert!(traceback.contains("ValueError: bad"), "{traceback}");
    assert_eq!(outcome.stdout, "step 1\n");
    // The traceback is reported once, not in stderr as well.
    assert_eq!(outcome.stderr, "careful\n");
}

#[tokio::test]
async fn a_result_that_is_not_json_is_reported_with_the_output() {
    let Some(sandbox) = sandbox() else { return };

    for code in ["result = object()", "result = float('nan')"] {
        let outcome = run(sandbox, &format!("print('done')\n{code}")).await;

        assert_eq!(outcome.status, CodeStatus::Completed, "{code}");
        assert_eq!(outcome.stdout, "done\n", "{code}");
        assert!(
            matches!(outcome.result, ScriptResult::NotJson(_)),
            "{code}: {:?}",
            outcome.result
        );
    }
}

#[tokio::test]
async fn state_does_not_survive_a_run() {
    let Some(sandbox) = sandbox() else { return };
    run(sandbox, "leftover = 1\nimport builtins\nbuiltins.also = 2").await;

    for name in ["leftover", "also"] {
        let outcome = run(sandbox, &format!("print({name})")).await;

        let CodeStatus::Failed { traceback } = outcome.status else {
            panic!("`{name}` survived: {:?}", outcome.stdout);
        };
        assert!(traceback.contains("NameError"), "{traceback}");
    }
}

#[tokio::test]
async fn named_time_zones_work() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(
        sandbox,
        "from datetime import datetime, timezone\n\
         from zoneinfo import ZoneInfo\n\
         noon = datetime(2026, 7, 1, 12, tzinfo=timezone.utc)\n\
         print(noon.astimezone(ZoneInfo('Europe/Berlin')).isoformat())",
    )
    .await;

    assert_eq!(outcome.stdout, "2026-07-01T14:00:00+02:00\n", "{outcome:?}");
}
