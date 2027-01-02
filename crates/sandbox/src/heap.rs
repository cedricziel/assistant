//! Giving freed memory back to the system.
//!
//! glibc keeps what is freed in the arena of the thread that allocated it. A
//! script can make the server allocate a lot in small pieces, such as the paths
//! of its open files, and the next run is likely to use another arena. So the
//! process would grow with every run. musl gives such memory back on its own.
//! macOS has not been measured.

use std::time::Duration;

/// How long a run takes at least to leave much behind. Trimming takes some
/// milliseconds, which would be most of the time of a short run.
pub(crate) const WORTH_TRIMMING: Duration = Duration::from_millis(50);

/// Give back what the process has freed, then call `done`. Runs on a thread of
/// its own, because it blocks.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(crate) fn trim_then(done: impl FnOnce() + Send + 'static) {
    // When no thread starts, `done` is dropped with what it holds.
    let _ = std::thread::Builder::new()
        .name("sandbox-trim".into())
        .spawn(move || {
            // SAFETY: takes no pointer and locks what it touches.
            unsafe { libc::malloc_trim(0) };
            done();
        });
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub(crate) fn trim_then(done: impl FnOnce() + Send + 'static) {
    done();
}
