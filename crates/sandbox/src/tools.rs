//! The host side of the calls a script makes: `tools.<name>(…)` in Python, and
//! the `tools.<name>` commands of a shell script.
//!
//! The engine's own callback handler parses a call's arguments before anything
//! can look at their size, and keeps calls running after a run is dropped. So
//! the guest's requests come here instead, and the calls run inside the run's
//! own future.
//!
//! Everything a request carries is the script's, and is bounded before it is
//! parsed, kept or repeated back.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use assistant_core::CodeLanguage;
use assistant_core::nested_tools::{NestedToolCaller, NestedToolError};
use assistant_core::text::preview;
use eryx::{
    Callback, CallbackError, CallbackHostResult, CallbackRequest, CommandCallback, CommandOutput,
};
use futures::StreamExt;
use futures::stream::FuturesUnordered;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, Semaphore, SemaphorePermit, mpsc};
use tracing::debug;

use crate::admission::{Admission, Cost};
use crate::command_line;

/// Defines `tools`, `ToolError` and `ToolDenied` in the script.
pub(crate) const PREAMBLE: &str = include_str!("tools.py");

/// A shell script calls `file_read` as `tools.file_read`.
const COMMAND_PREFIX: &str = "tools.";
/// A command's exit status when its call is not permitted, and for any other
/// failure.
const DENIED_EXIT: i32 = 126;
const FAILED_EXIT: i32 = 1;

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

/// The kinds of failure, as `tools.py` reads them.
const ERROR: &str = "error";
const DENIED: &str = "denied";

/// One run's tools.
pub(crate) struct Bridge {
    /// Requests the script may make, whatever becomes of them. The engine keeps
    /// something of each until the script collects the reply.
    max_requests: usize,
    received: AtomicUsize,
    caller: Arc<dyn NestedToolCaller>,
    /// The parameters of each tool, by code name.
    names: HashMap<String, Option<Map<String, Value>>>,
    /// How the script makes its calls and reads their replies.
    language: CodeLanguage,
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
        let names: HashMap<_, _> = caller
            .tools()
            .into_iter()
            .map(|tool| {
                let properties = tool.spec.params_schema.get("properties");
                (
                    tool.code_name,
                    properties.and_then(Value::as_object).cloned(),
                )
            })
            .collect();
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
            language: CodeLanguage::Python,
            admission,
            parsing: Mutex::new(()),
            pending_bytes: Semaphore::new(MAX_PENDING_BYTES),
            result_bytes: AtomicUsize::new(0),
        })
    }

    /// Answer the calls of a script in `language`.
    pub(crate) fn for_language(mut self, language: CodeLanguage) -> Self {
        self.language = language;
        self
    }

    /// The commands to declare to a shell. Python reaches its tools through
    /// `tools`, so it has none. The engine never runs them: their calls come
    /// to [`serve`](Self::serve).
    pub(crate) fn commands(&self) -> Vec<Arc<dyn Callback>> {
        if self.language != CodeLanguage::Shell {
            return Vec::new();
        }
        self.names
            .keys()
            .map(|name| {
                // No description: a tool's own can be a third party's.
                let command = CommandCallback::new(format!("{COMMAND_PREFIX}{name}"), "", |_| {
                    Box::pin(async {
                        Err(CallbackError::ExecutionFailed("not run here".to_owned()))
                    })
                });
                Arc::new(command) as Arc<dyn Callback>
            })
            .collect()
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
        let call = async {
            match self.language {
                CodeLanguage::Python => self.call(&name, arguments_json).await,
                CodeLanguage::Shell => self.call_command(&name, arguments_json).await,
            }
        };
        let done = tokio::select! {
            biased;
            () = response_tx.closed() => return,
            done = call => done,
        };
        let reply = match self.language {
            CodeLanguage::Python => CallbackHostResult::Ok(match done {
                Ok(result) => format!("{{\"ok\":{result}}}"),
                Err(refusal) => {
                    let (key, reason) = self.explain(refusal);
                    json!({ key: reason }).to_string()
                }
            }),
            CodeLanguage::Shell => self.command_reply(&name, done),
        };
        // Fails when the script gave up on the call just now.
        let _ = response_tx.send(reply);
        debug!("answered a tool request");
    }

    /// The parameters of the tool called `name`, if there is one.
    fn tool(&self, name: &str) -> Result<Option<&Map<String, Value>>, Refusal> {
        match self.names.get(name) {
            Some(properties) => Ok(properties.as_ref()),
            None => {
                let name = preview(name, MAX_NAME_CHARS).to_owned();
                Err(NestedToolError::Unknown(name).into())
            }
        }
    }

    /// Run the call a command line asks for. `request` is the engine's JSON of
    /// the command's arguments and its stdin, which no tool reads.
    async fn call_command(&self, name: &str, request: String) -> Result<String, Refusal> {
        #[derive(Deserialize)]
        struct CommandLine {
            args: Vec<String>,
        }
        let name = name.strip_prefix(COMMAND_PREFIX).unwrap_or(name);
        let properties = self.tool(name)?;
        within_bounds("the arguments and stdin", &request)?;
        let arguments = {
            let _pending = self.pending(request.len())?;
            let _turn = self.parsing.lock().await;
            tokio::task::yield_now().await;
            let line: CommandLine = serde_json::from_str(&request)
                .map_err(|_| Refusal::NotRun("the command line is not readable".to_owned()))?;
            command_line::arguments(&line.args, properties).map_err(Refusal::NotRun)?
        };
        drop(request);
        self.call(name, arguments).await
    }

    /// Count `bytes` of arguments as held by an unfinished call, until the
    /// permit is dropped.
    fn pending(&self, bytes: usize) -> Result<SemaphorePermit<'_>, Refusal> {
        let cost = u32::try_from(bytes + CALL_BYTES).unwrap_or(u32::MAX);
        self.pending_bytes.try_acquire_many(cost).map_err(|_| {
            Refusal::NotRun(
                "too many arguments are waiting in unfinished calls; await some of them first"
                    .to_owned(),
            )
        })
    }

    /// What the command `name` prints and exits with.
    fn command_reply(&self, name: &str, done: Result<String, Refusal>) -> CallbackHostResult {
        let output = match done {
            Ok(result) => {
                // Text is printed as it is, and everything else as JSON.
                let mut text = serde_json::from_str::<String>(&result).unwrap_or(result);
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                CommandOutput {
                    stdout: text.into_bytes(),
                    stderr: Vec::new(),
                    exit_code: 0,
                }
            }
            Err(refusal) => {
                let (key, reason) = self.explain(refusal);
                let name = preview(name, MAX_NAME_CHARS);
                CommandOutput {
                    stdout: Vec::new(),
                    stderr: format!("{name}: {reason}\n").into_bytes(),
                    exit_code: if key == DENIED {
                        DENIED_EXIT
                    } else {
                        FAILED_EXIT
                    },
                }
            }
        };
        match output.into_value() {
            Ok(value) => CallbackHostResult::Ok(value.to_string()),
            Err(error) => CallbackHostResult::Err(error.to_string()),
        }
    }

    /// Run one call, and return its result as JSON text.
    async fn call(&self, name: &str, arguments: String) -> Result<String, Refusal> {
        self.tool(name)?;
        let values = within_bounds("the arguments", &arguments)?;
        let _pending = self.pending(arguments.len())?;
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

    /// Why a call gave no result, as the kind of failure and the reason. Once
    /// the run's results are spent the reason is short and fixed, so that
    /// refusals cannot add up to much.
    fn explain(&self, refusal: Refusal) -> (&'static str, String) {
        let (key, reason, spent) = match &refusal {
            // Written by the host, and short.
            Refusal::Withheld(reason) => return (ERROR, reason.clone()),
            Refusal::NotRun(reason) => (ERROR, reason, "the tool did not run"),
            Refusal::Denied(reason) => (DENIED, reason, "not permitted"),
            Refusal::Failed(reason) => (ERROR, reason, "the tool ran and failed"),
        };
        let reason = preview(reason, MAX_ERROR_CHARS);
        if self.spend(json!({ key: reason }).to_string().len()) {
            (key, reason.to_owned())
        } else {
            (key, format!("{spent}; the run's result limit is spent"))
        }
    }
}

