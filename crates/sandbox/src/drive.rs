//! Runs the guest and its calls in one future, and keeps the run's time.
//!
//! The run's clock stops while only a person can move the run on: the guest has
//! nothing to do, and every call the host has let through waits to be approved.
//! The run then gives up its slot too, and takes one again before the guest goes
//! on. The time the guest is polled always counts.

use std::convert::Infallible;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use assistant_core::{CodeLimit, CodeLimits};
use eryx::CallbackRequest;
use futures::future::BoxFuture;
use futures::task::{ArcWake, AtomicWaker, waker_ref};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::slots::RunSlot;
use crate::tools::Bridge;

/// Run `execution` to its end, answering the calls it makes, or stop it at a
/// limit. Calls still running when this returns, or is dropped, are dropped.
pub(crate) async fn drive<F: Future>(
    execution: F,
    calls: Option<(Bridge, mpsc::Receiver<CallbackRequest>)>,
    work: Option<HostWork>,
    slot: &mut RunSlot,
    limits: &CodeLimits,
) -> Result<F::Output, CodeLimit> {
    let run = within_active_time(execution, calls, work, slot, limits.max_active_time);
    tokio::time::timeout(limits.max_total_time, run)
        .await
        .unwrap_or(Err(CodeLimit::TotalTime))
}

/// What the host does for the guest besides its calls: its network.
pub(crate) struct HostWork {
    pub(crate) serve: BoxFuture<'static, Infallible>,
    /// Set while a request of the guest is being answered.
    pub(crate) busy: Arc<AtomicBool>,
}

async fn within_active_time<F: Future>(
    execution: F,
    calls: Option<(Bridge, mpsc::Receiver<CallbackRequest>)>,
    work: Option<HostWork>,
    slot: &mut RunSlot,
    max_active_time: Duration,
) -> Result<F::Output, CodeLimit> {
    let (bridge, mut requests) = calls.unzip();
    let (work, busy) = work.map(|work| (work.serve, work.busy)).unzip();
    let mut execution = pin!(execution);
    let done = {
        // Ends only when the script makes too many calls.
        let mut serving = pin!(async {
            let calls = async {
                match (&bridge, &mut requests) {
                    (Some(bridge), Some(requests)) => bridge.serve(requests).await,
                    _ => std::future::pending().await,
                }
            };
            let work = async {
                match work {
                    Some(work) => match work.await {},
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = calls => (),
                () = work => (),
            }
        });
        let guest = Wakes::new(true);
        let host = Wakes::new(false);
        let mut clock = Clock::new(max_active_time);
        let mut expiry = pin!(tokio::time::sleep(max_active_time));
        // Since when only a person could move the run on.
        let mut stuck_since = None;
        poll_fn(|cx| {
            guest.parent.register(cx.waker());
            host.parent.register(cx.waker());
            if guest.woken() && slot.poll_resume(cx).is_ready() {
                clock.start_at(Instant::now());
                stuck_since = None;
                guest.reset();
                let waker = waker_ref(&guest);
                let polled = execution.as_mut().poll(&mut Context::from_waker(&waker));
                if let Poll::Ready(done) = polled {
                    return Poll::Ready(Ok(done));
                }
            }
            host.reset();
            let waker = waker_ref(&host);
            // An approved call can work within this poll, the clock still stopped.
            let before = Instant::now();
            if serving
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_ready()
            {
                return Poll::Ready(Err(CodeLimit::ToolRequests));
            }
            let serving_took = before.elapsed();

            let idle = !guest.woken() && !host.woken();
            let working = busy
                .as_ref()
                .is_some_and(|busy| busy.load(Ordering::SeqCst));
            let waits =
                idle && !working && bridge.as_ref().is_some_and(Bridge::only_waits_for_people);
            // Woken, and in line for a slot with no call to charge for.
            let queued = guest.woken()
                && slot.is_suspended()
                && !bridge.as_ref().is_some_and(Bridge::has_calls_at_work);
            if !(waits || queued) {
                stuck_since = None;
                clock.start_at(before);
            } else if let Some(since) = stuck_since {
                // Still so after the thread had its turn, so the guest had not
                // merely yielded.
                clock.stop(since);
                clock.left = clock.left.saturating_sub(serving_took);
                if waits {
                    slot.suspend();
                }
            } else {
                stuck_since = Some(Instant::now());
                // Polled once, this wakes the task again after the wakes that
                // were put off are through.
                let _ = pin!(tokio::task::yield_now()).poll(cx);
            }

            if clock.left.is_zero() {
                return Poll::Ready(Err(CodeLimit::ActiveTime));
            }
            if let Some(deadline) = clock.deadline() {
                if expiry.deadline() != deadline {
                    expiry.as_mut().reset(deadline);
                }
                if Instant::now() >= deadline || expiry.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(Err(CodeLimit::ActiveTime));
                }
            }
            Poll::Pending
        })
        .await
    };
    // The script may have made some just before it ended.
    let too_many = match (&bridge, &mut requests) {
        (Some(bridge), Some(requests)) => done.is_ok() && !bridge.count_rest(requests),
        _ => false,
    };
    if too_many {
        return Err(CodeLimit::ToolRequests);
    }
    done
}

