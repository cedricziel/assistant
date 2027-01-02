//! The host side of the calls a script makes through `tools`.
//!
//! The engine's own callback handler parses a call's arguments before anything
//! can look at their size, and keeps calls running after a run is dropped. So
//! the guest's requests come here instead, and the calls run inside the run's
//! own future.
//!
//! Everything a request carries is the script's, and is bounded before it is
//! parsed, kept or repeated back.

use std::collections::HashSet;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use assistant_core::nested_tools::{NestedToolCaller, NestedToolError};
use assistant_core::text::preview;
use eryx::{CallbackHostResult, CallbackRequest};
use futures::StreamExt;
use futures::stream::FuturesUnordered;
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, Semaphore, mpsc};
use tracing::debug;

use crate::admission::{Admission, Cost};

/// Defines `tools`, `ToolError` and `ToolDenied` in the script.
pub(crate) const PREAMBLE: &str = include_str!("tools.py");

/// Calls of one run that work at once. The rest wait their turn. A call that
/// waits for a person is not at work.
const MAX_RUNNING_CALLS: usize = 8;
/// The JSON text of one call's arguments.
const MAX_ARGUMENT_BYTES: usize = 1_000_000;
/// A parsed value takes far more memory than its text: 2 bytes of `0,` become
/// 72.
const MAX_ARGUMENT_VALUES: usize = 50_000;
/// An object or a list counts as this many values. Measured, an object of one
/// entry takes 364 bytes and a list of one element 285.
const VALUES_PER_CONTAINER: usize = 4;
/// The argument text of all unfinished calls of one run.
const MAX_PENDING_BYTES: usize = 32_000_000;
/// Counted for each unfinished call on top of its arguments, so that small
/// calls are limited too.
const CALL_BYTES: usize = 4096;
/// The JSON text of one result.
const MAX_RESULT_BYTES: usize = 4_000_000;
/// The JSON text of all results, errors and denials of one run. The engine
/// keeps each reply until the script collects it.
const MAX_RUN_RESULT_BYTES: usize = 64_000_000;
/// The characters of an error, and of the name of a tool that does not exist.
const MAX_ERROR_CHARS: usize = 50_000;
const MAX_NAME_CHARS: usize = 128;
/// An error from parsing quotes what it could not parse, escaped.
const MAX_PARSE_ERROR_CHARS: usize = 200;

/// One run's tools.
pub(crate) struct Bridge {
    /// Requests the script may make, whatever becomes of them. The engine keeps
    /// something of each until the script collects the reply.
    max_requests: usize,
    received: AtomicUsize,
    caller: Arc<dyn NestedToolCaller>,
    names: HashSet<String>,
    admission: Arc<Admission>,
    parsing: Mutex<()>,
    pending_bytes: Semaphore,
    result_bytes: AtomicUsize,
}

impl Bridge {
    /// `None` when there is no caller, or it offers no tools.
    pub(crate) fn new(
        caller: Option<Arc<dyn NestedToolCaller>>,
        max_requests: usize,
    ) -> Option<Self> {
        let caller = caller?;
        let names: HashSet<_> = caller.tools().into_iter().map(|t| t.code_name).collect();
        // No more than as many of the largest calls hold.
        let most = Cost {
            values: MAX_RUNNING_CALLS * MAX_ARGUMENT_VALUES,
            bytes: MAX_RUNNING_CALLS * MAX_ARGUMENT_BYTES,
        };
        let admission = Admission::new(caller.approval_waits(), MAX_RUNNING_CALLS, most);
        (!names.is_empty()).then(|| Self {
            max_requests,
            received: AtomicUsize::new(0),
            caller,
            names,
            admission,
            parsing: Mutex::new(()),
            pending_bytes: Semaphore::new(MAX_PENDING_BYTES),
            result_bytes: AtomicUsize::new(0),
        })
    }

    pub(crate) fn has_calls_at_work(&self) -> bool {
        self.admission.has_calls_at_work()
    }

    pub(crate) fn only_waits_for_people(&self) -> bool {
        self.admission.only_waits_for_people()
    }

    /// Count one request. `false` when it is one too many.
    fn count(&self) -> bool {
        self.received.fetch_add(1, Ordering::Relaxed) < self.max_requests
    }

