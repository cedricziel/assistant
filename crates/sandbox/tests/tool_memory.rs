//! What tool calls can make the server hold outside the interpreter's memory.
//!
//! Counted by the allocator, which does not depend on how busy the machine is.
//! The interpreter's own memory is mapped, so it is not part of the count.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;

use assistant_core::llm::tool_spec::ToolSpec;
use assistant_core::nested_tools::{ApprovalWaits, NestedTool, NestedToolCaller, NestedToolError};
use assistant_core::{CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use async_trait::async_trait;
use common::sandbox;
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, watch};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Registry;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

struct Counting;

static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let held = HELD.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK.fetch_max(held, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The replies the host has sent to scripts' tool requests.
static ANSWERED: AtomicUsize = AtomicUsize::new(0);

struct CountAnswers;

impl<S: Subscriber> Layer<S> for CountAnswers {
    fn on_event(&self, _: &Event<'_>, _: Context<'_, S>) {
        ANSWERED.fetch_add(1, Ordering::Relaxed);
    }
}

/// Count replies on every thread. A subscriber for the test's own thread is not
/// enough: `tracing` decides once for the whole process whether anything listens
/// at an event, and may ask another test's thread.
fn count_answers() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let replies = Targets::new().with_target("assistant_sandbox::tools", Level::DEBUG);
        let counting = Registry::default().with(replies).with(CountAnswers);
        tracing::subscriber::set_global_default(counting)
            .expect("nothing else in this process subscribes");
    });
}

/// Tests in this file share the count, so they measure one at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

/// `slow` keeps its arguments twice for half a second, as the runtime does, then
/// returns `result_bytes` of text. `ask` keeps them so for a person who never
/// answers. `fails` fails at once with an error that takes much more room as
/// JSON.
struct Slow {
    result_bytes: usize,
    waits: ApprovalWaits,
}

#[async_trait]
impl NestedToolCaller for Slow {
    fn tools(&self) -> Vec<NestedTool> {
        ["ask", "fails", "slow"]
            .map(|name| NestedTool {
                code_name: name.into(),
                spec: ToolSpec {
                    name: name.into(),
                    description: String::new(),
                    params_schema: json!({ "type": "object" }),
                    is_mutating: false,
                    requires_confirmation: false,
                    requires_rich_client: false,
                    mcp_policy: None,
                },
            })
            .into()
    }

    fn approval_waits(&self) -> watch::Receiver<usize> {
        self.waits.subscribe()
    }

