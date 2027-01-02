//! Cross-implementation contract tests for persistence traits.
//!
//! Each trait's contract test under `contract/<trait>.rs` runs the same
//! scenarios against every implementation of the trait. Drift between
//! impls fails CI.

mod contract {
    pub mod agent_store;
    pub mod attachment_store;
    pub mod command_event_store;
    pub mod conversation_event_store;
    pub mod conversation_store;
    pub mod conversation_summary_store;
    pub mod integration_credential_store;
    pub mod integration_health_store;
    pub mod integration_store;
    pub mod integration_tool_store;
    pub mod interaction_store;
    pub mod message_feedback_store;
    pub mod message_timing_store;
    pub mod push_subscription_store;
    pub mod refinements_store;
    pub mod sandbox_run_store;
    pub mod scheduled_task_store;
    pub mod slack_active_thread_store;
    pub mod webhook_store;
}