/// Notes that a future was woken, and passes the wake on.
struct Wakes {
    woken: AtomicBool,
    parent: AtomicWaker,
}

impl Wakes {
    fn new(woken: bool) -> Arc<Self> {
        Arc::new(Self {
            woken: AtomicBool::new(woken),
            parent: AtomicWaker::new(),
        })
    }

    fn woken(&self) -> bool {
        self.woken.load(Ordering::SeqCst)
    }

    fn reset(&self) {
        self.woken.store(false, Ordering::SeqCst);
    }
}

impl ArcWake for Wakes {
    fn wake_by_ref(this: &Arc<Self>) {
        this.woken.store(true, Ordering::SeqCst);
        this.parent.wake();
    }
}

/// The active time a run has left.
struct Clock {
    left: Duration,
    /// Set while it runs.
    since: Option<Instant>,
}

impl Clock {
    fn new(left: Duration) -> Self {
        Self {
            left,
            since: Some(Instant::now()),
        }
    }

    /// Run from `at`, if stopped.
    fn start_at(&mut self, at: Instant) {
        self.since.get_or_insert(at);
    }

    /// Stop as of `at`.
    fn stop(&mut self, at: Instant) {
        if let Some(since) = self.since.take() {
            self.left = self
                .left
                .saturating_sub(at.saturating_duration_since(since));
        }
    }

