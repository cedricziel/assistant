# Proposal

## Why

Personas have no safe way to compute. `bash` runs as a host process with the server's environment and file access, so it needs approval, and turns that cannot prompt (scheduled, messenger, Subagent Process) are denied it by default. Multi-step tool work also costs one LLM round trip per call, with every intermediate result in the context.

## What Changes

Phases ship in priority order, each independently useful.

- **P0: Track stable Rust.** `rust-toolchain.toml` moves from `1.97.1` to `stable`. The sandbox engine needs 1.100 or newer.
- **P1: `run-code` tool.** Runs LLM-written Python in a resource-limited WebAssembly sandbox with no host access. Allowed by default on every turn type.
- **P2: Tools inside code.** Scripts call opted-in tools as `await tools.<name>(...)`. Each call passes the normal permission pipeline.
- **P3: Workspace files.** Scripts read named workspace files and write results back, under the same rules as the file tools.
- **P4: `run-shell` tool.** Runs shell pipelines in the same sandbox with a fixed set of commands.
- **P5: Workflow `code` step.** Transforms data between workflow steps without an LLM turn.
- **P6: Network and secrets.** Organizations can open specific hosts. Scripts see placeholders instead of secrets.
- **P7: Resume.** A corrected script can reuse the tool calls a failed run already completed.
- **P8: Skill scripts.** A `run-skill-script` tool runs Python scripts bundled with skills.

The `hello-wasm` skill is removed. It advertises a WASM tier that does not exist.

## Non-goals

- Replacing or sandboxing `bash`. Coding work needs the real toolchain. Confining it is a separate change.
- JavaScript guests, and installing Python packages or shell commands.
- Interpreter state kept between runs, or turns that survive a server restart.
- New HTTP endpoints.

## Capabilities

### New Capabilities

- `sandboxed-code-execution`: the `run-code` tool, isolation, limits and results.
- `sandbox-tool-calls`: authorising, limiting and auditing tool calls from code.
- `sandbox-files`: workspace files going into and out of a run.
- `sandbox-shell`: the `run-shell` tool and its commands.
- `workflow-code-step`: the workflow `code` action.
- `sandbox-network`: allowed hosts and secret placeholders.
- `sandbox-run-resume`: reusing completed calls after a failed run.
- `skill-scripts`: running scripts bundled with skills.

### Modified Capabilities

- `ci-release-pipeline`: released artifacts embed a working sandbox runtime.
- `mcp-client-skills`: scripts from remote skills can run in the sandbox after approval.

## Impact

- **Code:** new `crates/sandbox`, plus changes in `core`, `runtime`, `tool-executor`, `workflow`, `storage`, `web-ui` and `app/`. One new table in `space.db`.
- **Dependencies:** `eryx` (Wasmtime 51), pinned exactly.
- **Size:** P1 adds an estimated 70 MB per binary and 29 MB per download. P4 adds about 48 MB and 19 MB. Archives are about 41 MB today.
- **macOS app:** the embedded server binary needs two hardened-runtime exceptions (`design.md`, D8).
- **User-facing documentation: required.** New `docs/code-execution.md`, updates to the permissions, configuration, MCP and workflow docs, and ADR-0029.
- **UI:** P5 adds a workflow node type, so workflow editor screenshot baselines will move. Other phases reuse the existing tool row and approval card.
