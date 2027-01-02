# Spec Delta

## Purpose

Lets the people who manage MCP servers decide which of their tools may run freely, need approval or are blocked, without editing the operator's permission rules.

## ADDED Requirements

### Requirement: Managers set a policy per tool

Whoever may manage an integration SHALL be able to set each of its tools to `allow`, `ask` or `block`, or clear the setting: org admins for the org layer, space admins and org admins for the space layer, and the owner for the user layer. Changes SHALL apply from the next turn.

#### Scenario: Space admin blocks a tool

- **WHEN** a space admin sets `delete_repo` of their space's GitHub integration to `block`
- **THEN** the next turn in that space cannot find or call it

#### Scenario: Member tries to change a policy

- **WHEN** a member without the admin role changes the policy of a space integration they can see
- **THEN** the response is `403` AND nothing changes

#### Scenario: Another user's personal integration

- **WHEN** a user who is not an org admin requests the tools of another user's personal integration
- **THEN** the response is `404`

#### Scenario: Org admin and a personal integration

- **WHEN** an org admin changes the tool policy of another user's personal integration
- **THEN** the response is `403`

### Requirement: A space can only tighten org policy

A space admin SHALL be able to set tools of an org-layer integration to `ask` or `block` for their space. The stricter of the org's and the space's setting SHALL apply, where `block` is stricter than `ask`, and `ask` is stricter than `allow` and no setting. A space setting of `allow` SHALL be rejected.

#### Scenario: Space tightens

- **WHEN** the org sets `create_issue` to `allow` and space `eng` sets it to `ask`
- **THEN** turns in `eng` ask AND turns in other spaces do not

#### Scenario: Space tries to loosen

- **WHEN** a space admin sends `allow` for a tool of an org integration
- **THEN** the response is `422` AND nothing changes

#### Scenario: Org tightens later

- **WHEN** space `eng` has `ask` and the org changes the tool to `block`
- **THEN** the tool is blocked in `eng`

### Requirement: Blocked tools are out of reach

A blocked tool SHALL NOT be listed, found, or run, whichever way it is called: by the model, by sandboxed code, by an MCP App, or by an external client of the assistant's MCP server. No saved or configured allow rule SHALL override a block.

#### Scenario: Allow rule on a blocked tool

- **WHEN** `org.toml` allows `mcp__org_github__*` and the org admin blocks `delete_repo`
- **THEN** `delete_repo` cannot be called

#### Scenario: MCP App

- **WHEN** an app calls a blocked tool of its own server
- **THEN** the call is refused with `403`

### Requirement: Manager ask is binding

A tool set to `ask` SHALL need a person's approval for every call. The approval SHALL NOT offer `allow_always`, and no saved or configured allow rule SHALL skip it. On a turn that cannot ask, the call SHALL be denied.

#### Scenario: Interactive turn

- **WHEN** the model calls a tool set to `ask` on a web turn
- **THEN** the user is asked AND only the one-time answers are offered

#### Scenario: Older saved rule

- **WHEN** a member saved an allow rule for a tool and the manager then sets it to `ask`
- **THEN** the member is asked again

#### Scenario: Scheduled turn

- **WHEN** a scheduled turn calls a tool set to `ask`
- **THEN** the call is denied with a reason the model can report

### Requirement: Manager allow runs without approval

A tool set to `allow` SHALL run without approval on every turn, unattended ones included, unless a deny rule, a configured ask rule or the user's own saved deny rule matches.

#### Scenario: Scheduled turn

- **WHEN** a scheduled turn calls a tool set to `allow`
- **THEN** it runs

#### Scenario: Member's own deny

- **WHEN** a member has saved a deny rule for a tool set to `allow`
- **THEN** the call is denied for that member

#### Scenario: Integration moved to another URL

- **WHEN** the URL of a custom integration changes
- **THEN** its `allow` settings are cleared AND its `ask` and `block` settings are kept

### Requirement: Tools without a setting

