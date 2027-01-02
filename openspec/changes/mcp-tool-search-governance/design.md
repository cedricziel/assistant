# Design

## Context

See `proposal.md` for motivation. What shapes the approach:

- **Two tool sources.** `[mcp]` servers register their tools in the shared `ToolExecutor` registry. Integration tools exist per turn in a `ToolOverlay` built by `IntegrationToolSource::tools_for_turn`.
- **Three loops.** `run_turn_core`, `run_turn_with_tools` (messengers) and the Subagent Process loop each build their own tool list and dispatch calls. The Subagent Process loop has no overlay and no user identity.
- **One gate.** `ToolGate::authorize` runs `PermissionPolicy` for the orchestrator. `mcp-server` and the MCP Apps route call the policy directly.
- **`trust` is weak.** A trusted tool skips `requires_confirmation`, but is then left undecided unless a rule or the decision model approves it, so it usually still asks.
- **Prompt caching.** Tool definitions come first in the prompt, so changing them invalidates the cached prefix.

## Goals / Non-Goals

**Goals:**

- One place that decides which MCP tools a turn has. Everything else reads from it.
- No new way to reach a tool around `ToolGate`.
- Tool definitions that stay byte-identical while the turn's tool set is unchanged.

**Non-Goals:**

- Provider-hosted tool search. It would behave differently per provider.
- Policy on tool arguments. Rules in `org.toml` already match arguments.

## Decisions

### D1. A per-turn `McpToolset` owns MCP tools

`TurnToolSource` returns a `TurnTools` value: handlers, plus one record per server with its display name, instructions, and, if it failed, a short reason. The runtime combines it with the registry's MCP handlers into an `McpToolset`. The toolset applies `allowed_tools`, drops blocked tools, renders the list, and answers searches. `to_specs_with` leaves MCP handlers out.

MCP handlers are recognised by a method on `ToolHandler` that returns their MCP metadata, not by the `mcp__` prefix.

_Alternative:_ filter specs in each loop. Rejected: three copies of a security-relevant filter.

### D2. Generic call tool, with the real name everywhere but on the wire

`mcp-call` keeps the tool definitions stable, so finding a tool does not invalidate the prompt cache. The cost is that the name the model used differs from the tool that runs.

The call is unwrapped once, right after the model's response is parsed and before anything is stored. `ToolCallItem` keeps the real name and arguments and gains an optional `via` field holding the wrapper's name. Providers use `via` to rebuild the original `mcp-call` when they serialise history. So:

- The gate, approvals, events, telemetry, MCP Apps and the chat see only the real tool and need no changes.
- The model's history matches what it wrote. This keeps the cached prefix valid and matches provider state that refers to the call.

A malformed wrapper (no name, a non-MCP name, arguments that are not an object) is not unwrapped. It runs as `mcp-call`, whose handler only returns an error. Calls by real name have no `via` and otherwise take the same path.

_Alternative:_ add found tools to the tool list. No unwrapping and provider-side validation, but every discovery rebuilds the prompt cache. ADR-0028 (`load-tools`) works this way and rejected a generic call because permission rules, approvals and chat views would have to look inside it. Unwrapping once, before any of them, answers that. The user chose the generic call and the replacement of `load-tools`.

_Alternative:_ let `mcp-call` take an array, as ADR-0027 does for built-in tools. Rejected: one provider call id would cover several approvals, results and apps. Independent calls can use parallel tool calls.

### D3. Search returns full schemas; there is no separate describe step

`mcp-search` takes `queries` and `names` (at most 10 in total) and returns each matched tool once with its description and schema. One round trip fewer than search, describe, call. Five schemas per query is the bound. A schema over 8,000 characters is cut out of a query result, and the result tells the model to load it by name. Schemas loaded by name are complete, but a result stops adding them at 40,000 characters and names the tools it left out. The first is always included.

### D4. Small in-house BM25 with a stemmer

The index is built from the turn's tools when the first search runs. Fields: tool name split at `_`, `-` and case changes, server name, description, parameter names. English stemming through `rust-stemmers`. The rarest known query word must match. The ranking is about a hundred lines and a linear scan over a few thousand tools is fast enough.

_Alternatives:_ SQLite FTS5 needs a table per turn for per-user data. `tantivy` is far larger than the problem. Embeddings need a provider and would send tool descriptions to it.

### D5. The list lives in the system prompt

Some providers limit tool descriptions to 1,024 characters, so the list cannot be part of the `mcp-search` description. It is appended to the system prompt and stays identical while the tool set is unchanged.

It is ordered by server, then by tool name. Descriptions are cut at the first sentence or 60 characters. When over budget, servers are reduced to one line, largest first, until it fits. The token estimate is the one compaction uses.

A failed server changes only search results, not the list, until its tools leave the turn.

### D6. Instructions are deduplicated from history

