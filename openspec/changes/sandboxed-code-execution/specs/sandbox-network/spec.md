# Spec Delta

## Purpose

Lets an organization open specific hosts to sandboxed code, and use secrets there without revealing them to the code or the LLM.

## ADDED Requirements

### Requirement: Network access is off unless a host is configured

Sandboxed code SHALL reach only hosts listed in the organization's `[sandbox.network]` settings. With no listed host, all network access SHALL fail. Neither the LLM nor the code SHALL be able to add a host.

#### Scenario: Listed host

- **WHEN** `api.example.com` is listed and the code requests `https://api.example.com/v1`
- **THEN** the request SHALL be sent

#### Scenario: Unlisted host

- **WHEN** the code requests any other host
- **THEN** the request SHALL fail in the script AND no connection SHALL be made

#### Scenario: Another organization

- **WHEN** organization A lists a host and organization B does not
- **THEN** code run in organization B SHALL NOT reach it

### Requirement: Hosts can be narrowed to methods and paths

A listed host SHALL accept optional methods and path prefixes. A request that matches none of them SHALL be refused before it is sent.

#### Scenario: Read-only host

- **WHEN** a host is listed with method `GET` and the code sends a `POST`
- **THEN** the `POST` SHALL NOT be sent

### Requirement: Private addresses need an explicit opt-in

A listed host that resolves to a loopback, private, link-local or otherwise non-public address SHALL be refused unless its entry sets `private = true`. The check SHALL apply to the address the connection uses.

#### Scenario: Public name with a private address

- **WHEN** a listed host without `private = true` resolves to `169.254.169.254`
- **THEN** the connection SHALL be refused

#### Scenario: Home server

- **WHEN** `homeassistant.local` is listed with `private = true`
- **THEN** the code SHALL be able to reach it

### Requirement: Secrets are placeholders inside the sandbox

An organization SHALL be able to attach a named secret to a listed host. The code SHALL see an opaque placeholder in an environment variable of that name. The real value SHALL be inserted only into encrypted requests to that host.

#### Scenario: Authenticated request

- **WHEN** the code sends the placeholder in the configured header to the secret's host
- **THEN** the host SHALL receive the real value

#### Scenario: Different host

- **WHEN** the code sends the placeholder to another listed host
- **THEN** the real value SHALL NOT be sent

#### Scenario: Unencrypted request

- **WHEN** the code sends the placeholder over plain HTTP
- **THEN** the real value SHALL NOT be sent

### Requirement: Secret values are kept out of results

Secret values and placeholders SHALL be masked in output, results, output files, logs and traces.

#### Scenario: Print the variable

- **WHEN** the code prints the secret's environment variable
- **THEN** the tool result SHALL contain neither the value nor the placeholder

### Requirement: Invalid network settings stop the configuration from loading

A malformed host pattern, a host pattern that matches every host, an unknown key, an empty method or path list, a secret name used twice, a secret with both `value` and `value_env`, or a secret whose value cannot be found SHALL stop the configuration from loading with an error naming the entry. The error SHALL NOT contain a secret value.

#### Scenario: Match-all pattern

- **WHEN** a host entry is `*`
- **THEN** loading SHALL fail with an error naming that entry

### Requirement: The LLM knows what it can reach

The `run-code` and `run-shell` descriptions SHALL list the reachable hosts, their methods, and the names of available secrets. It SHALL NOT contain secret values.

#### Scenario: Describe access

- **WHEN** one host with one secret is configured
- **THEN** the description SHALL name the host and the secret's variable

### Requirement: Shell scripts reach the same hosts through curl

When at least one host is listed, `run-shell` SHALL offer a `curl` command that follows the same host, method, path, address and secret rules. With no listed host, `curl` SHALL NOT be available. No other shell command SHALL have network access.

#### Scenario: Listed host

- **WHEN** a script runs `curl https://api.example.com/v1 | jq .id` and that host is listed
- **THEN** the request SHALL be sent

#### Scenario: Unlisted host

- **WHEN** a script runs `curl` against any other host
- **THEN** `curl` SHALL fail AND no connection SHALL be made

### Requirement: Network use is audited

Each request or refused connection SHALL be recorded with host, method when known, and outcome. Paths, queries, headers and bodies SHALL NOT be recorded.

#### Scenario: Refused host

- **WHEN** the code tries an unlisted host
- **THEN** an audit event SHALL record that host and the refusal
