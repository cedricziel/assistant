//! The [`NestedToolCaller`] of one outer tool call.
//!
//! It passes every call through the turn's permission gate with the turn's own
//! context and tools, and puts one call at a time to a person. It stops, calls
//! in flight and prompts included, when the outer call
//! ends or whatever runs that call is cancelled. Each call leaves the metrics
//! and span of a direct call, and a record without its arguments or result.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use opentelemetry::trace::{FutureExt as _, TraceContextExt as _};
use opentelemetry::{Context as OtelContext, KeyValue};
use serde_json::{Map, Value, json};
use tokio::sync::{SemaphorePermit, mpsc, watch};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;

use assistant_core::mcp_app::McpApp;
use assistant_core::nested_tools::{
    ApprovalWait, ApprovalWaits, NestedCall, NestedSession, NestedSummary, NestedTool,
    NestedToolCaller, NestedToolError, code_names,
};
use assistant_core::permission::{PermissionRequest, Resolution};
use assistant_core::types::conversation::ExecutionContext;
use assistant_core::{Attachment, ToolHandler, ToolSpec};
use assistant_tool_executor::{ToolExecutor, ToolOverlay};

use super::{OrchestratorEvent, ToolGate, value_to_params_map};
use crate::interaction::ToolCallScope;
use crate::metrics::MetricsRecorder;

/// Never callable, whatever they opt in to: code that can start code has no
/// bound on its calls.
const CODE_RUNNERS: [&str; 2] = ["run-code", "run-shell"];

/// What a nested call takes over from the turn and its outer tool call.
pub(crate) struct NestedTurn {
    pub gate: Arc<ToolGate>,
    pub executor: Arc<ToolExecutor>,
    pub overlay: ToolOverlay,
    pub ctx: ExecutionContext,
    pub task_context: Option<String>,
    /// Taken when the outer call ends, so that a kept caller does not hold the
    /// turn's event stream open.
    pub event_sink: Mutex<Option<mpsc::Sender<OrchestratorEvent>>>,
    pub tool_call_id: Option<String>,
    pub scripts: Arc<TurnScripts>,
    pub max_calls: usize,
    pub metrics: MetricsRecorder,
    /// The persona tool metrics are recorded for.
    pub metrics_agent_id: String,
    /// The outer tool call's span, which nested spans go under.
    pub span_cx: OtelContext,
    /// Keeps logs of a call made from another task with the turn's. Taken
    /// like the event sink, so that the span can close.
    pub log_span: Mutex<tracing::Span>,
}

pub(crate) struct TurnToolCaller {
    turn: NestedTurn,
    calls: AtomicUsize,
    ended: CancellationToken,
    /// Code name to tool name, built on first use: most tools call nothing.
    names: OnceLock<BTreeMap<String, String>>,
    report: Mutex<NestedReport>,
    waits: ApprovalWaits,
    /// Taken to run a tool, after any approval: one answer can settle many.
    running: tokio::sync::Semaphore,
}

/// What the nested calls of one outer call leave for its result.
#[derive(Default)]
pub(crate) struct NestedReport {
    pub calls: Vec<CallRecord>,
    pub attachments: Vec<Attachment>,
    attachment_bytes: u64,
    dropped_attachments: usize,
}

const CANCELLED: &str = "cancelled";
/// Tools one caller runs at once. Calls waiting for a person do not count.
const MAX_RUNNING_TOOLS: usize = 8;

/// After this many refusals nothing more is asked in the same turn.
const MAX_REFUSALS: usize = 3;

/// What the code run by a turn's tool calls shares, across those calls.
pub(crate) struct TurnScripts {
    /// The tools the turn offers its model, and those a provider hosts in
    /// their place. Code gets no others.
    pub(crate) offered: HashSet<String>,
    /// Held while a call is put to a person, so that they get one at a time.
    prompt: Arc<tokio::sync::Mutex<()>>,
    asked: Mutex<Asked>,
}