/// The values `json` holds, if it is small enough to parse.
fn within_bounds(what: &str, json: &str) -> Result<usize, Refusal> {
    if json.len() > MAX_ARGUMENT_BYTES {
        return Err(Refusal::NotRun(format!(
            "{what} are too large: {} bytes of JSON, and the limit is {MAX_ARGUMENT_BYTES}",
            json.len()
        )));
    }
    let values = count_values(json, MAX_ARGUMENT_VALUES);
    if values > MAX_ARGUMENT_VALUES {
        return Err(Refusal::NotRun(format!(
            "{what} hold more than {MAX_ARGUMENT_VALUES} values, counting each list and object \
             as {VALUES_PER_CONTAINER}"
        )));
    }
    Ok(values)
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

    /// A command line is held from the moment it arrives, so it counts while it
    /// waits its turn to be translated.
    #[tokio::test]
    async fn command_lines_waiting_their_turn_are_limited() {
        let caller = Gated::new();
        let bridge = Bridge::new(Some(caller.clone()), usize::MAX)
            .unwrap()
            .for_language(CodeLanguage::Shell);
        let (calls, mut requests) = mpsc::channel(64);
        let line = json!({ "args": ["--x", "a".repeat(900_000)] }).to_string();
        // 40 of them, against 32 MB.
        let mut replies: Vec<_> = (0..40)
            .map(|_| {
                let (reply, received) = oneshot::channel();
                let request = CallbackRequest::new("tools.write", line.clone(), reply);
                calls.try_send(request).unwrap();
                received
            })
            .collect();
        // Nothing is translated while this is held.
        let _turn = bridge.parsing.lock().await;

        let last = replies.pop().unwrap();
        let refused = tokio::select! {
            () = bridge.serve(&mut requests) => None,
            reply = tokio::time::timeout(std::time::Duration::from_secs(5), last) => {
                Some(reply.expect("the last is answered at once").unwrap())
            }
        };

        let Some(CallbackHostResult::Ok(refused)) = refused else {
            panic!("no reply: {refused:?}");
        };
        assert!(refused.contains("\"exit_code\":1"), "{refused}");
        assert_eq!(caller.made().len(), 0);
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
