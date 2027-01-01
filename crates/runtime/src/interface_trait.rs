//! `AssistantInterface` trait — decouples consumers from the concrete
//! [`Orchestrator`].
//!
//! Implement this trait in test modules via a `MockAssistantInterface` to unit-
//! test API handlers without a full orchestrator + SQLite + LLM stack.
//!
//! # Blanket implementation
//!
//! [`Orchestrator`] implements this trait, so `Arc<Orchestrator>` can be
//! coerced to `Arc<dyn AssistantInterface>` at construction sites.

use anyhow::Result;
use assistant_core::types::conversation::Interface;
use async_trait::async_trait;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::orchestrator::{Orchestrator, SubmitTurn, TurnResult};

/// Minimal interface required to drive a conversation turn.
///
/// Consumers (web-ui handlers, integration tests) depend on this trait rather
/// than the concrete [`Orchestrator`], enabling lightweight mock implementations.
#[async_trait]
pub trait AssistantInterface: Send + Sync {
    /// Submit a turn and wait for the assistant's reply.
    ///
    /// Set [`SubmitTurn::request_id`] to let the SSE `run_id` double as the
    /// orchestrator's request id, enabling external cancellation by `run_id`.
    async fn submit(&self, turn: SubmitTurn) -> Result<TurnResult>;

    /// Like [`submit`](Self::submit), forwarding the turn's
    /// [`OrchestratorEvent`](crate::orchestrator::OrchestratorEvent)s to
    /// `sink`. The sink is dropped by the time this returns, so its receiver
    /// closes when the turn ends.
    async fn submit_streaming(
        &self,
        turn: SubmitTurn,
        sink: mpsc::Sender<crate::orchestrator::OrchestratorEvent>,
    ) -> Result<TurnResult>;

    /// Cancel an in-flight turn by `request_id`. Returns whether a token was
    /// found and triggered.
    ///
    /// Default implementation is a no-op returning `false` — sufficient for
    /// mocks that don't exercise cancellation.
    async fn cancel_turn(&self, _request_id: Uuid) -> bool {
        false
    }

    /// Run the BOOT.md startup hook for the given conversation.
    ///
    /// Returns `Ok(true)` if a boot turn was executed, `Ok(false)` if skipped
    /// (no BOOT.md or the file is empty).
    async fn run_boot(&self, conversation_id: Uuid, interface: Interface) -> Result<bool>;
}

#[async_trait]
impl AssistantInterface for Orchestrator {
    async fn submit(&self, turn: SubmitTurn) -> Result<TurnResult> {
        self.submit(turn).await
    }

    async fn submit_streaming(
        &self,
        turn: SubmitTurn,
        sink: mpsc::Sender<crate::orchestrator::OrchestratorEvent>,
    ) -> Result<TurnResult> {
        self.submit_streaming(turn, sink).await
    }

    async fn cancel_turn(&self, request_id: Uuid) -> bool {
        matches!(
            self.cancel_turn(request_id).await,
            crate::orchestrator::CancelOutcome::Cancelled
        )
    }

    async fn run_boot(&self, conversation_id: Uuid, interface: Interface) -> Result<bool> {
        self.run_boot(conversation_id, interface).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Implements only the required trait methods, none of which the tests call.
    struct MinimalMock;

    #[async_trait]
    impl AssistantInterface for MinimalMock {
        async fn submit(&self, _turn: SubmitTurn) -> Result<TurnResult> {
            unimplemented!()
        }

        async fn submit_streaming(
            &self,
            _turn: SubmitTurn,
            _sink: mpsc::Sender<crate::orchestrator::OrchestratorEvent>,
        ) -> Result<TurnResult> {
            unimplemented!()
        }

        async fn run_boot(&self, _conversation_id: Uuid, _interface: Interface) -> Result<bool> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn default_cancel_turn_returns_false() {
        let iface: Arc<dyn AssistantInterface> = Arc::new(MinimalMock);
        let cancelled = iface.cancel_turn(Uuid::new_v4()).await;
        assert!(!cancelled);
    }
}