    async fn call(
        &self,
        code_name: &str,
        params: Map<String, Value>,
    ) -> Result<Value, NestedToolError> {
        if code_name == "fails" {
            return Err(NestedToolError::Failed("\u{1}".repeat(50_000)));
        }
        let copy = params.clone();
        if code_name == "ask" {
            let _waiting = self.waits.enter();
            std::future::pending::<()>().await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        drop((params, copy));
        Ok(Value::String("x".repeat(self.result_bytes)))
    }
}

/// Run `code` and return the most the heap grew by, in MB, and how many requests
/// the host replied to. The limit on the number of requests is lifted, so that
/// the other bounds are on their own, as they nearly are for an operator who
/// raises `code_max_tool_calls`.
async fn heap_growth(code: &str, result_bytes: usize) -> Option<(CodeOutcome, usize, usize)> {
    growth_within(usize::MAX, code, result_bytes).await
}

async fn growth_within(
    requests: usize,
    code: &str,
    result_bytes: usize,
) -> Option<(CodeOutcome, usize, usize)> {
    let sandbox = sandbox()?;
    let _alone = ONE_AT_A_TIME.lock().await;
    count_answers();
    // Anything set up once is not the script's doing.
    common::run(sandbox, "pass").await;
    let tools = Arc::new(Slow {
        result_bytes,
        waits: ApprovalWaits::default(),
    });
    let mut request = CodeRequest::new(code);
    request.limits.max_tool_requests = requests;
    // Only for the calls nobody answers.
    request.limits.max_total_time = Duration::from_secs(20);
    let before = HELD.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    ANSWERED.store(0, Ordering::Relaxed);

    let outcome = sandbox
        .run(request, Some(tools))
        .await
        .expect("the sandbox itself works");

    let growth = PEAK.load(Ordering::Relaxed).saturating_sub(before);
    Some((
        outcome,
        growth / 1_000_000,
        ANSWERED.load(Ordering::Relaxed),
    ))
}

/// Check too that the host replied to `requests` requests, so that what they
/// made it hold was there to be measured.
async fn assert_answered_growth_under(
    limit: usize,
    requests: usize,
    code: &str,
    result_bytes: usize,
) {
    if let Some(answered) = assert_growth_under(limit, code, result_bytes).await {
        assert_eq!(answered, requests, "{code}");
    }
}

/// Check that `code` completes and grows the heap by less than `limit` MB, and
/// return how many requests the host replied to.
async fn assert_growth_under(limit: usize, code: &str, result_bytes: usize) -> Option<usize> {
    let (outcome, growth, answered) = heap_growth(code, result_bytes).await?;
    // Shown with `--nocapture`.
    println!(
        "{growth} MB, {:?}: {}",
        outcome.status,
        code.replace('\n', "; ")
    );
    assert!(growth < limit, "{code}: the heap grew by {growth} MB");
    Some(answered)
}

#[tokio::test]
async fn arguments_that_parse_into_much_more_than_their_text_are_not_parsed() {
    // 1 MB of text, which would parse into over 100 MB of values.
    for text in [
        "'[' + '{\"\":0},' * 140_000 + '0]'",
        "'{\"a\":[' + '0,' * 490_000 + '0]}'",
    ] {
        let code = format!(
            "import asyncio\n\
             from _eryx_async import await_invoke\n\
             text = {text}\n\
             await asyncio.gather(*[await_invoke('slow', text) for _ in range(20)])"
        );
        assert_growth_under(30, &code, 0).await;
    }
}

#[tokio::test]
async fn the_largest_arguments_that_pass_are_parsed_a_few_at_a_time() {
    // Just under the limits on bytes and values. `chain` is objects of one
    // entry, 100 deep.
    for rows in [
        "[{'': 0}] * 9_800",
        "['x' * 18] * 45_000",
        "[chain] * 120",
        "[{str(n): 0 for n in range(45_000)}]",
    ] {
        let code = format!(
            "import asyncio\n\
             chain = 0\n\
             for _ in range(100):\n\
             \x20   chain = {{'': chain}}\n\
             rows = {rows}\n\
             await asyncio.gather(*[tools.slow(rows=rows) for _ in range(40)], \
             return_exceptions=True)"
        );
        assert_growth_under(200, &code, 0).await;
    }
}

#[tokio::test]
async fn calls_waiting_for_a_person_hold_no_more_than_running_ones() {
    for rows in ["[{str(n): 0 for n in range(45_000)}]", "'x' * 900_000"] {
        let code = format!(
            "import asyncio\n\
             rows = {rows}\n\
             await asyncio.gather(\n\
             \x20   *[tools.ask(rows=rows) for _ in range(40)], return_exceptions=True)"
        );
        let Some((outcome, growth, _)) = heap_growth(&code, 0).await else {
            return;
        };
        println!("{growth} MB, {:?}: {rows} waiting", outcome.status);
        assert_eq!(
            outcome.status,
            CodeStatus::LimitExceeded(CodeLimit::TotalTime)
        );
        assert!(growth < 200, "{rows}: the heap grew by {growth} MB");
    }
}

#[tokio::test]
async fn one_string_sent_by_many_calls_is_not_copied_without_end() {
    // The engine copies the arguments of every call out of the interpreter.
    for (name, text) in [("'slow'", "'x' * 900_000"), ("'x' * 900_000", "'{}'")] {
        let code = format!(
            "import _eryx\n\
             name, text = {name}, {text}\n\
             for _ in range(2000):\n\
             \x20   _eryx._eryx_invoke_async(name, text)"
        );
        let Some((_, growth, _)) = heap_growth(&code, 0).await else {
            return;
        };
        println!("{growth} MB: 2000 calls of {name} with {text}");
        assert!(growth < 300, "the heap grew by {growth} MB");
    }
}

#[tokio::test]
async fn calls_a_script_gives_up_on_do_not_pile_up() {
    // A cancelled call frees the interpreter's copy of its arguments.
    assert_growth_under(
        100,
        "import asyncio\n\
         for i in range(500):\n\
         \x20   call = asyncio.ensure_future(tools.slow(text='x' * 900_000))\n\
         \x20   await asyncio.sleep(0)\n\
         \x20   call.cancel()",
        0,
    )
    .await;
}

#[tokio::test]
async fn results_the_script_never_reads_are_limited() {
    assert_growth_under(
        200,
        "import asyncio\n\
         calls = [asyncio.ensure_future(tools.slow()) for _ in range(48)]\n\
         await asyncio.sleep(5)",
        3_900_000,
    )
    .await;
}

/// The script is asleep, so no reply is collected.
#[tokio::test]
async fn refusals_the_script_never_reads_are_limited() {
    // A string where an object belongs, which the parser's error would quote.
    assert_answered_growth_under(
        150,
        12_500,
        "import _eryx, time\n\
         text = '\"' + '\\x7f' * 8400 + '\"'\n\
         calls = [_eryx._eryx_invoke_async('slow', text) for _ in range(12_500)]\n\
         time.sleep(10)",
        0,
    )
    .await;
}

#[tokio::test]
async fn errors_the_script_never_reads_are_limited() {
    assert_answered_growth_under(
        150,
        2_000,
        "import _eryx, time\n\
         calls = [_eryx._eryx_invoke_async('fails', '{}') for _ in range(2000)]\n\
         time.sleep(10)",
        0,
    )
    .await;
}

#[tokio::test]
async fn nested_objects_are_counted_as_what_they_parse_into() {
    // 49 000 objects in 500 kB of text, which parse into 18 MB.
    assert_growth_under(
        50,
        "import asyncio\n\
         chain = 0\n\
         for _ in range(100):\n\
         \x20   chain = {'': chain}\n\
         await asyncio.gather(\n\
         \x20   *[tools.slow(rows=[chain] * 490) for _ in range(16)], return_exceptions=True)",
        0,
    )
    .await;
}

/// The engine holds something of every call until the script collects its
/// reply, and offers no limit of its own. What ends it is its limit on open
/// handles, which is under 100 000, and the script's memory.
#[tokio::test]
async fn calls_a_script_never_collects_hold_a_bounded_amount() {
    // Fills the run's 64 MB of errors first, then opens calls until it cannot.
    for calls in ["'slow', '{}'", "'slow', '{\"a\":\"' + 'x' * 1_000 + '\"}'"] {
        let code = format!(
            "import _eryx, time\n\
             held = [_eryx._eryx_invoke_async('fails', '{{}}') for _ in range(300)]\n\
             time.sleep(2)\n\
             call = ({calls})\n\
             while True:\n\
             \x20   held.append(_eryx._eryx_invoke_async(*call))"
        );
        let Some((outcome, growth, _)) = heap_growth(&code, 0).await else {
            return;
        };
        println!("{growth} MB, {:?}: {calls}", outcome.status);
        assert_ne!(outcome.status, CodeStatus::Completed, "{calls}");
        assert!(growth < 400, "{calls}: the heap grew by {growth} MB");
    }
}

#[tokio::test]
async fn a_flood_of_calls_is_stopped_before_it_holds_much() {
    let flood = "import _eryx\n\
                 while True:\n\
                 \x20   _eryx._eryx_invoke_async('slow', '{}')";
    let requests = CodeLimits::default().max_tool_requests;

    let Some((outcome, growth, _)) = growth_within(requests, flood, 0).await else {
        return;
    };

    println!("{growth} MB, {:?}", outcome.status);
    assert_eq!(
        outcome.status,
        CodeStatus::LimitExceeded(CodeLimit::ToolRequests)
    );
    assert!(growth < 40, "the heap grew by {growth} MB");
}
