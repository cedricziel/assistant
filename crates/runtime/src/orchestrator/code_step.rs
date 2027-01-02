//! The [`NestedSession`] of a workflow code step.
//!
//! The step's code gets the caller a turn's code gets, over this space's gate
//! and tools, with no turn behind it: nobody to ask, no user and so no saved
//! rules or personal integrations, no decision model and no conversation.

use std::sync::{Arc, Mutex};

use opentelemetry::Context as OtelContext;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use assistant_core::identity::{OrgId, SpaceId};
use assistant_core::nested_tools::NestedSession;
use assistant_core::types::conversation::{ExecutionContext, Interface, TurnIdentity};

use super::Orchestrator;
use super::gate::ToolGate;
use super::nested::{CallerLease, NestedTurn, TurnScripts};

impl Orchestrator {
    /// The tools of one code step of workflow run `run_id`, which acts for
    /// the space `space_id` of `org_id` that this orchestrator runs.
    ///
    /// A call runs only when the organization's rules allow it.
    pub async fn code_step_session(
        &self,
        run_id: Uuid,
        org_id: OrgId,
        space_id: SpaceId,
    ) -> Box<dyn NestedSession> {
        let identity = TurnIdentity {
            org_id: Some(org_id),
            space_id: Some(space_id),
            ..TurnIdentity::default()
        };
        let overlay = self.turn_overlay(&identity, &Interface::Scheduler).await;
        let scripts = TurnScripts::new(&self.executor.to_specs_with(&overlay), false);
        let ctx = ExecutionContext {
            conversation_id: run_id,
            agent_id: self.agent_id.clone(),
            turn: 0,
            interface: Interface::Scheduler,
            interactive: false,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: identity.org_id,
            space_id: identity.space_id,
        };
        let gate = Arc::new(ToolGate {
            policy: self.gate.policy.rules_only(),
            confirmation_callback: None,
            executor: self.executor.clone(),
            overlay: overlay.clone(),
            screen: None,
        });
        let turn = NestedTurn {
            gate,
            executor: self.executor.clone(),
            overlay,
            ctx,
            task_context: None,
            event_sink: Mutex::new(None),
            tool_call_id: None,
            scripts,
            max_calls: self.code_max_tool_calls,
            metrics: self.metrics.clone(),
            metrics_agent_id: self.agent_id.clone(),
            span_cx: OtelContext::current(),
            log_span: Mutex::new(tracing::Span::current()),
        };
        Box::new(CallerLease::new(turn, CancellationToken::new()))
    }
}
