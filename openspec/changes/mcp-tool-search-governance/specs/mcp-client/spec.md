# Spec Delta

## MODIFIED Requirements

### Requirement: Model-visible tools
Tools whose MCP Apps visibility excludes `model` SHALL NOT be offered to the Persona: they SHALL NOT be listed, found by search, or callable by the model. All other tools the turn may use SHALL be searchable.

#### Scenario: App-only tool
- **WHEN** an external tool declares visibility `["app"]`
- **THEN** it is absent from the Persona's list of searchable tools and from search results

## ADDED Requirements

### Requirement: Server instructions are kept
The client SHALL keep the usage instructions a server sends when it connects, and make them available to tool search. A server without instructions SHALL work as before.

#### Scenario: Server sends instructions
- **WHEN** a server sends instructions during connection setup, on either supported protocol revision
- **THEN** they are available for as long as the connection is