impl TurnScripts {
    /// For a turn with these registry tools. Do not leave out the ones the
    /// provider hosts: the model gets the hosted version instead, which a
    /// script cannot use.
    pub(crate) fn new<'a>(
        specs: impl IntoIterator<Item = &'a ToolSpec>,
        rich_client: bool,
    ) -> Arc<Self> {
        let offered = specs
            .into_iter()
            .filter(|spec| rich_client || !spec.requires_rich_client)
            .map(|spec| spec.name.clone())
            .collect();
        Arc::new(Self {
            offered,
            prompt: Arc::default(),
            asked: Mutex::default(),
        })
    }
}

/// What a person was asked for a turn's code.
#[derive(Default)]
struct Asked {
    /// The calls they refused, by tool and arguments.
    refused: Vec<(String, Value)>,
    /// The question put to them and not yet answered. Cancelled, its call was
    /// given up: it may still be on screen, or the next one would take its
    /// place under their hand.
    open: Option<CancellationToken>,
}

impl Asked {
    /// Why a call that needs a person is refused without asking them. Code
    /// that retries, or gives up and asks again, must not prompt for ever.
    fn why_not(&self, name: &str, params: &Value) -> Option<String> {
        if self
            .open
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            return Some(format!(
                "The code gave up a question before it was answered, so nothing more is asked \
                 in this turn; '{name}' was not run."
            ));
        }
        if self.refused.len() >= MAX_REFUSALS {
            return Some(format!(
                "{MAX_REFUSALS} calls of this turn were refused, so '{name}' was not asked about."
            ));
        }
        let same = |(tool, args): &(String, Value)| tool == name && args == params;
        self.refused.iter().any(same).then(|| {
            format!("This call of '{name}' was already refused in this turn, so it was not asked about again.")
        })
    }
}

/// A nested call's tool while it runs. Dropped before
/// [`finish`](Self::finish), the call was cancelled: its record and the metric
/// still get the time it ran.
struct RunningTool<'a> {
    caller: &'a TurnToolCaller,
    index: usize,
    name: &'a str,
    since: Instant,
    finished: bool,
}

impl<'a> RunningTool<'a> {
    fn start(caller: &'a TurnToolCaller, index: usize, name: &'a str) -> Self {
        let since = Instant::now();
        caller.record(index, |call| call.running_since = Some(since));
        Self {
            caller,
            index,
            name,
            since,
            finished: false,
        }
    }

    /// The tool returned: count it, and say how long it took.
    fn finish(mut self) -> Duration {
        self.finished = true;
        let elapsed = self.since.elapsed();
        let turn = &self.caller.turn;
        turn.metrics
            .record_tool_call(&turn.metrics_agent_id, self.name, elapsed);
        elapsed
    }
}

impl Drop for RunningTool<'_> {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        let elapsed = self.since.elapsed();
        self.caller.record(self.index, |call| {
            call.duration = elapsed;
            call.running_since = None;
        });
        let turn = &self.caller.turn;
        turn.metrics
            .record_cancelled_tool_call(&turn.metrics_agent_id, self.name, elapsed);
    }
}

/// Most bytes of attachments one run keeps from its nested calls: as much as
/// one upload.
const ATTACHMENT_LIMIT: u64 = assistant_core::MAX_ATTACHMENT_SIZE;

/// How much of a nested call's observation is held until the outer call
/// returns. The script gets all of it.
const OBSERVATION_LIMIT: usize = 16 * 1024;

fn held_observation(observation: &str) -> String {
    if observation.len() <= OBSERVATION_LIMIT {
        return observation.to_owned();
    }
    let cut = observation.floor_char_boundary(OBSERVATION_LIMIT);
    format!("{} (cut)", &observation[..cut])
}

/// One nested call. Clients see its tool, status and duration only.
pub(crate) struct CallRecord {
    pub tool: String,
    /// `ok`, `error`, `denied`, or `cancelled` until the call says otherwise.
    pub status: &'static str,
    /// How long the tool ran.
    pub duration: Duration,
    /// What a direct call would have observed, for the skill log and webhooks,
    /// cut to [`OBSERVATION_LIMIT`].
    pub observation: String,
    /// Set while the tool runs.
    running_since: Option<Instant>,
}

