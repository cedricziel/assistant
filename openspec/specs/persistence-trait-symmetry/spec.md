# persistence-trait-symmetry Specification

## Purpose
TBD - created by archiving change workspace-test-coverage-floor. Update Purpose after archive.
## Requirements
### Requirement: persistence components are defined as traits

Persistence components SHALL be exposed as traits owned by `assistant-core` (or, when domain-specific, by the domain crate). Concrete backend implementations SHALL live in the implementing crate. Consumers SHALL depend on the trait, never on the concrete struct.

In-scope persistence components include the following stores currently exposed as concrete structs:

- `ConversationStore`
- `ConversationEventStore`
- `CommandEventStore`
- `AttachmentStore`
- `AudioStore`
- `AgentStore`
- `MemoryChunkStore`
- `PersonaStore`
- `PersonaSkillAccess`
- `PushSubscriptionStore`
- `RefinementStore`
- `ScheduledTasksStore`
- `SlackThreadStore`
- `WebhookStore`
- `WorkflowStore`
- `SkillRegistry` (read-side; `SkillCatalog` trait already proposed in `orchestration-trait-seams`)

#### Scenario: trait extraction for ConversationStore

- **WHEN** `assistant-core` is inspected
- **THEN** a `pub trait ConversationStore: Send + Sync` exists defining the methods consumers use (`create`, `get`, `list`, `update_title`, `mark_locked`, etc.)
- **AND** `crates/storage/src/conversations.rs` provides `pub struct SqliteConversationStore` implementing the trait
- **AND** consumers in `assistant-runtime`, `assistant-web-ui`, and `assistant-interfaces` accept `Arc<dyn ConversationStore>`, not the concrete struct

#### Scenario: consumer signature uses the trait

- **WHEN** a public function or struct field in any crate above `assistant-storage` holds a reference to a persistence component
- **THEN** the type is `Arc<dyn StoreTrait>` (or `&dyn StoreTrait`), never `Arc<SqliteConcreteStore>`

### Requirement: in-memory implementations exist where tests use them

A persistence trait SHALL have an in-memory implementation only while a test outside its own contract suite uses it. It lives in the same crate as the SQLite implementation, typically in the same file. The in-memory implementations SHALL be plain `pub` types, NOT gated behind `#[cfg(test)]` or a Cargo feature. Tests for stores without one use `StorageLayer::new_in_memory()`.

The in-memory implementation SHALL:

- honor the trait contract for all non-exempt scenarios (see "Documented exemptions" below)
- enforce obvious referential cascades in code (e.g., deleting a conversation deletes its messages)
- preserve atomicity guarantees the trait requires (via internal `Mutex` / `RwLock`)
- avoid disk I/O entirely (no `tempfile`, no `std::fs`)
- live next to the SQLite implementation: `crates/storage/src/conversations.rs` holds both `SqliteConversationStore` and `InMemoryConversationStore`

#### Scenario: InMemoryConversationStore satisfies the contract

- **WHEN** a test constructs `assistant_storage::InMemoryConversationStore::new()`
- **THEN** the value implements `assistant_core::ConversationStore`
- **AND** all `ConversationStore` contract test scenarios pass against it

#### Scenario: in-memory impl ships ungated

- **WHEN** `crates/storage/Cargo.toml` is inspected
- **THEN** there is no `[features] test-support = []` entry covering the in-memory impls
- **AND** consumers MAY import `InMemoryConversationStore` from `assistant_storage` directly without enabling any feature

#### Scenario: upstream consumer test uses the in-memory impl

- **WHEN** a `crates/runtime` or `crates/web-ui` unit test needs persistence
- **THEN** it MAY use `Arc::new(InMemoryConversationStore::new())` instead of booting `StorageLayer::new_in_memory()`
- **AND** the test does not depend on SQLite migrations being current

### Requirement: workspace lint forbids test-only impls in production code

A `tests/workspace_test_impls_in_prod.rs` integration test SHALL fail compilation when test-only implementations (types named `InMemory*Store`, `InMemoryMessageBus`, `InMemorySkillCatalog`, `ScriptedLlmProvider`, `StubOrchestrationEngine`, `StubToolDispatcher`) are constructed in non-test production code paths.

Exempt paths:

