# ADR 0028: Large MCP Tool Sets Are Loaded on Demand

**Status**: Accepted
**Date**: 2027-01-02
**Builds on**: [ADR-0022](adr-0022-mcp-on-rmcp.md), [ADR-0027](adr-0027-tools-take-operations.md)

## Context

Every model request carried the schema of every tool from every connected MCP server. A few servers can bring hundreds of tools. Their schemas then fill the context window and make it harder for the model to pick the right tool.

## Decision

**When the MCP tools of a turn exceed 20,000 characters, the turn offers `load-tools` instead of their schemas.**

- The system prompt lists each tool by name with the start of its description. Some providers limit tool descriptions to 1,024 characters, so the list is not part of the `load-tools` description. The model names the tools it wants, several per call, and the next request carries their schemas.
- The model calls a loaded tool by its own name. Permission rules, approvals, traces and chat views see the same call as before.
- What is loaded is read from the conversation: a tool it loaded or called is offered. Nothing else is stored.
- Loading needs no approval because it only changes what the model is shown.
- Built-in tools are always sent in full. Smaller MCP tool sets are too.
- A Subagent Process with a list of allowed tools gets those schemas directly.

## Alternatives

- **One tool that runs any MCP tool by name.** Each permission rule, approval and chat view would have to look inside its parameters to find the real tool, and the provider could not check the arguments against a schema.
- **A search tool over the tool list.** It hides what exists, so the model has to guess that a tool might be there. It may be needed once the list of names itself is too long.
- **Always load on demand.** Small tool sets would cost an extra model call for little saving.

## Consequences

- Using a deferred tool costs one extra model call per conversation, or again after compaction removed the call that loaded it.
- Loading a tool changes the tool list, which ends the provider's prompt cache for that request.
- The list of names still grows with the number of tools.