impl NestedReport {
    /// Take the files of one call, leaving out each that no longer fits
    /// [`ATTACHMENT_LIMIT`].
    fn keep(&mut self, attachments: Vec<Attachment>) {
        for file in attachments {
            // The names count too, or empty files would be free.
            let size = (file.data.len() + file.filename.len() + file.mime_type.len()) as u64;
            if self.attachment_bytes + size > ATTACHMENT_LIMIT {
                self.dropped_attachments += 1;
                continue;
            }
            self.attachment_bytes += size;
            self.attachments.push(file);
        }
    }

    /// What the outer call's result says about the files left out.
    pub(crate) fn notice(&self) -> Option<String> {
        let dropped = match self.dropped_attachments {
            0 => return None,
            1 => "1 file from nested calls was".to_owned(),
            n => format!("{n} files from nested calls were"),
        };
        let limit = ATTACHMENT_LIMIT / (1024 * 1024);
        Some(format!(
            "[{dropped} not kept: a run keeps at most {limit} MB of them.]"
        ))
    }

    /// `data` with the calls as `nested_calls`, leaving out those that would
    /// take it over `data_limit` bytes and counting them in
    /// `nested_calls_omitted`. Data that is not an object has no place for
    /// them.
    pub(crate) fn record_in(&self, data: Option<Value>, data_limit: usize) -> Option<Value> {
        if self.calls.is_empty() {
            return data;
        }
        let mut data = match data {
            None => Map::new(),
            Some(Value::Object(data)) => data,
            other => return other,
        };
        // The tool's own data, plus room for the two keys and the count.
        let mut size = Value::Object(data.clone()).to_string().len() + 100;
        let listed: Vec<Value> = self
            .calls
            .iter()
            .map(|call| {
                json!({
                    "tool": call.tool,
                    "status": call.status,
                    "duration_ms": call.duration.as_millis() as u64,
                })
            })
            .take_while(|call| {
                size += call.to_string().len() + 1;
                size <= data_limit
            })
            .collect();
        let omitted = self.calls.len() - listed.len();
        if omitted > 0 {
            data.insert("nested_calls_omitted".into(), json!(omitted));
        }
        data.insert("nested_calls".into(), Value::Array(listed));
        Some(Value::Object(data))
    }
}

/// A nested call's span. Dropped before [`end`](Self::end), the call was
/// cancelled.
struct CallSpan(Option<OtelContext>);

impl CallSpan {
    fn end(&mut self, status: &'static str, duration: Option<Duration>) {
        let Some(cx) = self.0.take() else {
            return;
        };
        let span = cx.span();
        span.set_attribute(KeyValue::new("tool_status", status));
        if let Some(duration) = duration {
            span.set_attribute(KeyValue::new("duration_ms", duration.as_millis() as i64));
        }
        span.end();
    }
}

impl Drop for CallSpan {
    fn drop(&mut self) {
        self.end(CANCELLED, None);
    }
}

fn callable(
    executor: &ToolExecutor,
    overlay: &ToolOverlay,
    name: &str,
) -> Option<Arc<dyn ToolHandler>> {
    executor
        .resolve(overlay, name)
        .filter(|h| h.callable_from_code())
}

/// The tools a turn's code may call, as tool names by code name: those that
/// opted in, that the turn offers its model and that it allows.
pub(crate) fn callable_names(
    executor: &ToolExecutor,
    overlay: &ToolOverlay,
    allowed_tools: Option<&[String]>,
    offered: &HashSet<String>,
) -> BTreeMap<String, String> {
    let mut handlers = executor.list_tools();
    handlers.extend(overlay.handlers().cloned());
    let names: Vec<String> = handlers
        .iter()
        // A registered tool shadows a turn's tool of the same name.
        .filter_map(|h| callable(executor, overlay, h.name()))
        .filter(|h| !CODE_RUNNERS.contains(&h.name()) && offered.contains(h.name()))
        .filter(|h| allowed_tools.is_none_or(|allowed| allowed.iter().any(|a| a == h.name())))
        .map(|h| h.name().to_owned())
        .collect();
    code_names(names.iter().map(String::as_str))
        .into_iter()
        .map(|(code_name, name)| (code_name, name.to_owned()))
        .collect()
}

/// Holds the caller open while the outer call runs. Dropping it, also when the
/// turn is cancelled, ends the calls in flight and refuses later ones.
pub(crate) struct CallerLease(Arc<TurnToolCaller>);

