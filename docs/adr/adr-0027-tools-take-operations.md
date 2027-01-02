# ADR 0027: Related Tools Are One Tool That Takes Operations

**Status**: Accepted
**Date**: 2027-01-01
**Builds on**: [ADR-0023](adr-0023-tool-permission-decision-model.md)

## Context

The name, description and schema of every built-in tool are sent with each model request. Memory, skills, scheduled tasks and Subagent Processes each had three tools, one per verb. Each verb took one target, so reading two daily notes took two calls. Models that do not call tools in parallel needed a round trip for each.

## Decision

**Tools that act on the same thing are one tool. Its `operations` array holds one or more operations, each with an `action`.**

- Operations run in order, except that neighboring `spawn` operations of the `agent` tool run at the same time, up to four. Inside a Subagent Process they run one by one. Each succeeds or fails on its own, and the result reports each one. The call counts as successful only if every operation was.
- Tools whose calls only differ in their target take a list of targets instead: `web-fetch` takes `urls`, and `file-edit` takes `edits` to one file. `file-edit` is all or nothing, since a half-edited file is rarely wanted.

### Permissions judge each operation

- A deny or ask rule applies to the call when any operation matches it. An allow rule must cover every operation.
- A pattern matches an operation's action or its compact JSON, so `memory(append)` names one action.

### Old names are gone

Rules, saved rules and `allowed_tools` lists that name a replaced tool no longer match anything. A deny rule for `memory-append` has to become `memory(append)`.

## Alternatives

- **Keep one tool per verb and rely on parallel calls.** Not every supported model makes them, and the schemas would still be sent.
- **Keep the old names as aliases.** That would add to the tool list instead of shortening it.

## Consequences

- Fewer schemas are sent with each request, and related work fits in one call.
- External MCP clients see the new tool names.
- Persona workspaces created earlier keep their own `AGENTS.md` and `SOUL.md`, which name the old tools. The tool list sent with each request shows the current names.
- A new action needs a decision on whether the built-in allow rule for its tool should cover it.
