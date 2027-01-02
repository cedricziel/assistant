//! The permission gate every tool call passes before it runs.

use std::sync::Arc;

use serde_json::Value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use assistant_core::permission::{
    Outcome, PermissionPolicy, PermissionRequest, Resolution, suggest_rule,
};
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

/// Why [`ToolGate::ask`] did not let a call run.
pub(crate) struct Refused {
    /// The text the caller gets in place of a tool result.
    pub(crate) reason: String,
    /// The person said no, or let the question expire.
    pub(crate) by_person: bool,
}

/// A refusal nobody was asked for.
fn unasked(reason: String) -> Result<(), Refused> {
    Err(Refused {
        reason,
        by_person: false,
    })
}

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
        task_context: Option<&str>,
        event_sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        tool_call_id: Option<&str>,
    ) -> Result<(), String> {
        let tool = self.executor.resolve(&self.overlay, name);
        let request = PermissionRequest {
            tool_name: name,
            params,
            ctx,
            requires_confirmation: tool.as_ref().is_some_and(|t| t.requires_confirmation()),
            mcp: tool.as_ref().and_then(|t| t.mcp_policy()),
            task_context,
        };
        match self.judge(&request).await? {
            None => Ok(()),
            Some(open) => self
                .ask(&request, &open, tool_call_id, event_sink, None, None)
                .await
                .map_err(|refused| refused.reason),
        }
    }

    /// The first half of [`authorize`](Self::authorize): `Ok(None)` to run the
    /// call, `Ok(Some(_))` when a person has to decide it first.
    pub(crate) async fn judge(
        &self,
        request: &PermissionRequest<'_>,
    ) -> Result<Option<Resolution>, String> {
        let resolution = self.policy.evaluate(request).await;
        if resolution.outcome == Outcome::Ask
            && request.ctx.interactive
            && self.confirmation_callback.is_some()
        {
            // Before the call queues for its person: one that no approval
            // could show is never asked about.
            self.askable(request.tool_name, request.params)?;
            return Ok(Some(resolution));
        }
        resolution.refusal(request.tool_name).map_or(Ok(None), Err)
    }

    /// The declared parameters an approval of `name` is shown with, unless
    /// [`screen`](Self::screen) refuses to have it asked about.
    fn askable(&self, name: &str, params: &Value) -> Result<Option<Value>, String> {
        let schema = self
            .executor
            .resolve(&self.overlay, name)
            .map(|tool| tool.params_schema());
        if let Some(screen) = self.screen {
            screen(schema.as_ref().unwrap_or(&Value::Null), params)?;
        }
        Ok(schema)
    }

    /// [`judge`](Self::judge) again a call that had to wait before its person
    /// could be asked, as they may have saved a rule that settles it.
    pub(crate) async fn rejudge(
        &self,
        request: &PermissionRequest<'_>,
        open: Resolution,
    ) -> Result<Option<Resolution>, String> {
        match self.policy.recheck(request).await {
            Some(settled) => settled.refusal(request.tool_name).map_or(Ok(None), Err),
            None => Ok(Some(open)),
        }
    }

    /// Put a call that [`judge`](Self::judge) left open to a person.
    /// `withdrawn` takes the question back when it is cancelled; `closed` is
    /// cancelled once the question has closed.
    pub(crate) async fn ask(
        &self,
        request: &PermissionRequest<'_>,
        open: &Resolution,
        tool_call_id: Option<&str>,
        event_sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        withdrawn: Option<&CancellationToken>,
        closed: Option<&CancellationToken>,
    ) -> Result<(), Refused> {
        let name = request.tool_name;
        let Some(cb) = &self.confirmation_callback else {
            return open.refusal(name).map_or(Ok(()), unasked);
        };
        let suggested = open
            .offers_always
            .then(|| suggest_rule(name, request.params))
            .flatten()
            .map(|rule| rule.to_string());
        // Screened again: the tool can have been replaced while the call
        // queued.
        let schema = match self.askable(name, request.params) {
            Ok(schema) => schema,
            Err(reason) => return unasked(reason),
        };
        let answer = cb
            .confirm(ConfirmationRequest {
                tool_name: name,
                params: request.params,
                params_schema: schema.as_ref(),
                ctx: request.ctx,
                tool_call_id,
                reason: &open.decision.reason,
                options: if suggested.is_some() {
                    ApprovalOptions::with_always()
                } else {
                    ApprovalOptions::once_only()
                },
                suggested_rule: suggested.as_deref(),
                event_sink,
                withdrawn,
                closed,
            })
            .await;
        match answer {
            ConfirmationAnswer::AllowOnce | ConfirmationAnswer::AllowAlways => Ok(()),
            ConfirmationAnswer::RejectOnce | ConfirmationAnswer::RejectAlways => Err(Refused {
                reason: format!("User denied execution of '{name}'."),
                by_person: true,
            }),
            ConfirmationAnswer::Cancelled => unasked(format!("User denied execution of '{name}'.")),
            ConfirmationAnswer::Expired => Err(Refused {
                reason: format!(
                    "The approval request for '{name}' expired before the user answered, so it was not run."
                ),
                by_person: true,
            }),
        }
    }
}