impl CallerLease {
    /// `ended` also closes the caller when something else cancels it.
    pub(crate) fn new(turn: NestedTurn, ended: CancellationToken) -> Self {
        Self(Arc::new(TurnToolCaller {
            turn,
            calls: AtomicUsize::new(0),
            ended,
            names: OnceLock::new(),
            report: Mutex::default(),
            waits: ApprovalWaits::default(),
            running: tokio::sync::Semaphore::new(MAX_RUNNING_TOOLS),
        }))
    }

    /// Close the caller and take what its calls left.
    pub(crate) fn finish(self) -> NestedReport {
        self.0.close();
        let mut report = std::mem::take(&mut *self.0.report());
        for call in &mut report.calls {
            // Still running: cancelled here, its task not yet run again.
            if let Some(since) = call.running_since.take() {
                call.duration = since.elapsed();
            }
        }
        report
    }

    pub(crate) fn caller(&self) -> Arc<dyn NestedToolCaller> {
        self.0.clone()
    }
}

impl NestedSession for CallerLease {
    fn caller(&self) -> Arc<dyn NestedToolCaller> {
        CallerLease::caller(self)
    }

    fn finish(self: Box<Self>) -> NestedSummary {
        let report = CallerLease::finish(*self);
        NestedSummary {
            discarded_files: report.attachments.len() + report.dropped_attachments,
            calls: report
                .calls
                .into_iter()
                .map(|call| NestedCall {
                    tool: call.tool,
                    status: call.status,
                    duration: call.duration,
                })
                .collect(),
        }
    }
}

impl Drop for CallerLease {
    fn drop(&mut self) {
        self.0.close();
    }
}

fn ended() -> NestedToolError {
    NestedToolError::Denied("the tool call that allowed this call has ended".to_owned())
}

/// Lock `mutex`, whose data stays usable after a panic elsewhere.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A call counted as waiting for a person, until the first clone of this is
/// dropped.
#[derive(Clone)]
struct Waiting(Arc<Mutex<Option<ApprovalWait>>>);

impl Drop for Waiting {
    fn drop(&mut self) {
        locked(&self.0).take();
    }
}

impl TurnToolCaller {
    /// Refuse and drop calls, and let go of what the turn lent.
    fn close(&self) {
        self.ended.cancel();
        locked(&self.turn.event_sink).take();
        *locked(&self.turn.log_span) = tracing::Span::none();
    }

