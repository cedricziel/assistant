//! One browser per conversation, closed when unused.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex, Once, Weak};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use tokio::sync::{Mutex, OwnedMutexGuard, OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;
use uuid::Uuid;

use assistant_core::types::browser::BrowserConfig;

use crate::cdp::lock;
use crate::session::Session;

const MAX_REAP_INTERVAL: Duration = Duration::from_secs(30);

struct Running {
    session: Session,
    last_used: Instant,
    _permit: OwnedSemaphorePermit,
}

type Slot = Arc<Mutex<Option<Running>>>;

struct Inner {
    executable: PathBuf,
    profiles: PathBuf,
    idle_timeout: Duration,
    permits: Arc<Semaphore>,
    max_sessions: usize,
    slots: StdMutex<HashMap<Uuid, Slot>>,
    reaper: Once,
}

/// The browsers of this process.
pub struct Browsers {
    inner: Arc<Inner>,
}

impl Browsers {
    /// Browsers that run `executable` and keep their profiles in the
    /// directory for temporary files.
    pub fn new(executable: PathBuf, config: &BrowserConfig) -> Self {
        Self::with_profiles_in(std::env::temp_dir(), executable, config)
    }

    /// [`new`](Self::new), with the profiles in `profiles`.
    pub fn with_profiles_in(
        profiles: PathBuf,
        executable: PathBuf,
        config: &BrowserConfig,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                executable,
                profiles,
                idle_timeout: Duration::from_secs(config.idle_timeout_secs),
                permits: Arc::new(Semaphore::new(config.max_sessions)),
                max_sessions: config.max_sessions,
                slots: StdMutex::default(),
                reaper: Once::new(),
            }),
        }
    }

    /// Exclusive use of `conversation_id`'s browser. Waits for an earlier call
    /// of the same conversation to finish.
    pub async fn lease(&self, conversation_id: Uuid) -> Lease {
        self.inner.reaper.call_once(|| {
            tokio::spawn(reap(Arc::downgrade(&self.inner)));
        });
        let slot = lock(&self.inner.slots)
            .entry(conversation_id)
            .or_default()
            .clone();
        Lease {
            inner: self.inner.clone(),
            running: slot.lock_owned().await,
        }
    }
}

/// A conversation's browser, held for one call.
pub struct Lease {
    inner: Arc<Inner>,
    running: OwnedMutexGuard<Option<Running>>,
}

impl Lease {
    /// The running browser.
    pub fn session(&self) -> Result<&Session> {
        self.running
            .as_ref()
            .map(|running| &running.session)
            .ok_or_else(|| anyhow!("No page is open. Use the open action first."))
    }

    /// The running browser, started if there is none or if it crashed.
    pub async fn session_or_start(&mut self) -> Result<&Session> {
        if self.running.as_mut().is_some_and(|r| !r.session.is_alive()) {
            self.running.take();
        }
        if self.running.is_none() {
            let Ok(permit) = self.inner.permits.clone().try_acquire_owned() else {
                bail!(
                    "All {} browsers are in use by other conversations. Try again later.",
                    self.inner.max_sessions
                );
            };
            *self.running = Some(Running {
                session: Session::launch(&self.inner.executable, &self.inner.profiles).await?,
                last_used: Instant::now(),
                _permit: permit,
            });
        }
        self.session()
    }

    /// Close the browser. Returns whether one was running.
    pub fn close(&mut self) -> bool {
        self.running.take().is_some()
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(running) = self.running.as_mut() {
            running.last_used = Instant::now();
        }
    }
}

/// Close browsers unused for the idle timeout until the pool is dropped.
async fn reap(inner: Weak<Inner>) {
    loop {
        let Some(interval) = inner
            .upgrade()
            .map(|inner| (inner.idle_timeout / 2).min(MAX_REAP_INTERVAL))
        else {
            return;
        };
        tokio::time::sleep(interval).await;
        let Some(inner) = inner.upgrade() else {
            return;
        };
        lock(&inner.slots).retain(|_, slot| {
            // Someone holding the slot besides the map is using it or about to.
            if Arc::strong_count(slot) > 1 {
                return true;
            }
            let Ok(mut running) = slot.try_lock() else {
                return true;
            };
            if running
                .as_ref()
                .is_some_and(|r| r.last_used.elapsed() < inner.idle_timeout)
            {
                return true;
            }
            running.take();
            false
        });
    }
}
