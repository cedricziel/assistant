# Tasks

Each numbered group is one PR, stacked in this order. Every test task is confirmed red before the code that follows it.

## 1. Policy storage and resolution

- [x] 1.1 Failing contract tests for the policy store, SQLite and in-memory: set, clear, all-or-nothing update, space `allow` rejected, rows removed with the integration and the space. Verify red
- [x] 1.2 Add the `org.db` migration for both tables (`trust` stays until group 2) and implement the store methods. Verify 1.1 green and that the migration applies to a database at the previous version
- [x] 1.3 Failing unit tests, then code, for the stricter-of-two rule over every org and space combination. Verify green
- [x] 1.4 Failing tests, then code: `EffectiveIntegrations` returns each tool's policy for a space, and a failing policy query yields no integrations. Verify green
- [x] 1.5 Failing tests, then code: a successful tool listing replaces that subject's stored tools, and a failed one keeps them. Verify green

## 2. Policy in the permission pipeline

- [x] 2.1 Failing table-driven tests in `core::permission` for each stage of D8, including saved allow against manager `ask`, configured allow against `block`, saved deny against manager `allow`, and unset read-only with and without a person present. Verify red
- [x] 2.2 Add the policy to `PermissionRequest` and the pipeline. Verify 2.1 green
- [ ] 2.3 Failing tests, then code: MCP handlers carry their policy and read-only mark, and all gate callers (orchestrator, nested calls, `mcp-server`, MCP Apps route) pass it. Verify a test per caller
- [x] 2.4 Failing tests, then code: blocked tools are missing from turns, from our MCP server's tool list, and refused with `403` for MCP Apps. Verify green
- [ ] 2.5 Failing tests, then code: the `tools` table in `[[mcp.servers]]`, the error for an invalid value, and the error for a leftover `trust`. Verify green, and that `assistant doctor` reports both
- [ ] 2.6 Remove `trust` from the database, core types, API and install sheet; update the trust sentence in `openspec/changes/integrations-catalog`; run `make dump-openapi` and `make generate-flutter-client`. Verify no `trust` setting remains in `crates/`, `app/lib` or `openapi.json`, and that Flutter tests pass
- [ ] 2.7 Update `docs/tool-permissions.md`, `docs/mcp.md` and `docs/operations/configuration.md`. Include an upgrade note: remove `trust` from `server.toml`, and set `ask` on read-only tools that should keep asking. Verify each example loads in a config test

## 3. Policy API

- [ ] 3.1 Failing route tests for the three routes in D10: role matrix for each layer, `404` for another user's integration, space `allow` gives `422`, `null` clears, one bad value changes nothing, dropped tools listed as not offered. Verify red
- [ ] 3.2 Implement the routes with OpenAPI annotations. Verify 3.1 green
- [ ] 3.3 Run `make dump-openapi` and `make generate-flutter-client`. Verify the spec passes `openapi-spectral.yaml` and the diff contains only these routes

## 4. Policy in the app

- [ ] 4.1 Failing unit tests, then code, for the tools view model: loading, success, empty, error, single change, bulk change, rollback on a failed save, space mode with stricter choices only. Verify green
- [ ] 4.2 Add the tool row and the policy picker as separate widgets, each with a widget test, including the read-only state and accessible labels. Verify green
- [ ] 4.3 Add the tools screen with filter and bulk actions, opened from the org, space and personal integration lists. Verify widget tests for each entry point and the never-connected state
- [ ] 4.4 Update Playwright baselines and describe the visual change in the PR. Verify the visual suite passes

## 5. Tool search

Replaces `load-tools` (ADR-0028). Until 5.7 both loops keep using it.

- [ ] 5.1 Failing tests, then code, for ranking: word forms, server name, parameter names, rarest-word rule, unknown-word note, exact names, stable order. Verify green
- [ ] 5.2 Failing tests, then code, for the list: everything fits, one huge server, budget too small, 5% limit on a small context window, identical output for the same tools in another order. Verify green
- [ ] 5.3 Failing tests, then code: `TurnToolSource` returns server records with instructions and failure reasons, and `McpClient` exposes instructions on both protocol revisions. Verify green, and that reasons contain no credentials
- [ ] 5.4 Failing tests, then code, for `McpToolset` and `mcp-search`: allowed tools, other users' tools hidden, schemas returned once, oversized schema, item and size limits, unavailable server with and without other tools, instructions once and again after compaction. Verify green
- [x] 5.5 Failing provider tests, then code: `ToolCallItem.via` round-trips through storage, and each provider rebuilds the original call in history. Verify green for every provider
- [ ] 5.6 Failing orchestrator tests with `ScriptedLlmProvider` for the web and messenger loops: no `mcp__` definitions sent, search then call works, a deny rule on the real name holds, the approval shows the real tool, direct calls work, a malformed wrapper only errors, a later turn needs no new search. Verify red
- [ ] 5.7 Switch the loops to the toolset, unwrap calls at the one point in D2, and remove `load-tools` with its module, allow-list entry and tests, and add `mcp-search` to the built-in allow list. Verify 5.6 green, that `mcp-search` is allowed by default, and that no `load-tools` remains in `crates/`
- [ ] 5.8 Failing test, then code: sandboxed code can still call hidden MCP tools, and cannot call `mcp-search` or `mcp-call`. Verify green
- [ ] 5.9 Write the ADR (next free number), mark ADR-0028 as superseded by it, replace `load-tools` in `README.md`, `docs/mcp.md` and `docs/tool-permissions.md` and add `MCP tool policy` and `tool search` to `docs/glossary.md`. Verify claims against the code

## 6. Subagent Processes

- [ ] 6.1 Failing tests: a Subagent Process finds the starting user's integrations, a nested one does too, a system turn's process gets only shared ones, `allowed_tools` narrows search and call, unset read-only tools are denied, and identity cannot be set through the tool's arguments. Verify red
- [ ] 6.2 Carry the identity in `AgentSpawn` and use the toolset in the Subagent Process loop. Verify 6.1 green
- [ ] 6.3 Failing test, then code: the user's saved deny and allow rules apply in the process. Verify green, and update `docs/tool-permissions.md`

## 7. Integration checks

- [ ] 7.1 Extend the project's `verify` skill with a local MCP server that has a read-only, a writing and a blocked tool, and run it: search, call, approve, block, tighten in a space. Verify all pass
- [ ] 7.2 Run the same flow with a small local model and record whether it searches without being told to. Verify the outcome is noted in the ADR
- [ ] 7.3 Run `make lint`, `make format`, `make test`, `make lint-flutter` and `make test-flutter`. Verify all pass
- [ ] 7.4 Run `openspec validate mcp-tool-search-governance --strict`. Verify it passes
