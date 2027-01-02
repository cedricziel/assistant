# Spec Delta

## Purpose

Lets the Persona discover and call MCP tools on demand, so connected servers do not add their full schemas to every model request.

## ADDED Requirements

### Requirement: MCP tool schemas are not sent up front

A model request SHALL NOT define any MCP tool, from an integration or an `[mcp]` server, as a tool of its own. When a turn has at least one MCP tool it may use, the request SHALL offer `mcp-search` and `mcp-call` instead. When it has none but a server it could otherwise use is unavailable, the request SHALL offer `mcp-search` alone. Built-in tools SHALL be sent as before. This SHALL hold for web, messenger, scheduled and Subagent Process turns.

#### Scenario: Integration connected

- **WHEN** a turn's user has a GitHub integration with 40 usable tools
- **THEN** the request's tool definitions contain `mcp-search` and `mcp-call` and no `mcp__` tool

#### Scenario: Only an unavailable server

- **WHEN** a turn's only integration is unreachable and no MCP tool is usable
- **THEN** `mcp-search` is offered AND a search names the integration and a short reason

#### Scenario: No MCP tools

- **WHEN** a turn has no usable MCP tool and no configured MCP server is unavailable
- **THEN** neither `mcp-search` nor `mcp-call` is offered

### Requirement: The model sees a list of searchable tools

The system prompt SHALL list the turn's searchable tools by name, grouped by server, each with a short description. The list SHALL be at most 4,000 estimated tokens or 5% of the model's context window, whichever is smaller. The list SHALL be identical between requests while the set of tools is unchanged.

#### Scenario: Everything fits

- **WHEN** the list of all tools is within the budget
- **THEN** every searchable tool is listed with its name and short description

#### Scenario: One very large server

- **WHEN** a server with 3,000 tools and a server with 10 tools are connected
- **THEN** the large server is reduced to one line with its name and tool count AND the 10 tools are still listed one by one

#### Scenario: Budget too small for any tool list

- **WHEN** the list exceeds the budget even with every server reduced to one line
- **THEN** the lines that fit are kept AND the list says how many servers were left out

### Requirement: Search finds tools by keyword

`mcp-search` SHALL accept one or more queries and match each against tool names, server names, descriptions and parameter names, ignoring word endings. It SHALL return at most 5 tools per query, best match first. Search SHALL run locally without contacting any service.

#### Scenario: Different word form

- **WHEN** the model searches for "create github issues"
- **THEN** `mcp__org_github__create_issue` is returned

#### Scenario: Several queries

- **WHEN** the model passes two queries
- **THEN** each gets its own ranked matches AND a tool found by both has its schema returned once

### Requirement: Search does not return near misses

A tool SHALL match a query only if it contains the query's rarest word among those that occur in any searchable tool. Filler words such as "the" or "for" SHALL be ignored. A query with a word that occurs in no searchable tool SHALL say so. A query without a match SHALL return no tools, and SHALL name the connected servers.

#### Scenario: Capability that does not exist

- **WHEN** only a GitHub server is connected and the model searches for "gmail"
- **THEN** no tools are returned AND the result names GitHub as the connected server

#### Scenario: Partly unknown query

- **WHEN** only a GitHub server is connected and the model searches for "create gmail draft"
- **THEN** the result says that "gmail" occurs in no tool, whether or not other words matched

#### Scenario: Filler word

- **WHEN** the model searches for "close the issue" and "the" occurs in fewer tools than "issue"
- **THEN** the tools about issues are returned

### Requirement: Search loads tools by exact name

`mcp-search` SHALL accept exact tool names and return those tools' schemas. Names that are not searchable SHALL be reported as not found without failing the rest. One call SHALL accept at most 10 queries and names together. Schemas requested by name SHALL be returned complete. Once a result holds 40,000 characters of schemas, it SHALL name the remaining tools instead, so that they can be loaded in another call.

#### Scenario: Name taken from the list

- **WHEN** the model passes two listed names and one unknown name
- **THEN** two schemas are returned AND the third name is reported as not found

#### Scenario: Too many items

- **WHEN** the model passes 11 queries and names together
- **THEN** the call fails with an error that states the limit

#### Scenario: Large schemas

- **WHEN** the model passes the names of ten tools with schemas of 15,000 characters each
- **THEN** the first schemas are returned complete AND the result names the tools that were left out

### Requirement: Unavailable servers are reported

When an integration or `[mcp]` server the turn could otherwise use did not connect, a search with a query that has no match SHALL name the server and a short reason. The reason SHALL NOT contain credentials or raw transport errors.

