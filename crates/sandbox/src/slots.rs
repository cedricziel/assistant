//! The caps on how many runs the process holds.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::{Duration, Instant};

use assistant_core::types::sandbox::SandboxConfig;
use tokio::sync::{AcquireError, OwnedSemaphorePermit, Semaphore};

use crate::heap;

pub(crate) struct RunSlots {
    unfinished: Arc<Semaphore>,
    running: Arc<Semaphore>,
    queue_timeout: Duration,
}

type Acquiring = Pin<Box<dyn Future<Output = Result<OwnedSemaphorePermit, AcquireError>> + Send>>;

/// Held by a run from its start to its end. Dropping it frees the slot, once the
/// memory the run has freed is back with the system.
pub(crate) struct RunSlot {
    unfinished: Option<OwnedSemaphorePermit>,
    /// `None` while the run is suspended.
    running: Option<OwnedSemaphorePermit>,
    slots: Arc<Semaphore>,
    /// The place in line of a run that wants to go on.
    resuming: Option<Acquiring>,
    taken: Instant,
}

impl RunSlot {
    /// Let another run execute. This one still counts as unfinished.
    pub(crate) fn suspend(&mut self) {
        self.running = None;
    }

    pub(crate) fn is_suspended(&self) -> bool {
        self.running.is_none()
    }

    /// Ready once the run may execute. A suspended run waits in line for as long
    /// as it takes.
    pub(crate) fn poll_resume(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        if self.running.is_none() {
            let slots = &self.slots;
            let resuming = self
                .resuming
                .get_or_insert_with(|| Box::pin(slots.clone().acquire_owned()));
            let permit = ready!(resuming.as_mut().poll(cx));
            self.resuming = None;
            // Nothing closes the semaphore.
            self.running = permit.ok();
        }
        Poll::Ready(())
    }
}

impl Drop for RunSlot {
    fn drop(&mut self) {
        let permits = (self.unfinished.take(), self.running.take());
        if self.taken.elapsed() >= heap::WORTH_TRIMMING {
            heap::trim_then(move || drop(permits));
        }
    }
}

impl RunSlots {
    pub(crate) fn new(config: &SandboxConfig) -> Self {
        Self {
            unfinished: Arc::new(Semaphore::new(config.max_unfinished_runs)),
            running: Arc::new(Semaphore::new(config.max_concurrent_runs)),
            queue_timeout: Duration::from_secs(config.queue_timeout_secs),
        }
    }

    /// Wait for a slot. `None` when the sandbox is busy: too many runs are
    /// unfinished, or none gave up its slot in time.
    pub(crate) async fn take(&self) -> Option<RunSlot> {
        let unfinished = self.unfinished.clone().try_acquire_owned().ok()?;
        // The semaphore hands out slots in the order they were asked for.
        let running = self.running.clone().acquire_owned();
        let running = tokio::time::timeout(self.queue_timeout, running).await;
        Some(RunSlot {
            unfinished: Some(unfinished),
            running: Some(running.ok()?.ok()?),
            slots: self.running.clone(),
            resuming: None,
            taken: Instant::now(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    /// Long enough to tell waiting from an immediate answer.
    const SOON: Duration = Duration::from_millis(100);

    fn slots(running: usize, unfinished: usize, queue_secs: u64) -> RunSlots {
        RunSlots::new(&SandboxConfig {
            max_concurrent_runs: running,
            max_unfinished_runs: unfinished,
            queue_timeout_secs: queue_secs,
        })
    }

    #[tokio::test]
    async fn a_run_above_the_cap_starts_when_a_slot_frees() {
        let slots = slots(1, 4, 30);
        let first = slots.take().await.unwrap();

        let second = slots.take();
        tokio::pin!(second);
        assert!(timeout(SOON, &mut second).await.is_err(), "it must wait");
        drop(first);

        let started = timeout(SOON, second).await.expect("the slot is free");
        assert!(started.is_some());
    }

    #[tokio::test]
    async fn a_queued_run_gives_up_after_the_queue_timeout() {
        let slots = slots(1, 4, 1);
        let _first = slots.take().await.unwrap();

        let second = timeout(Duration::from_secs(5), slots.take())
            .await
            .expect("it stops waiting");

        assert!(second.is_none());
    }

    #[tokio::test]
    async fn waiting_runs_count_towards_the_unfinished_cap() {
        let slots = slots(1, 2, 30);
        let _running = slots.take().await.unwrap();
        let waiting = slots.take();
        tokio::pin!(waiting);
        assert!(timeout(SOON, &mut waiting).await.is_err());

        let third = timeout(SOON, slots.take()).await.expect("no queueing");

        assert!(third.is_none());
    }

    #[tokio::test]
    async fn a_run_dropped_while_waiting_frees_its_place() {
        let slots = slots(1, 2, 30);
        let _running = slots.take().await.unwrap();

        // Each attempt is dropped while it waits.
        for _ in 0..3 {
            assert!(timeout(SOON, slots.take()).await.is_err(), "it must wait");
        }
    }
}