- the defining module itself (the file containing the type's `impl` block)
- `#[cfg(test)]` modules anywhere in the workspace
- files under any `tests/` directory
- the `assistant-test-support` crate
- top-level production fallback constructions documented in module-level docs (e.g., `InMemoryConversationBroadcaster` used when no external broadcaster is configured)

#### Scenario: lint catches accidental production use

- **WHEN** a contributor adds `let store = InMemoryConversationStore::new();` to a production `fn main()` or to a non-test method on a production struct
- **THEN** `cargo test -p assistant tests::workspace_test_impls_in_prod` fails with a message naming the file and line

### Requirement: `assistant-test-support` crate hosts shared helpers

A workspace crate `assistant-test-support` SHALL host test helpers that no single production crate can own, such as `ScriptedCodeSandbox`. It SHALL appear only in `[dev-dependencies]`. In-memory impls and fakes do NOT live in this crate — they live next to their trait implementations in the owning crates, and tests import them from there.

The crate's `Cargo.toml` SHALL declare panic-free lint policy at the workspace baseline (`warn`), not `deny` — `.unwrap()` is ergonomic in test helpers.

#### Scenario: production binary excludes test-support

- **WHEN** `cargo build --release -p assistant-cli` is run
- **THEN** `assistant-test-support` does not appear in the resulting binary's dependency closure

### Requirement: contract tests run every implementation of a trait

For every persistence trait covered by this spec, a contract test SHALL exist under `crates/storage/tests/contract/<trait_name>.rs` that runs the same test script against every implementation of the trait (SQLite-backed, and in-memory where one exists). The contract test SHALL be parameterized so that adding a new implementation requires only registering it in the matrix.

#### Scenario: contract test matrix runs both impls

- **WHEN** `cargo test -p assistant-storage --test contract` is run
- **THEN** each contract scenario executes against `SqliteConversationStore` and `InMemoryConversationStore`
- **AND** any divergence in observable behavior (return values, error variants, ordering) fails the test

#### Scenario: new impl joins the matrix

- **WHEN** a contributor adds a third implementation of `ConversationStore`
- **THEN** registering it in the contract test matrix is the only edit needed; no contract scenario is duplicated

### Requirement: documented exemptions

Some persistence concerns SHALL be exempt from the in-memory-variant requirement because they are SQLite-specific by nature:

- `crates/storage/src/migration.rs` — schema migration logic.
- `crates/storage/src/pool_factory.rs` — SQLite connection pool factory.
- `OrgStorageLayer` SQLite-coupled bootstrap methods (e.g., schema initialization).
- FTS-specific query paths on `MemoryChunkStore` — the trait's `search_fts` method's _ranking_ behavior is SQLite-specific. The in-memory impl SHALL provide a naive substring scan that satisfies the trait contract but is not expected to match SQLite's BM25 ranking.

Each exemption SHALL be documented in module-level docs of the exempt code and noted in the contract test as a `// EXEMPT: ...` annotation.

#### Scenario: contract test annotates an exemption

- **WHEN** a contract test scenario does not apply to the in-memory impl
- **THEN** the scenario is annotated `// EXEMPT: <reason>` and the in-memory impl is skipped for that scenario only — not the entire trait

### Requirement: naming conventions distinguish impl roles

Implementation names SHALL follow these conventions:

- `Sqlite<TraitName>` — SQLite-backed production impl.
- `InMemory<TraitName>` — in-memory impl. Applies whether the impl is test-only or also serves as a production fallback. Disambiguation comes from module docs, not naming.
- `Scripted<TraitName>` — for non-persistence traits where the in-memory variant is driven by a pre-loaded queue (e.g., `ScriptedLlmProvider`).
- `Stub<TraitName>` — for trait facades where there is no plausible production semantic, only a test-only stand-in (e.g., `StubOrchestrationEngine`, `StubToolDispatcher`).
- `Fake<TraitName>` — reserved for cases where neither "InMemory", "Scripted", nor "Stub" fits, used sparingly. `FakeClock` falls in this category by convention.

#### Scenario: ScriptedLlmProvider naming

- **WHEN** `crates/llm-provider/src/scripted.rs` is inspected
- **THEN** it defines `pub struct ScriptedLlmProvider` with a queue-driven `chat` and `chat_stream` impl
- **AND** the type is not named `FakeLlmProvider` — it is a legitimate `LlmProvider` impl with real use cases (demo mode, offline mode, contract tests)

#### Scenario: StubOrchestrationEngine naming

- **WHEN** `crates/runtime/src/orchestrator/stub.rs` is inspected
- **THEN** it defines `pub struct StubOrchestrationEngine` whose `submit_turn` returns canned `TurnResult` values and records inputs
- **AND** the naming signals "test-only stand-in", distinct from a real orchestrator