    fn deadline(&self) -> Option<Instant> {
        self.since?.checked_add(self.left)
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    use assistant_core::llm::tool_spec::ToolSpec;
    use assistant_core::nested_tools::{
        ApprovalWaits, NestedTool, NestedToolCaller, NestedToolError,
    };
    use assistant_core::types::sandbox::SandboxConfig;
    use async_trait::async_trait;
    use eryx::CallbackHostResult;
    use serde_json::{Map, Value, json};
    use tokio::sync::{oneshot, watch};
    use tokio::time::{Instant, advance, sleep};

    use super::*;
    use crate::slots::RunSlots;

    /// `ask` waits `secs` for a person, or for ever, then holds the thread for
    /// `busy` seconds, runs for `then` seconds and returns. `work` takes `secs`
    /// and needs nobody.
    #[derive(Default)]
    struct People {
        waits: ApprovalWaits,
        /// Calls of `ask` that have started.
        asked: AtomicUsize,
    }

    #[async_trait]
    impl NestedToolCaller for People {
        fn tools(&self) -> Vec<NestedTool> {
            ["ask", "work"]
                .map(|name| NestedTool {
                    code_name: name.into(),
                    spec: ToolSpec {
                        name: name.into(),
                        description: String::new(),
                        params_schema: json!({ "type": "object" }),
                        is_mutating: false,
                        requires_confirmation: false,
                        requires_rich_client: false,
                    },
                })
                .into()
        }

        fn approval_waits(&self) -> watch::Receiver<usize> {
            self.waits.subscribe()
        }

        async fn call(
            &self,
            name: &str,
            params: Map<String, Value>,
        ) -> Result<Value, NestedToolError> {
            let time = params.get("secs").and_then(Value::as_u64);
            let time = time.map(Duration::from_secs);
            let waiting = (name == "ask").then(|| {
                self.asked.fetch_add(1, Ordering::SeqCst);
                self.waits.enter()
            });
            match time {
                Some(time) => sleep(time).await,
                None => std::future::pending().await,
            }
            drop(waiting);
            if let Some(busy) = params.get("busy").and_then(Value::as_u64) {
                // One poll moves the time on; the rest of `advance` only yields.
                let _ = futures::poll!(pin!(advance(Duration::from_secs(busy))));
            }
            if let Some(then) = params.get("then").and_then(Value::as_u64) {
                sleep(Duration::from_secs(then)).await;
            }
            if params.contains_key("refuse") {
                return Err(NestedToolError::Denied("no".into()));
            }
            Ok(Value::Null)
        }
    }

    /// What a guest does: call tools and compute.
    #[derive(Clone)]
    struct Script(mpsc::Sender<CallbackRequest>);

    impl Script {
        async fn call(
            &self,
            name: &str,
            arguments: Value,
        ) -> oneshot::Receiver<CallbackHostResult> {
            let (reply, received) = oneshot::channel();
            let request = CallbackRequest::new(name, arguments.to_string(), reply);
            self.0.send(request).await.unwrap();
            received
        }

        /// Computes as the guest does: it gives up the thread now and then and
        /// wants it back at once.
        async fn compute(&self, secs: u64) {
            for _ in 0..secs * 10 {
                advance(Duration::from_millis(100)).await;
            }
        }
    }

    fn limits(active_secs: u64) -> CodeLimits {
        let mut limits = CodeLimits::default();
        limits.max_active_time = Duration::from_secs(active_secs);
        limits
    }

    fn slots(running: usize, unfinished: usize) -> RunSlots {
        RunSlots::new(&SandboxConfig {
            max_concurrent_runs: running,
            max_unfinished_runs: unfinished,
            queue_timeout_secs: 1,
        })
    }

    /// Drive the guest `script` makes, holding `slot`.
    async fn run<S, F>(
        caller: Arc<People>,
        slot: &mut RunSlot,
        limits: CodeLimits,
        script: S,
    ) -> Result<F::Output, CodeLimit>
    where
        S: FnOnce(Script) -> F,
        F: Future,
    {
        let (calls, requests) = mpsc::channel(1 << 16);
        let bridge = Bridge::new(Some(caller), limits.max_tool_requests).unwrap();
        let guest = script(Script(calls));
        drive(guest, Some((bridge, requests)), None, slot, &limits).await
    }

    #[tokio::test(start_paused = true)]
    async fn time_on_the_network_is_charged_while_a_call_waits_for_a_person() {
        let mut slot = slots(1, 1).take().await.unwrap();
        let (calls, requests) = mpsc::channel(8);
        let bridge = Bridge::new(Some(Arc::new(People::default())), 8).unwrap();
        let script = Script(calls);
        // The guest is blocked on a request that the host is answering.
        let guest = async move {
            let _asked = script.call("ask", json!({})).await;
            std::future::pending::<()>().await;
        };
        let network = HostWork {
            serve: Box::pin(std::future::pending()),
            busy: Arc::new(AtomicBool::new(true)),
        };

        let calls = Some((bridge, requests));
        let done = drive(guest, calls, Some(network), &mut slot, &limits(10)).await;

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    /// A run with ten seconds of active time, alone in the sandbox.
    async fn ten_seconds<S, F>(script: S) -> Result<F::Output, CodeLimit>
    where
        S: FnOnce(Script) -> F,
        F: Future,
    {
        let mut slot = slots(1, 1).take().await.unwrap();
        run(Arc::default(), &mut slot, limits(10), script).await
    }

    fn waiting(caller: &People) -> usize {
        *caller.waits.subscribe().borrow()
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_for_a_person_does_not_use_the_time_limit() {
        let done = ten_seconds(|script| async move {
            let one = script.call("ask", json!({ "secs": 300 })).await;
            let other = script.call("ask", json!({ "secs": 400 })).await;
            assert!(one.await.is_ok() && other.await.is_ok());
        })
        .await;

        assert_eq!(done, Ok(()));
    }

    #[tokio::test(start_paused = true)]
    async fn computing_while_a_person_is_waited_for_uses_the_time_limit() {
        let done = ten_seconds(|script| async move {
            let _asked = script.call("ask", json!({})).await;
            script.compute(11).await;
        })
        .await;

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    #[tokio::test(start_paused = true)]
    async fn a_tool_running_beside_a_waiting_call_uses_the_time_limit() {
        let done = ten_seconds(|script| async move {
            let _asked = script.call("ask", json!({ "secs": 300 })).await;
            let _ = script.call("work", json!({ "secs": 11 })).await.await;
        })
        .await;

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    #[tokio::test(start_paused = true)]
    async fn a_script_that_sleeps_with_nobody_to_wait_for_uses_the_time_limit() {
        let done = ten_seconds(|_| sleep(Duration::from_secs(11))).await;

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    #[tokio::test(start_paused = true)]
    async fn the_time_before_and_after_a_wait_adds_up() {
        let done = ten_seconds(|script| async move {
            script.compute(6).await;
            let _ = script.call("ask", json!({ "secs": 100 })).await.await;
            script.compute(6).await;
        })
        .await;

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    /// Each time the guest is woken it computes for a while and sleeps again.
    #[tokio::test(start_paused = true)]
    async fn bursts_between_sleeps_add_up() {
        let done = ten_seconds(|script| async move {
            let _asked = script.call("ask", json!({})).await;
            for _ in 0..3 {
                sleep(Duration::from_secs(20)).await;
                // The time moves within one poll.
                advance(Duration::from_secs(4)).await;
            }
        })
        .await;

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    /// A rejection, and an approval that expires, end a wait like any other.
    #[tokio::test(start_paused = true)]
    async fn the_clock_runs_again_after_a_refusal() {
        // 600 seconds is how long an approval stays open.
        for (then, outcome) in [(3, Ok(())), (11, Err(CodeLimit::ActiveTime))] {
            let done = ten_seconds(|script| async move {
                let refused = script
                    .call("ask", json!({ "secs": 600, "refuse": true }))
                    .await;
                assert!(refused.await.is_ok(), "the script gets a reply");
                script.compute(then).await;
            })
            .await;

            assert_eq!(done, outcome, "{then} seconds after");
        }
    }

    /// An approved tool works before the guest is polled again.
    #[tokio::test(start_paused = true)]
    async fn work_done_as_soon_as_a_call_is_approved_uses_the_time_limit() {
        for (then, outcome) in [(3, Ok(())), (5, Err(CodeLimit::ActiveTime))] {
            let done = ten_seconds(|script| async move {
                let approved = script.call("ask", json!({ "secs": 300, "busy": 6 })).await;
                assert!(approved.await.is_ok(), "the script gets a reply");
                script.compute(then).await;
            })
            .await;

            assert_eq!(done, outcome, "{then} seconds after");
        }
    }

    /// Such work can end while the run still waits for another person.
    #[tokio::test(start_paused = true)]
    async fn that_work_is_charged_while_another_call_waits() {
        let done = ten_seconds(|script| async move {
            let _asked = script.call("ask", json!({})).await;
            let _unread = script.call("ask", json!({ "secs": 300, "busy": 11 })).await;
            std::future::pending::<()>().await;
        })
        .await;

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    /// A caller that never waits hands out a closed channel.
    #[tokio::test(start_paused = true)]
    async fn a_channel_that_will_not_change_is_left_alone() {
        struct Never;
        #[async_trait]
        impl NestedToolCaller for Never {
            fn tools(&self) -> Vec<NestedTool> {
                People::default().tools()
            }
            fn approval_waits(&self) -> watch::Receiver<usize> {
                ApprovalWaits::default().subscribe()
            }
            async fn call(&self, _: &str, _: Map<String, Value>) -> Result<Value, NestedToolError> {
                std::future::pending().await
            }
        }
        let mut slot = slots(1, 1).take().await.unwrap();
        let (calls, requests) = mpsc::channel(8);
        let bridge = Bridge::new(Some(Arc::new(Never)), 8).unwrap();
        let script = Script(calls);
        let guest = async move {
            let _ = script.call("work", json!({})).await.await;
        };

        // The clock only moves on its own while nothing spins.
        let done = drive(
            guest,
            Some((bridge, requests)),
            None,
            &mut slot,
            &limits(10),
        )
        .await;

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    #[tokio::test(start_paused = true)]
    async fn a_run_ends_after_its_total_time_however_long_it_waited() {
        let caller = Arc::new(People::default());
        let mut slot = slots(1, 1).take().await.unwrap();
        let mut limits = limits(10);
        limits.max_total_time = Duration::from_secs(1_000);
        let started = Instant::now();

        let done = run(caller.clone(), &mut slot, limits, |script| async move {
            let _ = script.call("ask", json!({})).await.await;
        })
        .await;

        assert_eq!(done, Err(CodeLimit::TotalTime));
        assert_eq!(started.elapsed(), Duration::from_secs(1_000));
        assert_eq!(waiting(&caller), 0, "the question is withdrawn");
    }

    #[tokio::test(start_paused = true)]
    async fn another_run_starts_while_every_slot_waits_and_the_script_takes_one_back() {
        let slots = slots(1, 3);
        let mut slot = slots.take().await.unwrap();
        let caller = Arc::new(People::default());
        let ran_on = Arc::new(AtomicBool::new(false));
        let ran = ran_on.clone();
        let first = run(caller.clone(), &mut slot, limits(10), |script| async move {
            let _ = script.call("ask", json!({ "secs": 50 })).await.await;
            ran.store(true, Ordering::SeqCst);
        });
        let second = async {
            sleep(Duration::from_secs(1)).await;
            let other = slots.take().await.expect("a run that waits holds no slot");
            // The answer comes after 50 seconds. There is no slot until 500.
            sleep(Duration::from_secs(500)).await;
            assert!(
                !ran_on.load(Ordering::SeqCst),
                "the script ran without a slot"
            );
            drop(other);
        };

        let (done, ()) = tokio::join!(first, second);

        // The 450 seconds spent queued were not charged either.
        assert_eq!(done, Ok(()));
        assert!(ran_on.load(Ordering::SeqCst));
    }

    /// The script is in line for a slot when the second approval arrives, and
    /// its tool runs while it waits there.
    #[tokio::test(start_paused = true)]
    async fn a_tool_that_runs_while_the_script_queues_uses_the_time_limit() {
        let slots = slots(1, 3);
        let mut slot = slots.take().await.unwrap();
        let first = run(Arc::default(), &mut slot, limits(10), |script| async move {
            let soon = script.call("ask", json!({ "secs": 50 })).await;
            let later = script.call("ask", json!({ "secs": 60, "then": 20 })).await;
            assert!(soon.await.is_ok() && later.await.is_ok());
        });
        let second = async {
            sleep(Duration::from_secs(1)).await;
            let other = slots.take().await.expect("a run that waits holds no slot");
            sleep(Duration::from_secs(500)).await;
            drop(other);
        };

        let (done, ()) = tokio::join!(first, second);

        assert_eq!(done, Err(CodeLimit::ActiveTime));
    }

    #[tokio::test(start_paused = true)]
    async fn the_slot_is_kept_while_the_script_computes_or_a_tool_runs() {
        let slots = slots(1, 3);
        let mut slot = slots.take().await.unwrap();
        let first = run(
            Arc::default(),
            &mut slot,
            limits(100),
            |script| async move {
                let _asked = script.call("ask", json!({ "secs": 30 })).await;
                script.compute(3).await;
                let _ = script.call("work", json!({ "secs": 3 })).await.await;
            },
        );
        let second = async {
            // Each try gives up after a second.
            sleep(Duration::from_millis(500)).await;
            assert!(slots.take().await.is_none(), "while the script computes");
            sleep(Duration::from_millis(3_000)).await;
            assert!(slots.take().await.is_none(), "while a tool runs");
        };

        let (done, ()) = tokio::join!(first, second);

        assert_eq!(done, Ok(()));
    }

    /// Nine calls to approve, and one that needs nobody.
    #[tokio::test(start_paused = true)]
    async fn calls_that_wait_for_a_person_leave_room_for_the_rest() {
        let caller = Arc::new(People::default());
        let mut slot = slots(1, 1).take().await.unwrap();

        let done = run(caller.clone(), &mut slot, limits(10), |script| async move {
            let mut asked = Vec::new();
            for _ in 0..9 {
                asked.push(script.call("ask", json!({ "secs": 300 })).await);
            }
            let free = script.call("work", json!({ "secs": 1 })).await.await;
            assert!(free.is_ok());
            sleep(Duration::from_secs(1)).await;
            let waiting = waiting(&caller);
            for reply in asked {
                reply.await.unwrap();
            }
            waiting
        })
        .await;

        assert_eq!(done, Ok(9));
    }

    /// What the parsed arguments of waiting calls hold stays bounded: no more
    /// than eight of the largest.
    #[tokio::test(start_paused = true)]
    async fn large_arguments_do_not_pile_up_behind_waiting_calls() {
        let caller = Arc::new(People::default());
        let mut slot = slots(1, 1).take().await.unwrap();
        let mut limits = limits(10);
        limits.max_total_time = Duration::from_secs(1_000);
        let values = vec![0; 49_000];
        let text = "x".repeat(900_000);

        for arguments in [json!({ "values": values }), json!({ "text": text })] {
            let caller = Arc::new(People::default());
            let done = run(
                caller.clone(),
                &mut slot,
                limits.clone(),
                |script| async move {
                    let mut asked = Vec::new();
                    for _ in 0..12 {
                        asked.push(script.call("ask", arguments.clone()).await);
                    }
                    for reply in asked {
                        let _ = reply.await;
                    }
                },
            )
            .await;

            // Queued behind them, and still nothing for the clock to count.
            assert_eq!(done, Err(CodeLimit::TotalTime));
            assert_eq!(caller.asked.load(Ordering::SeqCst), 8);
        }
        drop(caller);
    }
}
