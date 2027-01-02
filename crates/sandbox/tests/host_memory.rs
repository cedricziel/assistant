//! What a script can make the server hold outside the interpreter's memory.
//!
//! Counted by the allocator, which does not depend on how busy the machine is.
//! The interpreter's own memory is mapped, so it is not part of the count.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use assistant_core::{
    CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, ScriptResult,
};
use assistant_sandbox::EryxSandbox;
use common::{run, sandbox};
use tokio::sync::Mutex;

struct Counting;

static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
/// Everything allocated so far, freed or not.
static ALLOCATED: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let held = HELD.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK.fetch_max(held, Ordering::Relaxed);
        ALLOCATED.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Tests in this file share the count, so they measure one at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

/// Run `code` and return the most the heap grew by, in MB.
async fn heap_growth(sandbox: &EryxSandbox, code: &str) -> (CodeOutcome, usize) {
    let _alone = ONE_AT_A_TIME.lock().await;
    // Anything set up once is not the script's doing.
    run(sandbox, "pass").await;
    let before = HELD.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);

    let outcome = run(sandbox, code).await;

    let growth = PEAK.load(Ordering::Relaxed).saturating_sub(before);
    (outcome, growth / 1_000_000)
}

#[tokio::test]
async fn a_truncated_file_gives_its_memory_back() {
    let Some(sandbox) = sandbox() else { return };

    for shrink in [
        "f.truncate(0)",
        "os.ftruncate(f.fileno(), 15_000_000); os.ftruncate(f.fileno(), 3)",
    ] {
        // 300 MB in all, of which the limit counts next to nothing at the end.
        let (outcome, growth) = heap_growth(
            sandbox,
            &format!(
                "import os\n\
                 for i in range(20):\n\
                 \x20   with open(f'/tmp/{{i}}', 'wb') as f:\n\
                 \x20       f.write(b'x' * 15_000_000)\n\
                 \x20       f.flush()\n\
                 \x20       {shrink}"
            ),
        )
        .await;

        assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
        assert!(growth < 60, "{shrink}: the heap grew by {growth} MB");
    }
}

#[tokio::test]
async fn a_file_that_shrinks_in_small_steps_gives_its_memory_back() {
    let Some(sandbox) = sandbox() else { return };

    let (outcome, growth) = heap_growth(
        sandbox,
        "import os\n\
         for i in range(10):\n\
         \x20   with open(f'/tmp/{i}', 'wb') as f:\n\
         \x20       f.write(b'x' * 13_000_000)\n\
         \x20       f.flush()\n\
         \x20       size = 13_000_000\n\
         \x20       while size > 100_000:\n\
         \x20           size = size * 2 // 3\n\
         \x20           f.truncate(size)",
    )
    .await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert!(growth < 60, "the heap grew by {growth} MB");
}

#[tokio::test]
async fn renaming_a_file_to_itself_does_not_hide_what_it_holds() {
    let Some(sandbox) = sandbox() else { return };
    let code = "import os\n\
                for i in range(20):\n\
                \x20   path = f'/data/{i}'\n\
                \x20   size = 8_000_000\n\
                \x20   with open(path, 'wb', 0) as f:\n\
                \x20       f.write(b'x' * size)\n\
                \x20   while size > 1000:\n\
                \x20       size = size * 6 // 10\n\
                \x20       os.truncate(path, size)\n\
                \x20       os.rename(path, path)";

    let (outcome, growth) = heap_growth(sandbox, code).await;

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert!(growth < 60, "the heap grew by {growth} MB");
}

