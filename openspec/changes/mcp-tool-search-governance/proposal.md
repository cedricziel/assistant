# Proposal

## Why

Every turn sends the full schema of every tool of every connected MCP server, so each new integration costs context whether or not it is used. Admins can choose which integrations exist, but not which of their tools may run. Blocking one tool means editing `org.toml`.

## What Changes

**Tool search**

- MCP tool schemas are no longer sent up front. Two built-in tools replace them: `mcp-search` finds tools and returns their schemas, and `mcp-call` runs one.
- The model always sees a size-limited list of the tools it can search for.
- A server's usage instructions, ignored today, reach the model the first time one of that server's tools is found.
- Permissions, saved rules, logs and the chat show the real tool, never `mcp-call`.

**Governance**

- Whoever manages an integration sets each tool to `allow`, `ask` or `block`, through the API and the app.
- Space admins can make an org integration's tools stricter for their space, never looser.
- A tool without a setting runs without approval only if its server marks it read-only and a person is present.
- `[mcp]` servers get the same settings in `server.toml`.
- **BREAKING**: the `trust` setting is removed from integrations (database, API, app) and from `[[mcp.servers]]`.

**Subagent Processes**

- They can use the integrations of the user who started them, under the rules for unattended turns.

## Capabilities

### New Capabilities

- `mcp-tool-search`: how the Persona discovers, loads and calls MCP tools on demand.
- `mcp-tool-policy`: who sets per-tool policy, how layers combine, and what each value does.

### Modified Capabilities

- `mcp-client`: model-visible tools are listed and searchable instead of being sent with each request; server instructions are used.
- `tool-approval-prompts`: the pipeline order gains the MCP tool policy stages.

## Impact

- **Crates**: `core` (policy types, permission pipeline), `storage` (one `org.db` migration), `mcp-client`, `tool-executor`, `runtime` (all three tool loops), `llm-provider` (history format), `mcp-server`, `web-ui`.
- **API**: new tool list and tool policy routes; `trust` removed. `openapi.json` and the Dart client are regenerated.
- **App**: a new tools screen per integration; the trust switch leaves the install sheet. Screenshot baselines will change.
- **Replaces**: `load-tools` (ADR-0028), which lists large MCP tool sets by name and changes the tool list whenever one is loaded. It is removed.

## Documentation

User-facing documentation is needed: `docs/mcp.md`, `docs/tool-permissions.md`, `docs/operations/configuration.md`, the glossary and an ADR.

## Non-goals

- Org-wide limits on single tools inside personal or space integrations.
- A stored, browsable log of tool calls.
- Hiding built-in tools behind search.
- Search by meaning (embeddings).
- Changing what external clients of our own MCP server see, apart from blocked tools.
