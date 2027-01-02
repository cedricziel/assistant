//! Test helpers for the `assistant` workspace that no other crate can own.
//!
//! Fakes live in their owning crates next to their production counterparts
//! (`InMemoryConversationStore`, `ScriptedLlmProvider`,
//! `StubOrchestrationEngine`, `FakeClock`); import them from there.
//!
//! ## Crate boundary rules
//!
//! - `assistant-test-support` MUST NOT appear in any crate's `[dependencies]`
//!   section. Only `[dev-dependencies]`. Enforced by
//!   `tests/workspace_test_support_lint.rs` at the repo root.
//! - Test-only types whose name starts with `InMemory`, `Scripted`, or `Stub`
//!   MUST NOT be constructed in non-test production code. Enforced by
//!   `tests/workspace_test_impls_in_prod.rs` at the repo root, with an explicit
//!   exempt list for documented production fallbacks
//!   (e.g. `InMemoryConversationBroadcaster`).

pub mod sandbox;

pub use sandbox::ScriptedCodeSandbox;