The search result carries a marker with the server's namespace. Before adding instructions, the toolset looks for that marker in the turn's model history, not in the database. After compaction removes the earlier result, the instructions are sent again, which is what the model needs.

### D7. Policy storage

A new migration in `migrations/org/` adds:

- `integration_tool_policies(integration_id, space_id, tool_name, policy, updated_at)`. `space_id` is empty for the integration's own policy and set for a space's tightening. Rows cascade with the integration and the space. A `CHECK` rejects `allow` with a space.
- `integration_tools(integration_id, subject_key, tool_name, description, read_only, seen_at)`: the last successful tool listing per credential subject. The API returns the union and never says whose connection saw a tool.

A second migration, in the PR that makes policy effective, drops `integrations.trust`. Policies are separate rows, so a change does not touch `integrations.updated_at`, which would close open connections.

`EffectiveIntegrations` loads policies with the integrations in one query per turn. If that query fails, the turn gets no integration tools.

Effective policy is the stricter of both rows: `block` > `ask` > `allow` or unset. A space row can only be `ask` or `block`, so loosening cannot be expressed.

### D8. Policy in the permission pipeline

`PermissionRequest` gains the tool's effective policy: `Allow`, `Ask`, `Block`, or `Unset { read_only }`, and nothing for tools that are not MCP tools. Order:

1. Static deny, confinement
2. **Manager `block`**
3. Saved deny
4. Configured ask
5. **Manager `ask`** (no "always")
6. Static allow
7. **Manager `allow`**
8. Saved allow
9. **Unset**: allow if read-only and a person is present, otherwise ask
10. `requires_confirmation`, decision model, ask: other tools only

Blocked tools are already gone from the toolset. Stage 2 covers MCP Apps and anything that holds a handler from before the change.

"A person is present" is `ctx.interactive` at depth 0. `interactive` is already false for messenger, scheduled, Subagent Process and external MCP client calls.

A turn keeps the policy it started with, so a change applies from the next turn, also for a call that is waiting for approval. `PermissionPolicy::recheck` runs the same stages with that policy and only reads saved rules again. A manager `ask` therefore still needs the person's answer. MCP App calls are not part of a turn and read the stored policy on each call.

`mcp-search` only reads local data and is on the built-in allow list.

### D9. Subagent Processes carry the starting identity

`AgentSpawn` gains the user, org and space ids, copied from the `ExecutionContext` of the call that starts it, never from model input. The loop then builds the same toolset as a turn. Depth is above 0 and `interactive` is false, so unset tools need an allow rule.

Side effect: the user's saved allow and deny rules now apply inside Subagent Processes. This matches how they already apply to scheduled and messenger turns.

### D10. API

- `GET /api/integrations/{id}/tools?space_id=`: array of `IntegrationToolSummary` (`name`, `description`, `read_only`, `offered`, `policy`, `space_policy`, `effective`).
- `PATCH /api/integrations/{id}/tools`: `UpdateIntegrationToolsRequest { policies: { name: "allow" | "ask" | "block" | null } }`. `null` clears. Returns the full list.
- `PATCH /api/integrations/{id}/spaces/{space_id}/tools`: the same for a space's tightening.

Tool names come from servers and may contain any character, so they travel in the body and not in the path. Validation errors are `422`, like the neighbouring routes.

### D11. Nested calls from sandboxed code

Code gets the tools a turn offers its model. That set becomes the sent tools plus the toolset's tools, so hidden tools stay callable from code. `mcp-search` and `mcp-call` are not callable from code.

## Risks / Trade-offs

- [The model does not search, or searches badly] → The list shows names up front, exact names load without a search, and wrong arguments return the schema. The e2e check in the tasks runs against a real small model.
- [A server mislabels a writing tool as read-only] → It runs without approval only while a person is present. Managers can set it to `ask`. The app says that the mark comes from the server.
- [A server changes what an allowed tool does] → The policy is tied to the name. Accepted, and documented.
- [Descriptions and instructions are untrusted text] → Descriptions were sent before. Instructions appear only as a labelled tool result, never in the system prompt, and cannot change policy.
- [A missed unwrap would show or check `mcp-call`] → One unwrap point, and a test per loop that a deny rule on the real name holds.
- [Integrations lose `confirm` and `trust`] → Their tools become unset. Read-only tools then run without approval while a person is present, which is less asking than before. All others ask. Managers set `ask` or `allow` where they want something else. No conversion, by project policy.
- [Listing tools per subject leaks what another user's account can see] → Only names and descriptions of an integration the caller can already see. Accepted.

## Migration Plan

Policy lands before search, so hidden tools are never less governed than visible ones. Each PR works on its own. Dropping `trust` happens in the PR that makes policy effective. Operators must remove `trust` from `server.toml` before they upgrade, and set the `tools` table instead; the docs say so. Rolling back past the migration needs a backup of `org.db`, as with earlier migrations.
