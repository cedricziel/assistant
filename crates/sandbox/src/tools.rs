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
use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use assistant_core::nested_tools::{NestedToolCaller, NestedToolError};
use assistant_core::text::preview;
use eryx::{CallbackHostResult, CallbackRequest};
use futures::StreamExt;
use futures::stream::FuturesUnordered;
use serde_json::{Map, Value, json};
use tokio::sync::{Semaphore, mpsc};

/// Defines `tools`, `ToolError` and `ToolDenied` in the script.
pub(crate) const PREAMBLE: &str = include_str!("tools.py");

/// Calls of one run that execute at once. The rest wait their turn.
const MAX_RUNNING_CALLS: usize = 8;
/// The JSON text of one call's arguments.
const MAX_ARGUMENT_BYTES: usize = 1_000_000;
/// A parsed value takes far more memory than its text: 2 bytes of `0,` become
/// 72, and an object of one entry over 100.
const MAX_ARGUMENT_VALUES: usize = 50_000;
/// The argument text of all unfinished calls of one run.
const MAX_PENDING_BYTES: usize = 32_000_000;
/// Counted for each unfinished call on top of its arguments, so that small
/// calls are limited too.
const CALL_BYTES: usize = 4096;
/// The JSON text of one result.
const MAX_RESULT_BYTES: usize = 4_000_000;
/// The JSON text of all results of one run.
const MAX_RUN_RESULT_BYTES: usize = 64_000_000;
/// The characters of an error, and of the name of a tool that does not exist.
const MAX_ERROR_CHARS: usize = 50_000;
const MAX_NAME_CHARS: usize = 128;

/// One run's tools.
pub(crate) struct Bridge {
    caller: Arc<dyn NestedToolCaller>,
    names: HashSet<String>,
    running: Semaphore,
    pending_bytes: Semaphore,
    result_bytes: AtomicUsize,
}

impl Bridge {
    /// `None` when there is no caller, or it offers no tools.
    pub(crate) fn new(caller: Option<Arc<dyn NestedToolCaller>>) -> Option<Self> {
        let caller = caller?;
        let names: HashSet<_> = caller.tools().into_iter().map(|t| t.code_name).collect();
        (!names.is_empty()).then(|| Self {
            caller,
            names,
            running: Semaphore::new(MAX_RUNNING_CALLS),
            pending_bytes: Semaphore::new(MAX_PENDING_BYTES),
            result_bytes: AtomicUsize::new(0),
        })
    }

    /// Drive `execution`, answering the calls it makes. Calls still running
    /// when it ends, or when this future is dropped, are dropped with it.
    pub(crate) async fn alongside<F: Future>(
        &self,
        execution: F,
        mut requests: mpsc::Receiver<CallbackRequest>,
    ) -> F::Output {
        tokio::select! {
            done = execution => done,
            never = self.serve(&mut requests) => match never {},
        }
    }

    async fn serve(&self, requests: &mut mpsc::Receiver<CallbackRequest>) -> Infallible {
        let mut calls = FuturesUnordered::new();
        loop {
            // Requests are taken as they come, whatever the calls are doing:
            // one left in the channel has not been counted yet.
            tokio::select! {
                Some(request) = requests.recv() => calls.push(self.answer(request)),
                Some(()) = calls.next() => {}
                else => std::future::pending().await,
            }
        }
    }

    async fn answer(&self, request: CallbackRequest) {
        let reply = match self.call(&request.name, request.arguments_json).await {
            Ok(result) => format!("{{\"ok\":{result}}}"),
            Err(NestedToolError::Denied(reason)) => {
                json!({ "denied": preview(&reason, MAX_ERROR_CHARS) }).to_string()
            }
            Err(error) => {
                json!({ "error": preview(&error.to_string(), MAX_ERROR_CHARS) }).to_string()
            }
        };
        // Fails when the script gave up on the call.
        let _ = request.response_tx.send(CallbackHostResult::Ok(reply));
    }

    /// Run one call, and return its result as JSON text.
    async fn call(&self, name: &str, arguments: String) -> Result<String, NestedToolError> {
        if !self.names.contains(name) {
            let name = preview(name, MAX_NAME_CHARS).to_owned();
            return Err(NestedToolError::Unknown(name));
        }
        if arguments.len() > MAX_ARGUMENT_BYTES {
            return Err(failed(format!(
                "the arguments are too large: {} bytes of JSON, and the limit is \
                 {MAX_ARGUMENT_BYTES}",
                arguments.len()
            )));
        }
        let cost = u32::try_from(arguments.len() + CALL_BYTES).unwrap_or(u32::MAX);
        let Ok(_pending) = self.pending_bytes.try_acquire_many(cost) else {
            return Err(failed(
                "too many arguments are waiting in unfinished calls; await some of them first",
            ));
        };
        let _running = self.running.acquire().await.map_err(failed)?;
        // Parsed only now, so that few parsed arguments exist at once.
        let params = parse(&arguments)?;
        drop(arguments);
        let result = self.caller.call(name, params).await?;
        self.bounded_result(&result)
    }

    fn bounded_result(&self, result: &Value) -> Result<String, NestedToolError> {
        let mut text = Bounded(Vec::new());
        serde_json::to_writer(&mut text, result).map_err(|_| {
            failed(format!(
                "the tool ran, but its result is over the limit of {MAX_RESULT_BYTES} bytes"
            ))
        })?;
        let before = self.result_bytes.fetch_add(text.0.len(), Ordering::Relaxed);
        if before + text.0.len() > MAX_RUN_RESULT_BYTES {
            return Err(failed(format!(
                "the tool ran, but the results of this run's tools are over the limit of \
                 {MAX_RUN_RESULT_BYTES} bytes"
            )));
        }
        String::from_utf8(text.0).map_err(failed)
    }
}

fn failed(reason: impl ToString) -> NestedToolError {
    NestedToolError::Failed(reason.to_string())
}

fn parse(arguments: &str) -> Result<Map<String, Value>, NestedToolError> {
    if holds_more_values_than(arguments, MAX_ARGUMENT_VALUES) {
        return Err(failed(format!(
            "the arguments hold more than {MAX_ARGUMENT_VALUES} values"
        )));
    }
    serde_json::from_str(arguments)
        .map_err(|error| failed(format!("the arguments are not a JSON object: {error}")))
}

/// Whether the JSON text holds more than `limit` values, without parsing it.
/// Every value after the outermost follows a `[`, a `{` or a `,`.
fn holds_more_values_than(json: &str, limit: usize) -> bool {
    let (mut values, mut in_string, mut escaped) = (0, false, false);
    json.bytes().any(|byte| {
        if in_string {
            in_string = escaped || byte != b'"';
            escaped = !escaped && byte == b'\\';
        } else {
            in_string = byte == b'"';
            values += usize::from(matches!(byte, b'[' | b'{' | b','));
        }
        values > limit
    })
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
