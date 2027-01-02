//! What a script can make the server hold outside the interpreter's memory.
//!
//! Counted by the allocator, which does not depend on how busy the machine is.
//! The interpreter's own memory is mapped, so it is not part of the count.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use assistant_core::{CodeOutcome, CodeStatus, ScriptResult};
use assistant_sandbox::EryxSandbox;
use common::{run, sandbox};
use tokio::sync::Mutex;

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