A tool without a setting SHALL run without approval when its server marks it read-only and a person is present on the turn. Otherwise it SHALL need approval, which a saved or configured allow rule can give and which offers the "always" answers. The decision model SHALL NOT approve it.

#### Scenario: Read-only with a person present

- **WHEN** the model calls an unset tool marked read-only on an interactive web turn
- **THEN** it runs without a prompt

#### Scenario: Read-only on an unattended turn

- **WHEN** a scheduled turn, a messenger turn that cannot ask, or a Subagent Process calls the same tool and no allow rule matches
- **THEN** the call is denied

#### Scenario: Not marked read-only

- **WHEN** the model calls an unset tool without a read-only mark on a web turn
- **THEN** the user is asked AND "always" answers are offered

#### Scenario: Server adds a tool

- **WHEN** a server starts offering a new tool
- **THEN** the tool has no setting

### Requirement: Managers can see an integration's tools

The system SHALL list an integration's last known tools to everyone who can see the integration. Each entry SHALL have its name, description, whether the server marks it read-only, the setting, the space's setting when a space is given, and the resulting behaviour. Tools that have a setting but are no longer offered SHALL be listed and marked as such.

#### Scenario: Never connected

- **WHEN** no connection to the integration has succeeded yet
- **THEN** the list contains only tools with a setting, if any

#### Scenario: Server drops a tool

- **WHEN** a tool with a setting is no longer offered by the server
- **THEN** it is listed as not offered AND its setting can be cleared

#### Scenario: Server unreachable

- **WHEN** the server is down after an earlier successful connection
- **THEN** the last known tools are still listed

### Requirement: Policy changes do not overwrite each other

A policy update SHALL change only the tools it names and SHALL apply completely or not at all.

#### Scenario: Two admins

- **WHEN** two admins set different tools at the same time
- **THEN** both settings are kept

#### Scenario: One invalid value

- **WHEN** an update names three tools and one value is invalid
- **THEN** the response is `422` AND none of the three changes

### Requirement: The app manages tool policy

The app SHALL show the tools of an integration with their setting, and let those who may change it do so for one tool or for all read-only or all other tools at once. People who may not change it SHALL see it read-only. For an org integration viewed from a space, the app SHALL offer only the stricter choices.

#### Scenario: Space admin opens an org integration

- **WHEN** a space admin opens the tools of an org integration from the space's settings
- **THEN** the org's setting is shown AND only settings stricter than it can be chosen

#### Scenario: Member opens an integration

- **WHEN** a member opens the tools of a space integration
- **THEN** the settings are visible AND cannot be changed

#### Scenario: No tools known

- **WHEN** the integration has never connected
- **THEN** the screen says so AND offers to test the connection

#### Scenario: Save fails

- **WHEN** the server rejects a change
- **THEN** the previous setting is shown again with an error message

### Requirement: server.toml sets the policy of configured servers

A `[[mcp.servers]]` entry SHALL accept a `tools` table that maps tool names to `allow`, `ask` or `block`, with the same meaning as an integration's settings in every space. An invalid value SHALL make the file fail to load. Tools that are not in the table SHALL follow the rules for tools without a setting.

#### Scenario: Blocked in the file

- **WHEN** a configured server's `tools` table has `drop_table = "block"`
- **THEN** no turn can find or call that tool

#### Scenario: Typo

- **WHEN** a value is `"blocked"`
- **THEN** the server refuses to start AND the error names the server and the tool

### Requirement: There is no trust setting

Integrations and `[[mcp.servers]]` entries SHALL NOT have a `trust` setting. A `server.toml` that still contains one SHALL fail to load with an error that points to the `tools` table.

#### Scenario: Old configuration file

- **WHEN** `server.toml` has `trust = "trust"` on a server
- **THEN** loading fails with an error that names the server and the `tools` table

#### Scenario: API response

- **WHEN** a client reads an integration
- **THEN** the response has no `trust` field
