//! Which of a run's calls may go to their tool.
//!
//! A few may be at work at once. Calls that wait for a person do not count among
//! them, so that they hold up no call that needs nobody. What the parsed
//! arguments of all let through hold stays bounded, waiting or not.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{oneshot, watch};

/// What the parsed arguments of one call take up.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Cost {
    pub(crate) values: usize,
    /// Of the JSON text, which the strings among them repeat.
    pub(crate) bytes: usize,
}

pub(crate) struct Admission {
    /// The number of calls waiting for a person.
    waits: watch::Receiver<usize>,
    at_work: usize,
    most: Cost,
    queue: Mutex<Queue>,
}

#[derive(Default)]
struct Queue {
    admitted: usize,
    held: Cost,
    line: VecDeque<(Cost, oneshot::Sender<Admitted>)>,
}

/// One call let through, until dropped.
pub(crate) struct Admitted {
    admission: Arc<Admission>,
    cost: Cost,
}

impl Drop for Admitted {
    fn drop(&mut self) {
        {
            let mut queue = self.admission.queue();
            queue.admitted -= 1;
            queue.held.values -= self.cost.values;
            queue.held.bytes -= self.cost.bytes;
        }
        self.admission.admit();
    }
}

impl Admission {
    /// Let `at_work` calls work at once, and all let through hold at most `most`.
    pub(crate) fn new(waits: watch::Receiver<usize>, at_work: usize, most: Cost) -> Arc<Self> {
        Arc::new(Self {
            waits,
            at_work,
            most,
            queue: Mutex::default(),
        })
    }

    /// Wait to be let through. Calls go in the order they came, except that one
    /// whose arguments do not fit lets smaller ones pass.
    pub(crate) async fn enter(self: &Arc<Self>, cost: Cost) -> Option<Admitted> {
        let (reply, admitted) = oneshot::channel();
        self.queue().line.push_back((cost, reply));
        self.admit();
        admitted.await.ok()
    }

    /// Let through whoever now may. To be called when the count of waiting calls
    /// has changed.
    pub(crate) fn admit(self: &Arc<Self>) {
        let waiting = *self.waits.borrow();
        let mut through = Vec::new();
        {
            let mut queue = self.queue();
            let mut next = 0;
            while queue.admitted.saturating_sub(waiting) < self.at_work {
                let Some((cost, reply)) = queue.line.get(next) else {
                    break;
                };
                let (cost, given_up) = (*cost, reply.is_closed());
                let fits = queue.held.values + cost.values <= self.most.values
                    && queue.held.bytes + cost.bytes <= self.most.bytes;
                if !given_up && !fits {
                    next += 1;
                    continue;
                }
                let Some((_, reply)) = queue.line.remove(next) else {
                    break;
                };
                if !given_up {
                    queue.admitted += 1;
                    queue.held.values += cost.values;
                    queue.held.bytes += cost.bytes;
                    through.push((cost, reply));
                }
            }
        }
        // Outside the lock: one that is not taken is dropped, which locks it.
        for (cost, reply) in through {
            let _ = reply.send(Admitted {
                admission: self.clone(),
                cost,
            });
        }
    }

    /// Resolves when the count of waiting calls changes. Never, once it cannot.
    pub(crate) async fn changes(&self, waits: &mut watch::Receiver<usize>) {
        if waits.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }

    pub(crate) fn waits(&self) -> watch::Receiver<usize> {
        self.waits.clone()
    }

    /// Whether a call that was let through is not waiting for a person.
    pub(crate) fn has_calls_at_work(&self) -> bool {
        self.queue().admitted > *self.waits.borrow()
    }

    /// Whether calls wait for a person and none that was let through does not.
    pub(crate) fn only_waits_for_people(&self) -> bool {
        *self.waits.borrow() > 0 && !self.has_calls_at_work()
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