    /// Count the requests nobody has taken. `false` when they are too many.
    pub(crate) fn count_rest(&self, requests: &mut mpsc::Receiver<CallbackRequest>) -> bool {
        std::iter::from_fn(|| requests.try_recv().ok()).all(|_| self.count())
    }

    /// Answer requests, and return when there is one too many. Dropping this
    /// drops the calls that are still running.
    pub(crate) async fn serve(&self, requests: &mut mpsc::Receiver<CallbackRequest>) {
        let mut calls = FuturesUnordered::new();
        let mut waits = self.admission.waits();
        loop {
            // Requests are taken as they come, whatever the calls are doing:
            // one left in the channel has not been counted yet.
            tokio::select! {
                Some(request) = requests.recv() => {
                    // All that wait, not one a turn: the guest makes them much
                    // faster than that.
                    let mut next = Some(request);
                    while let Some(request) = next {
                        if !self.count() {
                            return;
                        }
                        calls.push(self.answer(request));
                        next = requests.try_recv().ok();
                    }
                }
                Some(()) = calls.next() => {}
                () = self.admission.changes(&mut waits) => self.admission.admit(),
                else => std::future::pending().await,
            }
        }
    }

    /// Answer `request`, unless the script gives up on it first. Then the call
    /// is dropped where it is: one still waiting for its turn never runs.
    async fn answer(&self, request: CallbackRequest) {
        let CallbackRequest {
            name,
            arguments_json,
            mut response_tx,
            ..
        } = request;
        let done = tokio::select! {
            biased;
            () = response_tx.closed() => return,
            done = self.call(&name, arguments_json) => done,
        };
        let reply = match done {
            Ok(result) => format!("{{\"ok\":{result}}}"),
            Err(refusal) => self.refuse(refusal),
        };
        // Fails when the script gave up on the call just now.
        let _ = response_tx.send(CallbackHostResult::Ok(reply));
        debug!("answered a tool request");
    }

    /// Run one call, and return its result as JSON text.
    async fn call(&self, name: &str, arguments: String) -> Result<String, Refusal> {
        if !self.names.contains(name) {
            let name = preview(name, MAX_NAME_CHARS).to_owned();
            return Err(NestedToolError::Unknown(name).into());
        }
        if arguments.len() > MAX_ARGUMENT_BYTES {
            return Err(Refusal::NotRun(format!(
                "the arguments are too large: {} bytes of JSON, and the limit is \
                 {MAX_ARGUMENT_BYTES}",
                arguments.len()
            )));
        }
        let values = count_values(&arguments, MAX_ARGUMENT_VALUES);
        if values > MAX_ARGUMENT_VALUES {
            return Err(Refusal::NotRun(format!(
                "the arguments hold more than {MAX_ARGUMENT_VALUES} values, counting each list \
                 and object as {VALUES_PER_CONTAINER}"
            )));
        }
        let cost = u32::try_from(arguments.len() + CALL_BYTES).unwrap_or(u32::MAX);
        let Ok(_pending) = self.pending_bytes.try_acquire_many(cost) else {
            return Err(Refusal::NotRun(
                "too many arguments are waiting in unfinished calls; await some of them first"
                    .to_owned(),
            ));
        };
        let bytes = arguments.len();
        let _admitted = self
            .admission
            .enter(Cost { values, bytes })
            .await
            .ok_or_else(|| Refusal::NotRun("the run is ending".to_owned()))?;
        // Parsed only now, so that few parsed arguments exist at once.
        let params = {
            // Parsing ties up the thread, for all of the run's calls back to
            // back unless they take turns. A yield alone would let the eight
            // running calls yield together and then parse in one go.
            let _turn = self.parsing.lock().await;
            tokio::task::yield_now().await;
            parse(&arguments)?
        };
        drop(arguments);
        let result = self.caller.call(name, params).await?;
        self.bounded_result(&result)
    }

    fn bounded_result(&self, result: &Value) -> Result<String, Refusal> {
        let mut text = Bounded(Vec::new());
        serde_json::to_writer(&mut text, result).map_err(|_| {
            Refusal::Withheld(format!(
                "the tool ran, but its result is over the limit of {MAX_RESULT_BYTES} bytes"
            ))
        })?;
        if !self.spend(text.0.len()) {
            return Err(Refusal::Withheld(format!(
                "the tool ran, but the results of this run's tools are over the limit of \
                 {MAX_RUN_RESULT_BYTES} bytes"
            )));
        }
        String::from_utf8(text.0).map_err(|error| Refusal::Withheld(error.to_string()))
    }

