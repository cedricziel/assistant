//! The [`NestedToolCaller`] of one outer tool call.
//!
//! It passes every call through the turn's permission gate with the turn's own
//! context and tools, and stops working when the outer call ends.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use serde_json::{Map, Value};
use tokio::sync::mpsc;

use assistant_core::mcp_app::McpApp;
use assistant_core::nested_tools::{NestedTool, NestedToolCaller, NestedToolError, code_names};
use assistant_core::types::conversation::ExecutionContext;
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
    pub event_sink: Option<mpsc::Sender<OrchestratorEvent>>,
    pub tool_call_id: Option<String>,
    pub max_calls: usize,
}

pub(crate) struct TurnToolCaller {
    turn: NestedTurn,
    calls: AtomicUsize,
    ended: AtomicBool,
    /// Code name to tool name, built on first use: most tools call nothing.
    names: OnceLock<BTreeMap<String, String>>,
}

/// Holds the caller open while the outer call runs. Dropping it, also when the
/// turn is cancelled, leaves any clone of the caller unable to call.
pub(crate) struct CallerLease(Arc<TurnToolCaller>);

impl CallerLease {
    pub(crate) fn new(turn: NestedTurn) -> Self {
        Self(Arc::new(TurnToolCaller {
            turn,
            calls: AtomicUsize::new(0),
            ended: AtomicBool::new(false),
            names: OnceLock::new(),
        }))
    }

    pub(crate) fn caller(&self) -> Arc<dyn NestedToolCaller> {
        self.0.clone()
    }
}

impl Drop for CallerLease {
    fn drop(&mut self) {
        self.0.ended.store(true, Ordering::SeqCst);
    }
}

impl TurnToolCaller {
    fn names(&self) -> &BTreeMap<String, String> {
        self.names.get_or_init(|| {
            let NestedTurn {
                executor,
                overlay,
                ctx,
                ..
            } = &self.turn;
            let mut handlers = executor.list_tools();
            handlers.extend(overlay.handlers().cloned());
            let callable: Vec<String> = handlers
                .iter()
                // A registered tool shadows a turn's tool of the same name.
                .filter_map(|h| executor.resolve(overlay, h.name()))
                .filter(|h| h.callable_from_code() && !CODE_RUNNERS.contains(&h.name()))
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

    fn check_open(&self) -> Result<(), NestedToolError> {
        if self.ended.load(Ordering::SeqCst) {
            return Err(NestedToolError::Denied(
                "the tool call that allowed this call has ended".to_owned(),
            ));
        }
        Ok(())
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
        self.check_open()?;
        let name = self
            .names()
            .get(code_name)
            .ok_or_else(|| NestedToolError::Unknown(code_name.to_owned()))?;
        let turn = &self.turn;
        if self.calls.fetch_add(1, Ordering::SeqCst) >= turn.max_calls {
            return Err(NestedToolError::CallLimit(turn.max_calls));
        }

        let params = Value::Object(params);
        let requires_confirmation = turn
            .executor
            .resolve(&turn.overlay, name)
            .is_some_and(|h| h.requires_confirmation());
        turn.gate
            .authorize(
                name,
                &params,
                &turn.ctx,
                requires_confirmation,
                turn.task_context.as_deref(),
                turn.event_sink.as_ref(),
                turn.tool_call_id.as_deref(),
            )
            .await
            .map_err(NestedToolError::Denied)?;
        // An approval can outlast the outer call.
        self.check_open()?;

        // A scope of its own, so that the tool gets no caller.
        let scope = ToolCallScope {
            event_sink: turn.event_sink.clone(),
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
