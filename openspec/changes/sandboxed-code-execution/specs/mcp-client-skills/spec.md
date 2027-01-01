# Spec Delta

## ADDED Requirements

### Requirement: Sandboxed scripts of remote skills

A script of a remote skill SHALL run in the sandbox only after a human approves that run, whatever allow rules exist, and SHALL be denied on turns that cannot prompt. It SHALL have no callable tools and no network access, even when the skill declares allowed tools or the organization lists hosts.

#### Scenario: Interactive turn
- **WHEN** a remote skill's script is requested on a turn that can prompt
- **THEN** the user is asked with the skill and script name, and the script runs only if they allow it

#### Scenario: Unattended turn
- **WHEN** a scheduled turn requests a remote skill's script and an allow rule matches it
- **THEN** the call is denied

#### Scenario: Remote script calls a tool
- **WHEN** an approved remote script tries to call a tool or open a connection to a listed host
- **THEN** the call fails and nothing is run or sent

### Requirement: Remote scripts run from verified files

The files given to a remote skill's script SHALL be the ones that passed manifest verification. If any file no longer matches the current manifest, the script SHALL NOT run.

#### Scenario: Cached script was changed on disk
- **WHEN** a cached script differs from its manifest digest
- **THEN** the script does not run until the skill has been verified again