    /// Count `bytes` towards the run's results. `false` once they are spent.
    fn spend(&self, bytes: usize) -> bool {
        self.result_bytes.fetch_add(bytes, Ordering::Relaxed) + bytes <= MAX_RUN_RESULT_BYTES
    }

    /// The reply for a call that gave no result. Once the run's results are
    /// spent it is short and fixed, so that refusals cannot add up to much.
    fn refuse(&self, refusal: Refusal) -> String {
        let (key, reason, spent) = match &refusal {
            // Written by the host, and short.
            Refusal::Withheld(reason) => return json!({ "error": reason }).to_string(),
            Refusal::NotRun(reason) => ("error", reason, "the tool did not run"),
            Refusal::Denied(reason) => ("denied", reason, "not permitted"),
            Refusal::Failed(reason) => ("error", reason, "the tool ran and failed"),
        };
        let reply = json!({ key: preview(reason, MAX_ERROR_CHARS) }).to_string();
        if self.spend(reply.len()) {
            reply
        } else {
            json!({ key: format!("{spent}; the run's result limit is spent") }).to_string()
        }
    }
}

/// Why a call gave the script no result.
enum Refusal {
    NotRun(String),
    Denied(String),
    /// The tool ran, or was meant to, and reported an error.
    Failed(String),
    /// The tool ran, and its result is over a limit.
    Withheld(String),
}

impl From<NestedToolError> for Refusal {
    fn from(error: NestedToolError) -> Self {
        match error {
            NestedToolError::Denied(reason) => Self::Denied(reason),
            NestedToolError::Failed(reason) => Self::Failed(reason),
            not_run => Self::NotRun(not_run.to_string()),
        }
    }
}

fn parse(arguments: &str) -> Result<Map<String, Value>, Refusal> {
    serde_json::from_str(arguments).map_err(|error| {
        let error = error.to_string();
        Refusal::NotRun(format!(
            "the arguments are not a JSON object: {}",
            preview(&error, MAX_PARSE_ERROR_CHARS)
        ))
    })
}

/// The values the JSON text holds, counted without parsing it and no further
/// than the first past `limit`. Every value after the outermost follows a `[`, a
/// `{` or a `,`, and the first two stand for [`VALUES_PER_CONTAINER`].
fn count_values(json: &str, limit: usize) -> usize {
    let (mut values, mut in_string, mut escaped) = (0, false, false);
    // `any` stops at the limit.
    json.bytes().any(|byte| {
        if in_string {
            in_string = escaped || byte != b'"';
            escaped = !escaped && byte == b'\\';
        } else {
            in_string = byte == b'"';
            values += match byte {
                b'[' | b'{' => VALUES_PER_CONTAINER,
                b',' => 1,
                _ => 0,
            };
        }
        values > limit
    });
    values
}

/// Takes at most [`MAX_RESULT_BYTES`], so a large result is not written out in
/// full to be measured.
struct Bounded(Vec<u8>);

impl io::Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() + bytes.len() > MAX_RESULT_BYTES {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::{Mutex, PoisonError};

    use assistant_core::CodeLimits;
    use assistant_core::llm::tool_spec::ToolSpec;
    use assistant_core::nested_tools::{ApprovalWaits, NestedTool};
    use assistant_core::types::sandbox::SandboxConfig;
    use async_trait::async_trait;
    use tokio::sync::{oneshot, watch};

    use super::*;
    use crate::drive::drive;
    use crate::slots::RunSlots;

    /// Notes every call, with the turns another task has had by then. `wait`
    /// returns when the gate lets it, the rest at once.
    struct Gated {
        gate: Semaphore,
        turns: AtomicUsize,
        made: Mutex<Vec<(String, usize)>>,
    }