#[tokio::test]
async fn a_small_shrink_does_not_copy_the_file() {
    let Some(sandbox) = sandbox() else { return };
    let allocated = async |shrinks: u32| {
        let _alone = ONE_AT_A_TIME.lock().await;
        let before = ALLOCATED.load(Ordering::Relaxed);
        let code = format!(
            "with open('/tmp/f', 'wb') as f:\n\
             \x20   f.write(b'x' * 10_000_000)\n\
             \x20   f.flush()\n\
             \x20   for i in range({shrinks}):\n\
             \x20       f.truncate(9_999_999 - i)\n\
             result = open('/tmp/f', 'rb').seek(0, 2)"
        );
        let outcome = run(sandbox, &code).await;
        assert_eq!(
            outcome.result,
            ScriptResult::Json((10_000_000 - shrinks).into())
        );
        (ALLOCATED.load(Ordering::Relaxed) - before) / 1_000_000
    };

    let (one, twenty) = (allocated(1).await, allocated(20).await);

    assert!(twenty < one + 50, "{one} MB, then {twenty} MB");
}

#[tokio::test]
async fn open_listings_of_a_scratch_folder_are_bounded() {
    let Some(sandbox) = sandbox() else { return };

    let (outcome, growth) = heap_growth(
        sandbox,
        "import os\n\
         for i in range(1000):\n\
         \x20   open(f'/data/{i:04}' + 'n' * 240, 'w').close()\n\
         held = []\n\
         try:\n\
         \x20   while len(held) < 700:\n\
         \x20       held.append(os.scandir('/data'))\n\
         \x20       next(held[-1])\n\
         except OSError:\n\
         \x20   pass\n\
         result = len(held)",
    )
    .await;

    assert!(
        matches!(outcome.result, ScriptResult::Json(_)),
        "{outcome:?}"
    );
    assert!(growth < 100, "the heap grew by {growth} MB");
}

/// Closing the folder behind a listing gives its place among the open files
/// back, while the listing lives on.
#[tokio::test]
async fn open_listings_of_the_library_are_bounded() {
    let Some(sandbox) = sandbox() else { return };

    let (outcome, growth) = heap_growth(
        sandbox,
        "import os\n\
         held = []\n\
         try:\n\
         \x20   while len(held) < 15_000:\n\
         \x20       number = os.open('/python-stdlib', os.O_RDONLY)\n\
         \x20       os.close(number)\n\
         \x20       held.append(os.scandir('/python-stdlib'))\n\
         \x20       next(held[-1])\n\
         \x20       os.close(number)\n\
         except OSError:\n\
         \x20   pass\n\
         result = len(held)",
    )
    .await;

    assert!(
        matches!(outcome.result, ScriptResult::Json(_)),
        "{outcome:?}"
    );
    assert!(growth < 100, "the heap grew by {growth} MB");
}

/// Every open file holds its path.
#[tokio::test]
async fn open_files_with_long_paths_are_bounded() {
    let Some(sandbox) = sandbox() else { return };
    let nested = "path = '/data'\n\
         try:\n\
         \x20   for _ in range(15):\n\
         \x20       os.mkdir(path + '/' + 'd' * 240)\n\
         \x20       path += '/' + 'd' * 240\n\
         except OSError:\n\
         \x20   pass\n\
         path = os.path.dirname(path) + '/f'";
    // Moving a folder makes every path below it longer.
    let moved = "top, path = 'f', '/f'\n\
         open('/data/f', 'w').close()\n\
         for _ in range(15):\n\
         \x20   os.mkdir('/data/new')\n\
         \x20   os.rename('/data/' + top, '/data/new/' + top)\n\
         \x20   top = 'd' * 240\n\
         \x20   os.rename('/data/new', '/data/' + top)\n\
         \x20   path = '/' + top + path\n\
         path = '/data' + path";

    for make in [nested, moved] {
        let (outcome, growth) = heap_growth(
            sandbox,
            &format!(
                "import os\n\
                 {make}\n\
                 held = []\n\
                 try:\n\
                 \x20   while len(held) < 15_000:\n\
                 \x20       held.append(os.open(path, os.O_RDWR | os.O_CREAT))\n\
                 except OSError:\n\
                 \x20   pass\n\
                 result = len(held)"
            ),
        )
        .await;

        assert!(
            matches!(outcome.result, ScriptResult::Json(_)),
            "{outcome:?}"
        );
        assert!(growth < 40, "{make}: the heap grew by {growth} MB");
    }
}

