//! The permission gate every tool call passes before it runs.

use std::sync::Arc;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use assistant_core::permission::{
    Outcome, PermissionPolicy, PermissionRequest, Resolution, suggest_rule,
};
use assistant_core::types::conversation::ExecutionContext;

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
        requires_confirmation: bool,
        task_context: Option<&str>,
        event_sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        tool_call_id: Option<&str>,
    ) -> Result<(), String> {
        let request = PermissionRequest {
            tool_name: name,
            params,
            ctx,
            requires_confirmation,
            task_context,
        };
        match self.judge(&request).await? {
            None => Ok(()),
            Some(open) => {
                self.ask(&request, &open, tool_call_id, event_sink, None)
                    .await
            }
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
            return Ok(Some(resolution));
        }
        resolution.refusal(request.tool_name).map_or(Ok(None), Err)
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
    /// `withdrawn` takes the question back when it is cancelled.
    pub(crate) async fn ask(
        &self,
        request: &PermissionRequest<'_>,
        open: &Resolution,
        tool_call_id: Option<&str>,
        event_sink: Option<&mpsc::Sender<OrchestratorEvent>>,
        withdrawn: Option<&CancellationToken>,
    ) -> Result<(), String> {
        let name = request.tool_name;
        let Some(cb) = &self.confirmation_callback else {
            return open.refusal(name).map_or(Ok(()), Err);
        };
        let suggested = open
            .offers_always
            .then(|| suggest_rule(name, request.params))
            .flatten()
            .map(|rule| rule.to_string());
        let answer = cb
            .confirm(ConfirmationRequest {
                tool_name: name,
                params: request.params,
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
            })
            .await;
        match answer {
            ConfirmationAnswer::AllowOnce | ConfirmationAnswer::AllowAlways => Ok(()),
            ConfirmationAnswer::RejectOnce
            | ConfirmationAnswer::RejectAlways
            | ConfirmationAnswer::Cancelled => Err(format!("User denied execution of '{name}'.")),
            ConfirmationAnswer::Expired => Err(format!(
                "The approval request for '{name}' expired before the user answered, so it was not run."
            )),
        }
    }
}