    impl Gated {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                gate: Semaphore::new(0),
                turns: AtomicUsize::new(0),
                made: Mutex::default(),
            })
        }

        fn made(&self) -> Vec<(String, usize)> {
            self.made
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    #[async_trait]
    impl NestedToolCaller for Gated {
        fn tools(&self) -> Vec<NestedTool> {
            ["after", "wait", "write"]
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
            // Never waits for a person.
            ApprovalWaits::default().subscribe()
        }

        async fn call(
            &self,
            name: &str,
            _params: Map<String, Value>,
        ) -> Result<Value, NestedToolError> {
            self.made
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((name.to_owned(), self.turns.load(Ordering::Relaxed)));
            if name == "wait" {
                let _ = self.gate.acquire().await;
            }
            Ok(Value::Null)
        }
    }

    async fn drive_to_end(
        bridge: Bridge,
        script: impl Future,
        requests: mpsc::Receiver<CallbackRequest>,
    ) {
        let slots = RunSlots::new(&SandboxConfig::default());
        let mut slot = slots.take().await.unwrap();
        let done = drive(
            script,
            Some((bridge, requests)),
            &mut slot,
            &CodeLimits::default(),
        )
        .await;
        assert!(done.is_ok());
    }

    #[tokio::test]
    async fn a_call_cancelled_while_it_waits_for_a_slot_never_reaches_the_tool() {
        let caller = Gated::new();
        let bridge = Bridge::new(Some(caller.clone()), usize::MAX).unwrap();
        let (calls, requests) = mpsc::channel(32);
        let send = |name: &str| {
            let (reply, received) = oneshot::channel();
            calls
                .try_send(CallbackRequest::new(name, "{}", reply))
                .unwrap();
            received
        };
        let script = async {
            let waiting: Vec<_> = (0..MAX_RUNNING_CALLS).map(|_| send("wait")).collect();
            let write = send("write");
            // Refused without a slot, so `write` is in line for one by now.
            send("nope").await.unwrap();

            drop(write);
            caller.gate.add_permits(MAX_RUNNING_CALLS);

            // Behind `write` in the line.
            send("after").await.unwrap();
            for reply in waiting {
                reply.await.unwrap();
            }
        };

        drive_to_end(bridge, script, requests).await;

        let made: Vec<_> = caller.made().into_iter().map(|(name, _)| name).collect();
        assert_eq!(made[MAX_RUNNING_CALLS..], ["after"]);
    }

    #[tokio::test]
    async fn a_run_has_at_most_eight_calls_running() {
        let caller = Gated::new();
        let bridge = Bridge::new(Some(caller.clone()), usize::MAX).unwrap();
        let (calls, requests) = mpsc::channel(32);
        let _replies: Vec<_> = (0..30)
            .map(|_| {
                let (reply, received) = oneshot::channel();
                let request = CallbackRequest::new("wait", "{}", reply);
                calls.try_send(request).unwrap();
                received
            })
            .collect();
        let script = async {
            // Far more turns than starting every call would take.
            for _ in 0..1000 {
                tokio::task::yield_now().await;
            }
            assert_eq!(caller.made().len(), 8);
        };

        drive_to_end(bridge, script, requests).await;
    }

    /// Parsing ties up the thread, so other tasks get a turn before each one.
    #[tokio::test]
    async fn other_tasks_run_between_the_parsing_of_two_calls() {
        let caller = Gated::new();
        let bridge = Bridge::new(Some(caller.clone()), usize::MAX).unwrap();
        let (calls, requests) = mpsc::channel(32);
        let replies: Vec<_> = (0..3 * MAX_RUNNING_CALLS)
            .map(|_| {
                let (reply, received) = oneshot::channel();
                let request = CallbackRequest::new("write", "{}", reply);
                calls.try_send(request).unwrap();
                received
            })
            .collect();
        let other = tokio::spawn({
            let caller = caller.clone();
            async move {
                loop {
                    caller.turns.fetch_add(1, Ordering::Relaxed);
                    tokio::task::yield_now().await;
                }
            }
        });

        let script = async {
            for reply in replies {
                reply.await.unwrap();
            }
        };
        drive_to_end(bridge, script, requests).await;
        other.abort();

        let mut turns: Vec<_> = caller.made().into_iter().map(|(_, turn)| turn).collect();
        turns.dedup();
        assert_eq!(turns.len(), 3 * MAX_RUNNING_CALLS, "{turns:?}");
    }
}
