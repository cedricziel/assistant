//! Typed chunks emitted during LLM streaming.
//!
//! [`StreamChunk`] replaces the raw `String` token sink, allowing providers
//! to distinguish between text output and internal reasoning tokens.

/// A typed chunk emitted during LLM streaming.
///
/// Providers send these through an `mpsc::Sender<StreamChunk>` so that
/// downstream consumers (orchestrator, web UI) can differentiate between
/// final-answer text and internal reasoning without guessing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamChunk {
    /// Incremental text token (part of the final answer visible to the user).
    Text(String),
    /// Incremental thinking/reasoning token (internal chain-of-thought).
    Thinking(String),
}
