# Spec Delta

## MODIFIED Requirements

### Requirement: Saved rules never outrank operator configuration

Saved rules SHALL be evaluated in this order inside the pipeline: static deny
and confinement, then a manager's `block`, then user deny, then configured ask,
then a manager's `ask`, then static allow, then a manager's `allow`, then user
allow (allow-mode matching), then the rule for MCP tools without a setting, then
`requires_confirmation`, then the decision model. A saved allow SHALL NOT
override a built-in or configured deny, a configured ask rule, or a manager's
`block` or `ask`.

#### Scenario: Configured deny beats saved allow

- **WHEN** a user has saved `bash(git *)` and `org.toml` denies `bash(git push*)`
- **THEN** `git push origin main` SHALL be denied

#### Scenario: Configured ask is not bypassable

- **WHEN** the `Ask` comes from a configured `ask` rule
- **THEN** the approval SHALL NOT offer `allow_always`

#### Scenario: Saved allow satisfies requires_confirmation

- **WHEN** a tool has `requires_confirmation() == true` and a saved allow rule
  matches
- **THEN** the call SHALL be allowed without a prompt

#### Scenario: Manager ask is not bypassable

- **WHEN** a saved allow rule matches an MCP tool that a manager set to `ask`
- **THEN** the user SHALL be asked AND the approval SHALL NOT offer
  `allow_always`

#### Scenario: Saved deny beats manager allow

- **WHEN** a saved deny rule matches an MCP tool that a manager set to `allow`
- **THEN** the call SHALL be denied