/// The engine keeps what a call passes until the call is answered. With no
/// tools to call, every call is answered at once.
#[tokio::test]
async fn unfinished_calls_to_the_host_hold_nothing() {
    let Some(sandbox) = sandbox() else { return };

    let (outcome, growth) = heap_growth(
        sandbox,
        "import _eryx\n\
         name = 'n' * 100_000\n\
         held = [_eryx._eryx_invoke_async(name, '') for _ in range(400)]\n\
         result = len(held)",
    )
    .await;

    assert_eq!(
        outcome.result,
        ScriptResult::Json(400.into()),
        "{outcome:?}"
    );
    assert!(growth < 15, "the heap grew by {growth} MB");
}

/// A run gives its slot to the next one as it ends, so what it held must be
/// gone by then, and not whenever a background thread gets to it.
#[test]
fn a_run_frees_its_memory_before_it_ends() {
    let Some(sandbox) = sandbox() else { return };
    // The engine cleans up in the background only on a runtime like the server's.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    runtime.block_on(async {
        let _alone = ONE_AT_A_TIME.lock().await;
        run(sandbox, "pass").await;
        let (release, held_up) = std::sync::mpsc::channel::<()>();
        let background = tokio::task::spawn_blocking(move || held_up.recv());

        for (code, limit) in [
            ("pass", None),
            ("while True: pass", Some(CodeLimit::ActiveTime)),
        ] {
            let mut limits = CodeLimits::default();
            limits.max_active_time = Duration::from_secs(1);
            let code = format!("open('/tmp/f', 'wb').write(b'x' * 14_000_000)\n{code}");
            let before = HELD.load(Ordering::Relaxed);

            let outcome = sandbox
                .run(CodeRequest::new(code).with_limits(limits), None)
                .await
                .unwrap();

            let left = HELD.load(Ordering::Relaxed).saturating_sub(before) / 1_000_000;
            let expected = limit.map_or(CodeStatus::Completed, CodeStatus::LimitExceeded);
            assert_eq!(outcome.status, expected, "{outcome:?}");
            assert!(left < 5, "{:?} left {left} MB", outcome.status);
        }
        drop(release);
        background.await.unwrap().unwrap_err();
    });
}

#[cfg(target_os = "linux")]
fn resident_mb() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("RssAnon:"));
    let kb = line.and_then(|line| line.split_whitespace().nth(1));
    kb.unwrap().parse::<usize>().unwrap() / 1000
}

/// The interpreter's memory, which is mapped and so not part of the count.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_finished_run_leaves_no_interpreter_memory_behind() {
    let Some(sandbox) = sandbox() else { return };
    let _alone = ONE_AT_A_TIME.lock().await;
    run(sandbox, "pass").await;
    let before = resident_mb();

    let outcome = run(sandbox, "held = b'1' * 50_000_000").await;

    let left = resident_mb().saturating_sub(before);
    assert_eq!(outcome.status, CodeStatus::Completed);
    assert!(left < 25, "{left} MB stayed mapped");
}

/// What a run frees goes back to the system, not only to the allocator, which
/// would keep it in an arena that later runs on other threads do not use.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn repeated_runs_do_not_pile_up_memory() {
    let Some(sandbox) = sandbox() else { return };
    let _alone = ONE_AT_A_TIME.lock().await;
    run(sandbox, "pass").await;
    let code = "import os\n\
                path = '/data/' + 'f' * 200\n\
                held = [os.open(path, os.O_RDWR | os.O_CREAT) for _ in range(50_000)]";
    let before = resident_mb();

    for _ in 0..3 {
        let runs = (0..4).map(|_| tokio::spawn(run(sandbox, code)));
        for outcome in futures::future::join_all(runs).await {
            assert_eq!(outcome.unwrap().status, CodeStatus::Completed);
        }
    }

    // The last runs give back theirs after they return.
    let mut left = usize::MAX;
    for _ in 0..50 {
        left = resident_mb().saturating_sub(before);
        if left < 40 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{left} MB stayed with the process");
}
