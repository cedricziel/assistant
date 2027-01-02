//! The [`NestedToolCaller`] of one outer tool call.
//!
//! It passes every call through the turn's permission gate with the turn's own
//! context and tools. It stops, calls in flight included, when the outer call
//! ends or whatever runs that call is cancelled.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use async_trait::async_trait;
use serde_json::{Map, Value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use assistant_core::mcp_app::McpApp;
use assistant_core::nested_tools::{NestedTool, NestedToolCaller, NestedToolError, code_names};
use assistant_core::types::conversation::ExecutionContext;
use assistant_core::{ToolHandler, ToolSpec};
use assistant_tool_executor::{ToolExecutor, ToolOverlay};

use super::{OrchestratorEvent, ToolGate, value_to_params_map};
use crate::interaction::ToolCallScope;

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
    /// The tools the turn offers its model. Code gets no others.
    pub offered: Arc<HashSet<String>>,
    pub max_calls: usize,
}

pub(crate) struct TurnToolCaller {
    turn: NestedTurn,
    calls: AtomicUsize,
    ended: CancellationToken,
    /// Code name to tool name, built on first use: most tools call nothing.
    names: OnceLock<BTreeMap<String, String>>,
}

/// The names in `specs`, as [`NestedTurn::offered`] wants them.
pub(crate) fn offered_names<'a>(
    specs: impl IntoIterator<Item = &'a ToolSpec>,
) -> Arc<HashSet<String>> {
    Arc::new(specs.into_iter().map(|spec| spec.name.clone()).collect())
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
        }))
    }

    pub(crate) fn caller(&self) -> Arc<dyn NestedToolCaller> {
        self.0.clone()
    }
}

impl Drop for CallerLease {
    fn drop(&mut self) {
        self.0.ended.cancel();
        self.0.sink().take();
    }
}

fn ended() -> NestedToolError {
    NestedToolError::Denied("the tool call that allowed this call has ended".to_owned())
}

impl TurnToolCaller {
    fn sink(&self) -> std::sync::MutexGuard<'_, Option<mpsc::Sender<OrchestratorEvent>>> {
        self.turn
            .event_sink
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The handler `name` runs now, if code may call it. A handler can be
    /// replaced while the turn runs.
    fn callable(&self, name: &str) -> Option<Arc<dyn ToolHandler>> {
        self.turn
            .executor
            .resolve(&self.turn.overlay, name)
            .filter(|h| h.callable_from_code())
    }

    fn names(&self) -> &BTreeMap<String, String> {
        self.names.get_or_init(|| {
            let NestedTurn {
                executor,
                overlay,
                ctx,
                offered,
                ..
            } = &self.turn;
            let mut handlers = executor.list_tools();
            handlers.extend(overlay.handlers().cloned());
            let callable: Vec<String> = handlers
                .iter()
                // A registered tool shadows a turn's tool of the same name.
                .filter_map(|h| self.callable(h.name()))
                .filter(|h| !CODE_RUNNERS.contains(&h.name()) && offered.contains(h.name()))
                .filter(|h| {
                    ctx.allowed_tools
                        .as_ref()
                        .is_none_or(|allowed| allowed.iter().any(|a| a == h.name()))
                })
                .map(|h| h.name().to_owned())
                .collect();
            code_names(callable.iter().map(String::as_str))
                .into_iter()
                .map(|(code_name, name)| (code_name, name.to_owned()))
                .collect()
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

        let params = Value::Object(params);
        let event_sink = self.sink().clone();
        turn.gate
            .authorize(
                name,
                &params,
                &turn.ctx,
                handler.requires_confirmation(),
                turn.task_context.as_deref(),
                event_sink.as_ref(),
                turn.tool_call_id.as_deref(),
            )
            .await
            .map_err(NestedToolError::Denied)?;
        // An approval can take long enough for the outer call to end, or for
        // the tool to be replaced.
        if self.ended.is_cancelled() {
            return Err(ended());
        }
        self.callable(name).ok_or_else(unknown)?;

        // A scope of its own, so that the tool gets no caller.
        let scope = ToolCallScope {
            event_sink,
            tool_call_id: turn.tool_call_id.clone(),
            nested_tools: None,
        };
        let mut output = scope
            .scope(turn.executor.execute_with(
                &turn.overlay,
                name,
                value_to_params_map(&params),
                &turn.ctx,
            ))
            .await
            .map_err(|e| NestedToolError::Failed(e.to_string()))?;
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