#### Scenario: Server down

- **WHEN** the Linear integration is unreachable and the model searches for "linear issue"
- **THEN** no tools are returned AND the result says Linear is connected but unreachable

### Requirement: Server instructions arrive with the first match

When `mcp-search` returns a tool of a server that sent usage instructions, and those instructions are not in the model's history, the result SHALL include them once, cut to 2,000 characters and labelled as text written by that server. Instructions SHALL NOT appear in the system prompt or for servers without a returned tool.

#### Scenario: First match

- **WHEN** a search first returns a tool of a server with instructions
- **THEN** the result contains that server's instructions, labelled with its name

#### Scenario: Second search

- **WHEN** a later search in the same conversation returns another tool of that server while the first result is still in the model's history
- **THEN** the instructions are not repeated

#### Scenario: After compaction

- **WHEN** compaction removed the result with the instructions and a later search returns a tool of that server
- **THEN** the instructions are included again

### Requirement: mcp-call runs one tool

`mcp-call` SHALL take one tool name and its arguments, and validate the arguments against the tool's schema before running it. Invalid arguments SHALL return an error that contains the schema, and the tool SHALL NOT run.

#### Scenario: Valid call

- **WHEN** the model calls `mcp-call` with `mcp__org_github__create_issue` and valid arguments
- **THEN** that tool runs AND its result is returned as if it had been called directly

#### Scenario: Schema never loaded

- **WHEN** the model calls a listed tool without searching first and its arguments do not match the schema
- **THEN** the tool does not run AND the error contains the schema

#### Scenario: Not an MCP tool

- **WHEN** the model passes `bash` as the tool name
- **THEN** the call fails with an error saying that it is not an MCP tool

### Requirement: The called tool is checked and shown under its own name

Permission rules, saved rules, approval prompts, audit events, telemetry, stored tool calls, live events and MCP Apps SHALL see the called tool's name and arguments, not `mcp-call`. A call to an MCP tool by its own name, without `mcp-call`, SHALL be handled the same way.

#### Scenario: Deny rule

- **WHEN** `org.toml` denies `mcp__org_github__delete_repo` and the model calls it through `mcp-call`
- **THEN** the call is denied

#### Scenario: Approval prompt

- **WHEN** a call through `mcp-call` needs approval
- **THEN** the prompt and the chat show `mcp__org_github__create_issue` and its arguments

#### Scenario: Direct call

- **WHEN** the model calls `mcp__org_github__create_issue` as if it were a tool of its own
- **THEN** it is checked and run like a call through `mcp-call`

### Requirement: A found tool stays usable in the conversation

A tool whose schema is in the model's history SHALL be callable in later turns without a new search. Each turn SHALL check again that the user may use the tool.

#### Scenario: Follow-up message

- **WHEN** a tool was found in one turn and the user sends a follow-up message
- **THEN** the model can call it without searching again

#### Scenario: Access lost in between

- **WHEN** the tool is blocked or its integration is removed after it was found
- **THEN** a call in the next turn fails with an error saying that the tool is not available

### Requirement: Search respects the turn's limits

`mcp-search`, its list and `mcp-call` SHALL only cover MCP tools the turn may use: those of the turn's user and space, narrowed by the turn's allowed tools. When the allowed tools name an MCP tool, `mcp-search` and `mcp-call` SHALL be available without being named.

#### Scenario: Another user's integration

- **WHEN** user `u2` has a personal integration and user `u1` runs a turn in the same space
- **THEN** `u1`'s list and searches do not reveal its tools

#### Scenario: Restricted Subagent Process

- **WHEN** a Subagent Process is allowed only `mcp__org_github__list_issues`
- **THEN** that is the only MCP tool it can find or call

### Requirement: Subagent Processes use the starting user's integrations

A Subagent Process SHALL have the integration tools that the user of the turn that started it has in that space. Its calls SHALL be treated as unattended. A Subagent Process started by a turn without a user SHALL only have integrations with a shared credential.

#### Scenario: Started from a user's turn

- **WHEN** a user with a personal Linear integration starts a Subagent Process
- **THEN** the process can find that integration's tools AND its calls use that user's credential

#### Scenario: Nested

- **WHEN** a Subagent Process starts another
- **THEN** the second has the same user's integrations

#### Scenario: Started from a scheduled turn without a user

- **WHEN** a system turn starts a Subagent Process
- **THEN** no personal integration and no integration with per-user credentials is available to it
