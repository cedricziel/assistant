# periodic-skill-improvement Specification

## Purpose

TBD - created by archiving change autonomous-skill-learning. Update Purpose after archive.

## Requirements

### Requirement: Improvement cycle runs as scheduled task

The system SHALL register a scheduled task named `skill-self-improve` on startup when learning is enabled. The task SHALL execute on a configurable cron interval (default every 6 hours).

#### Scenario: Startup with learning enabled

- **WHEN** the system starts with `learning.enabled = true`
- **THEN** a scheduled task named "skill-self-improve" SHALL be registered with cron expression from `learning.improvement_cron`

#### Scenario: Startup with learning disabled

- **WHEN** the system starts with `learning.enabled = false` or no `[learning]` config
- **THEN** no "skill-self-improve" scheduled task SHALL be registered

#### Scenario: Task fires on schedule

- **WHEN** the cron interval elapses (default: 6 hours)
- **THEN** the improvement cycle SHALL execute through the orchestrator as a TurnRequest

### Requirement: Refinements wait for review

A refinement the improvement cycle proposes SHALL be stored with status `pending`. The skill's SKILL.md SHALL change only when the user accepts the refinement through `/review`.

#### Scenario: Refinement proposed

- **WHEN** the assistant's analysis of "deploy-docker-compose" proposes a refinement
- **THEN** the refinement SHALL be stored as `pending` and the skill SHALL stay unchanged

### Requirement: Refinement status lifecycle

The `skill_refinements` table SHALL support the following status values: `pending`, `accepted`, `rejected`.

### Requirement: Configuration section

The system SHALL support a `[learning]` configuration section with all parameters having sensible defaults.

#### Scenario: Full configuration

- **WHEN** config.toml contains a `[learning]` section with all fields
- **THEN** the system SHALL use those values for all learning behavior

#### Scenario: Partial configuration

- **WHEN** config.toml contains `[learning]` with only `enabled = true`
- **THEN** all other fields SHALL use their defaults (`auto_create_skills = true`, `min_tool_calls_for_skill = 3`, `improvement_cron = "0 */6 * * *"`)
