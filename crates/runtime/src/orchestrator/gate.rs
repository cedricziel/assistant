//! The permission gate every tool call passes before it runs.

use std::sync::Arc;

use serde_json::Value;
use tokio::sync::mpsc;

use assistant_core::permission::{Outcome, PermissionPolicy, PermissionRequest, suggest_rule};
use assistant_core::types::conversation::ExecutionContext;
use assistant_tool_executor::{ToolExecutor, ToolOverlay};

use super::{
    ApprovalOptions, ConfirmationAnswer, ConfirmationCallback, ConfirmationRequest,
    OrchestratorEvent,
};

/// The policy and the way to ask a human. Owned, so that calls made from a
/// running tool pass the same gate as the calls the LLM makes.
#[derive(Clone)]
pub(crate) struct ToolGate {
    pub(crate) policy: PermissionPolicy,
    pub(crate) confirmation_callback: Option<Arc<dyn ConfirmationCallback>>,
    /// Where a question looks up the parameters its tool declares.
    pub(crate) executor: Arc<ToolExecutor>,
    pub(crate) overlay: ToolOverlay,
    /// Refuses a call, given its tool's schema, instead of asking about it.
    pub(crate) screen: Option<Screen>,
}

pub(crate) type Screen = fn(schema: &Value, params: &Value) -> Result<(), String>;

impl ToolGate {
    /// Run the permission pipeline for one tool call.
    ///
    /// `Ok(())` means the call may execute. `Err(observation)` carries the
    /// text to return to the caller in place of a tool result. Undecided calls
    /// defer to the confirmation callback on interactive turns and are denied
    /// on every other turn.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn authorize(
        &self,
        name: &str,
        params: &serde_json::Value,
        ctx: &ExecutionContext,
        requires_confirmation: bool,
        task_context: Option<&str>,
        event_sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        tool_call_id: Option<&str>,
    ) -> Result<(), String> {
        let resolution = self
            .policy
            .evaluate(&PermissionRequest {
                tool_name: name,
                params,
                ctx,
                requires_confirmation,
                task_context,
            })
            .await;

        if resolution.outcome == Outcome::Ask
            && ctx.interactive
            && let Some(cb) = &self.confirmation_callback
        {
            let suggested = resolution
                .offers_always
                .then(|| suggest_rule(name, params))
                .flatten()
                .map(|rule| rule.to_string());
            let schema = self
                .executor
                .resolve(&self.overlay, name)
                .map(|tool| tool.params_schema());
            if let Some(screen) = self.screen {
                screen(schema.as_ref().unwrap_or(&Value::Null), params)?;
            }
            let answer = cb
                .confirm(ConfirmationRequest {
                    tool_name: name,
                    params,
                    params_schema: schema.as_ref(),
                    ctx,
                    tool_call_id,
                    reason: &resolution.decision.reason,
                    options: if suggested.is_some() {
                        ApprovalOptions::with_always()
                    } else {
                        ApprovalOptions::once_only()
                    },
                    suggested_rule: suggested.as_deref(),
                    event_sink,
                })
                .await;
            return match answer {
                ConfirmationAnswer::AllowOnce | ConfirmationAnswer::AllowAlways => Ok(()),
                ConfirmationAnswer::RejectOnce
                | ConfirmationAnswer::RejectAlways
                | ConfirmationAnswer::Cancelled => {
                    Err(format!("User denied execution of '{name}'."))
                }
                ConfirmationAnswer::Expired => Err(format!(
                    "The approval request for '{name}' expired before the user answered, so it was not run."
                )),
            };
        }
        resolution.refusal(name).map_or(Ok(()), Err)
    }
}