    fn report(&self) -> MutexGuard<'_, NestedReport> {
        locked(&self.report)
    }

    /// Record a call that starts now, and return its index.
    fn record_start(&self, tool: &str) -> usize {
        let calls = &mut self.report().calls;
        calls.push(CallRecord {
            tool: tool.to_owned(),
            status: CANCELLED,
            duration: Duration::ZERO,
            observation: String::new(),
            running_since: None,
        });
        calls.len() - 1
    }

    /// Change the record at `index`, unless the report has been taken.
    fn record(&self, index: usize, change: impl FnOnce(&mut CallRecord)) {
        if let Some(call) = self.report().calls.get_mut(index) {
            change(call);
        }
    }

    /// The handler `name` runs now, if code may call it. A handler can be
    /// replaced while the turn runs.
    fn callable(&self, name: &str) -> Option<Arc<dyn ToolHandler>> {
        callable(&self.turn.executor, &self.turn.overlay, name)
    }

    fn names(&self) -> &BTreeMap<String, String> {
        self.names.get_or_init(|| {
            let turn = &self.turn;
            callable_names(
                &turn.executor,
                &turn.overlay,
                turn.ctx.allowed_tools.as_deref(),
                &turn.scripts.offered,
            )
        })
    }

    async fn gated_call(
        &self,
        code_name: &str,
        params: Map<String, Value>,
    ) -> Result<Value, NestedToolError> {
        let unknown = || NestedToolError::Unknown(code_name.to_owned());
        let name = self.names().get(code_name).ok_or_else(unknown)?;
        let handler = self.callable(name).ok_or_else(unknown)?;
        let turn = &self.turn;
        if self.calls.fetch_add(1, Ordering::SeqCst) >= turn.max_calls {
            return Err(NestedToolError::CallLimit(turn.max_calls));
        }

        let span = crate::otel_spans::start_bare_tool_span(
            turn.ctx.conversation_id,
            &turn.ctx.interface,
            name,
            &turn.span_cx,
        );
        let span_cx = turn.span_cx.with_span(span);
        let mut span = CallSpan(Some(span_cx.clone()));
        let index = self.record_start(name);
        let log_span = locked(&turn.log_span).clone();
        let (result, duration) = self
            .authorize_and_run(index, code_name, name, handler, Value::Object(params))
            .with_context(span_cx)
            .instrument(log_span)
            .await;

        let status = match &result {
            Ok(_) => "ok",
            Err(NestedToolError::Denied(_)) => "denied",
            Err(_) => "error",
        };
        span.end(status, Some(duration));
        self.record(index, |call| {
            call.status = status;
            call.duration = duration;
            call.running_since = None;
        });
        result
    }

    /// Authorise and run one call, and say how long the tool ran.
    async fn authorize_and_run(
        &self,
        index: usize,
        code_name: &str,
        name: &str,
        handler: Arc<dyn ToolHandler>,
        params: Value,
    ) -> (Result<Value, NestedToolError>, Duration) {
        let _place = match self.authorize(code_name, name, &handler, &params).await {
            Ok(place) => place,
            Err(refused) => return (Err(refused), Duration::ZERO),
        };
        let running = RunningTool::start(self, index, name);
        let result = self.run(index, name, &params).await;
        (result, running.finish())
    }

    async fn authorize(
        &self,
        code_name: &str,
        name: &str,
        handler: &Arc<dyn ToolHandler>,
        params: &Value,
    ) -> Result<Option<SemaphorePermit<'_>>, NestedToolError> {
        let turn = &self.turn;
        let request = PermissionRequest {
            tool_name: name,
            params,
            ctx: &turn.ctx,
            requires_confirmation: handler.requires_confirmation(),
            task_context: turn.task_context.as_deref(),
        };
        if let Some(open) = turn
            .gate
            .judge(&request)
            .await
            .map_err(NestedToolError::Denied)?
        {
            self.ask(&request, open).await?;
        }
        // Nothing closes the semaphore.
        let running = self.running.acquire().await.ok();
        // An approval, and the wait for a place, can take long enough for the
        // outer call to end, or for the tool to be replaced.
        if self.ended.is_cancelled() {
            return Err(ended());
        }
        if self.callable(name).is_none() {
            return Err(NestedToolError::Unknown(code_name.to_owned()));
        }
        Ok(running)
    }

    /// Put `request` to a person, after the calls that asked before it.
    ///
    /// Queueing and asking run on a task of their own, so that neither waits
    /// for this call to be polled. Giving up on the call, or its end,
    /// withdraws the question.
    async fn ask(
        &self,
        request: &PermissionRequest<'_>,
        open: Resolution,
    ) -> Result<(), NestedToolError> {
        let scripts = self.turn.scripts.clone();
        // Else it would queue behind a prompt that stays up, to be refused.
        let why_not = locked(&scripts.asked).why_not(request.tool_name, request.params);
        if let Some(reason) = why_not {
            return Err(NestedToolError::Denied(reason));
        }
        // The task that asks ends the wait, polled or not. A call given up
        // ends it too, without waiting for that task to run.
        let waiting = Waiting(Arc::new(Mutex::new(Some(self.waits.enter()))));
        let _given_up = waiting.clone();
        let withdrawn = self.ended.child_token();
        let _withdraw = withdrawn.clone().drop_guard();

        let gate = self.turn.gate.clone();
        let name = request.tool_name.to_owned();
        let params = request.params.clone();
        let ctx = request.ctx.clone();
        let requires_confirmation = request.requires_confirmation;
        let task_context = request.task_context.map(str::to_owned);
        let tool_call_id = self.turn.tool_call_id.clone();
        let event_sink = locked(&self.turn.event_sink).clone();
        let asked = async move {
            let waiting = waiting;
            let was_withdrawn = || format!("The request for '{name}' was withdrawn.");
            let _prompt = tokio::select! {
                biased;
                () = withdrawn.cancelled() => return Err(was_withdrawn()),
                held = scripts.prompt.clone().lock_owned() => held,
            };
            let request = PermissionRequest {
                tool_name: &name,
                params: &params,
                ctx: &ctx,
                requires_confirmation,
                task_context: task_context.as_deref(),
            };
            let Some(open) = gate.rejudge(&request, open).await? else {
                return Ok(());
            };
            {
                let mut asked = locked(&scripts.asked);
                // The calls queued before this one may have been refused, or
                // given up.
                if let Some(reason) = asked.why_not(&name, &params) {
                    return Err(reason);
                }
                // Given up before anyone saw it, which costs nothing.
                if withdrawn.is_cancelled() {
                    return Err(was_withdrawn());
                }
                asked.open = Some(withdrawn.clone());
            }
            let closed = CancellationToken::new();
            let answer = gate.ask(
                &request,
                &open,
                tool_call_id.as_deref(),
                event_sink.as_ref(),
                Some(&withdrawn),
                Some(&closed),
            );
            tokio::pin!(answer);
            let answered = tokio::select! {
                biased;
                answered = &mut answer => answered,
                // Only the event stream keeps this now: the call no longer
                // waits for a person. The prompt stays taken until the answer
                // is noted, and the next question could not be shown yet.
                () = closed.cancelled() => {
                    drop(waiting);
                    answer.await
                }
                // A terminal may keep its prompt up. Nothing waits for its
                // answer any more, but no second question goes up over it.
                () = withdrawn.cancelled() => {
                    drop(waiting);
                    answer.await
                }
            };
            let mut asked = locked(&scripts.asked);
            if !withdrawn.is_cancelled() {
                asked.open = None;
            }
            answered.map_err(|answer| {
                if answer.by_person {
                    asked.refused.push((name.clone(), params.clone()));
                }
                answer.reason
            })
        };
        tokio::spawn(asked.in_current_span().with_current_context())
            .await
            .map_err(|e| NestedToolError::Denied(format!("the approval request failed: {e}")))?
            .map_err(NestedToolError::Denied)
    }

    /// Run an authorised call.
    async fn run(
        &self,
        index: usize,
        name: &str,
        params: &Value,
    ) -> Result<Value, NestedToolError> {
        let turn = &self.turn;
        // A scope of its own, so that the tool gets no caller.
        let scope = ToolCallScope {
            event_sink: locked(&turn.event_sink).clone(),
            tool_call_id: turn.tool_call_id.clone(),
            nested_tools: None,
        };
        let mut output = scope
            .scope(turn.executor.execute_with(
                &turn.overlay,
                name,
                value_to_params_map(params),
                &turn.ctx,
            ))
            .await
            .map_err(|e| {
                turn.metrics
                    .record_error(&turn.metrics_agent_id, "tool_error", name);
                let error = e.to_string();
                self.record(index, |call| call.observation = held_observation(&error));
                NestedToolError::Failed(error)
            })?;
        self.report().keep(std::mem::take(&mut output.attachments));
        self.record(index, |call| {
            call.observation = held_observation(&output.content)
        });
        if !output.success {
            return Err(NestedToolError::Failed(output.content));
        }
        // The app is for the chat, not for the script.
        McpApp::take_from(&mut output.data);
        Ok(match output.data {
            Some(data @ Value::Object(_)) if name.starts_with("mcp__") => data,
            _ => Value::String(output.content),
        })
    }
}

#[async_trait]
impl NestedToolCaller for TurnToolCaller {
    fn tools(&self) -> Vec<NestedTool> {
        let specs = self.turn.executor.to_specs_with(&self.turn.overlay);
        self.names()
            .iter()
            .filter_map(|(code_name, name)| {
                let spec = specs.iter().find(|spec| &spec.name == name)?;
                Some(NestedTool {
                    code_name: code_name.clone(),
                    spec: spec.clone(),
                })
            })
            .collect()
    }

    fn approval_waits(&self) -> watch::Receiver<usize> {
        self.waits.subscribe()
    }

    async fn call(
        &self,
        code_name: &str,
        params: Map<String, Value>,
    ) -> Result<Value, NestedToolError> {
        tokio::select! {
            // Checked first at every poll: nothing advances once closed.
            biased;
            () = self.ended.cancelled() => Err(ended()),
            result = self.gated_call(code_name, params) => result,
        }
    }
}
